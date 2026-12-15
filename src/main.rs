mod cli_config;
#[path = "modules.rs"]
mod modules;

pub use modules::*;

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::Parser;
use rayon::prelude::*;

use crate::cli::{
    Cli, ColorChoice, Commands, DebugChecksArg, DebugCommand, LintOutput, ParseFormat,
};
use crate::cli_config::{CliConfig, ConfiguredFiles, files_by_entries};
use crate::config::Config;
use crate::debug::{
    CheckKind, DebugArtifacts, DebugFailure, build_debug_report, checks_label,
    run_debug_checks_with_options, sanitize_path_for_filename, write_debug_artifacts,
};
use crate::formatter::FormatStyle;
use crate::index::HarvestedLibrary;
use crate::linter::check::{BatchRules, LintBatch};
use crate::linter::{Diagnostic, OutputMode, ProjectContext, RenderOptions};
use crate::parse_context::{ContextCatalog, EditionSelection, EditionSource, SourceContext};
use crate::parser::{SyntaxEdition, parse_with_options, to_juliasyntax_sexpr_with_options};

fn main() -> ExitCode {
    env_logger::init();
    let cli = Cli::parse();
    let lint_json = matches!(
        &cli.command,
        Commands::Lint {
            output: LintOutput::Json,
            ..
        }
    );

    match run(cli) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("error: {message}");
            if lint_json {
                println!("{}", serde_json::json!({ "error": message }));
            }
            ExitCode::from(2)
        }
    }
}

fn run(cli: Cli) -> Result<ExitCode, String> {
    match cli.command {
        Commands::Parse {
            file,
            stdin_file_path,
            verify,
            to,
            syntax_edition,
        } => run_parse(
            file,
            stdin_file_path,
            cli.quiet,
            verify,
            to,
            syntax_edition.map(Into::into),
            CliConfig::new(cli.config, cli.no_config, Vec::new(), false)?,
        ),
        Commands::Format {
            paths,
            stdin_file_path,
            syntax_edition,
            check,
            safe,
            line_width,
            indent_width,
            exclude,
            force_exclude,
        } => run_format(
            &paths,
            stdin_file_path.as_deref(),
            check,
            safe,
            line_width,
            indent_width,
            cli.quiet,
            syntax_edition.map(Into::into),
            CliConfig::new(cli.config, cli.no_config, exclude, force_exclude)?,
        ),
        Commands::Lint {
            paths,
            syntax_edition,
            fix,
            unsafe_fixes,
            exclude,
            force_exclude,
            julia_version,
            output,
        } => run_lint(
            &paths,
            output,
            fix,
            unsafe_fixes,
            cli.color,
            julia_version.as_deref(),
            syntax_edition.map(Into::into),
            CliConfig::new(cli.config, cli.no_config, exclude, force_exclude)?,
        ),
        Commands::Lsp => crate::lsp::run()
            .map(|()| ExitCode::SUCCESS)
            .map_err(|err| err.to_string()),
        Commands::Debug { command } => match command {
            DebugCommand::Format {
                paths,
                syntax_edition,
                checks,
                report,
                dump_dir,
                dump_passes,
                exclude,
                force_exclude,
            } => run_debug_format(
                &paths,
                checks,
                report,
                dump_dir.as_deref(),
                dump_passes,
                syntax_edition.map(Into::into),
                CliConfig::new(cli.config, cli.no_config, exclude, force_exclude)?,
                force_exclude,
            ),
        },
    }
}

/// `fatou debug format`: check invariants over the discovered files, writing
/// nothing back. Exit 0 when everything passes, 1 on any failure or unreadable
/// file (config and discovery errors keep their usual codes upstream).
#[allow(clippy::too_many_arguments)]
fn run_debug_format(
    paths: &[PathBuf],
    checks: DebugChecksArg,
    report: bool,
    dump_dir: Option<&Path>,
    dump_passes: bool,
    syntax_edition: Option<SyntaxEdition>,
    config: CliConfig,
    force_exclude: bool,
) -> Result<ExitCode, String> {
    if paths.is_empty() {
        eprintln!("fatou: debug format requires at least one file or directory");
        return Ok(ExitCode::from(2));
    }
    let groups = config.discover(paths)?;
    let catalogs = format_catalogs(&groups, syntax_edition);
    let targets = format_targets(&groups, &catalogs, false, None, None);
    if targets.is_empty() {
        if force_exclude {
            return Ok(ExitCode::SUCCESS);
        }
        return Err("no .jl files found under the provided input paths".to_string());
    }

    // Checks are pure functions of the file content, so they parallelize like
    // `run_format`; the order-preserving collect keeps output and report
    // numbering deterministic.
    let outcomes: Vec<(String, Result<DebugArtifacts, String>)> = targets
        .par_iter()
        .map(|target| {
            let FormatTarget {
                path,
                style,
                catalog,
                ..
            } = *target;
            let label = path.display().to_string();
            let outcome = match std::fs::read_to_string(path) {
                Ok(content) => {
                    let mut artifacts = DebugArtifacts::default();
                    for (_, selection) in catalog.selections(path) {
                        if let Err(error) = selection.require_certain() {
                            artifacts.failures.push(DebugFailure {
                                kind: CheckKind::FormatError,
                                left: error,
                                right: String::new(),
                            });
                        }
                    }
                    for options in catalog.options(path) {
                        let mut view = run_debug_checks_with_options(
                            &content,
                            formatter::FormatOptions::default()
                                .with_style(style)
                                .with_parse_options(options),
                            checks,
                        );
                        if artifacts.losslessness.is_none() {
                            artifacts.losslessness = view.losslessness.take();
                        }
                        if artifacts.idempotency.is_none() {
                            artifacts.idempotency = view.idempotency.take();
                        }
                        for mut failure in view.failures {
                            if failure.kind == CheckKind::FormatError {
                                failure.left = format!(
                                    "syntax edition {}: {}",
                                    options.syntax_edition, failure.left
                                );
                            }
                            artifacts.failures.push(failure);
                        }
                    }
                    Ok(artifacts)
                }
                Err(err) => Err(format!("fatou: cannot read {label}: {err}")),
            };
            (label, outcome)
        })
        .collect();

    let mut files_checked = 0usize;
    let mut io_failed = false;
    let mut collected: Vec<(String, DebugFailure)> = Vec::new();
    for (label, outcome) in outcomes {
        match outcome {
            Err(msg) => {
                eprintln!("{msg}");
                io_failed = true;
            }
            Ok(artifacts) => {
                files_checked += 1;
                if let Some(dir) = dump_dir {
                    let stem = sanitize_path_for_filename(&label);
                    if let Err(err) = write_debug_artifacts(dir, &stem, &artifacts, dump_passes) {
                        eprintln!(
                            "fatou: cannot write debug artifacts to {}: {err}",
                            dir.display()
                        );
                        io_failed = true;
                    }
                }
                for failure in artifacts.failures {
                    if !report {
                        eprintln!("Debug check failed ({}) in {label}", failure.kind.label());
                        if failure.kind == CheckKind::FormatError {
                            eprintln!("  {}", failure.left);
                        }
                    }
                    collected.push((label.clone(), failure));
                }
            }
        }
    }

    if report {
        print!("{}", build_debug_report(checks, files_checked, &collected));
    } else if collected.is_empty() && !io_failed {
        println!(
            "All checks passed (checks: {}, files: {files_checked})",
            checks_label(checks)
        );
    }
    Ok(if collected.is_empty() && !io_failed {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

/// Where a subcommand's positional arguments say to read from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Inputs<'a> {
    /// Read the one buffer on stdin.
    Stdin,
    /// Read the named files and directories (never empty).
    Paths(&'a [PathBuf]),
}

/// A positional-argument mistake, rendered as a clap usage error by
/// [`inputs_or_exit`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InputError {
    /// `-` was mixed with file paths; there is no sane order to read them in.
    StdinWithPaths,
    /// Nothing to read: no paths, and stdin is an interactive terminal.
    NoInput,
}

/// `-` is the conventional spelling for "the stdin buffer" (black, ruff), and
/// is never a real file we would format.
fn is_stdin_path(path: &Path) -> bool {
    path.as_os_str() == "-"
}

/// Decide what the positional paths point at.
///
/// Bare `fatou format` reads stdin, matching rustfmt/gofmt/clang-format. That
/// default is right behind a pipe and a trap at a prompt: a new user runs it
/// expecting the current directory to be formatted and instead sees the process
/// hang on a terminal it is quietly reading. So no paths *and* an interactive
/// stdin is a usage error instead.
///
/// The terminal check is the whole gate, and it is deliberately narrow: it can
/// only fire where a human is typing, never behind a pipe, a redirect, a
/// heredoc, or a CI runner, so no scripted invocation changes behavior. Taking
/// `stdin_is_terminal` as an argument (as [`color_enabled`] does) keeps the
/// decision testable without a pty.
fn resolve_inputs(paths: &[PathBuf], stdin_is_terminal: bool) -> Result<Inputs<'_>, InputError> {
    if paths.iter().any(|path| is_stdin_path(path)) {
        if paths.len() > 1 {
            return Err(InputError::StdinWithPaths);
        }
        return Ok(Inputs::Stdin);
    }
    if paths.is_empty() {
        if stdin_is_terminal {
            return Err(InputError::NoInput);
        }
        return Ok(Inputs::Stdin);
    }
    Ok(Inputs::Paths(paths))
}

/// Exit with a clap-rendered usage error for `subcommand` (its own `Usage:`
/// line, the `--help` pointer, and clap's exit code 2), so an argument mistake
/// we diagnose ourselves is spelled exactly like one clap caught.
fn usage_error(subcommand: &str, kind: clap::error::ErrorKind, message: &str) -> ! {
    let mut cli = <Cli as clap::CommandFactory>::command();
    let Some(sub) = cli.find_subcommand_mut(subcommand) else {
        <Cli as clap::CommandFactory>::command()
            .error(kind, message)
            .exit()
    };
    // Fetched off a freshly built `Command`, the subcommand has no bin name yet,
    // so name it or the usage line reads `Usage: format …`.
    sub.clone()
        .bin_name(format!("fatou {subcommand}"))
        .error(kind, message)
        .exit()
}

/// The "nothing to read" usage errors, one per subcommand. Each names `-` so the
/// way out of the trap rides in the message that reports it.
const FORMAT_MISSING_INPUT: &str =
    "no input paths; pass files or directories to format, or `-` to read from stdin";
const PARSE_MISSING_INPUT: &str = "no input path; pass a file to parse, or `-` to read from stdin";

/// [`resolve_inputs`] against the real stdin, exiting on a usage mistake.
/// `missing` spells the "nothing to read" case in the subcommand's own terms.
fn inputs_or_exit<'a>(paths: &'a [PathBuf], subcommand: &str, missing: &str) -> Inputs<'a> {
    match resolve_inputs(paths, std::io::stdin().is_terminal()) {
        Ok(inputs) => inputs,
        Err(InputError::StdinWithPaths) => usage_error(
            subcommand,
            clap::error::ErrorKind::ArgumentConflict,
            "`-` reads from stdin and cannot be combined with other paths",
        ),
        Err(InputError::NoInput) => usage_error(
            subcommand,
            clap::error::ErrorKind::MissingRequiredArgument,
            missing,
        ),
    }
}

fn run_parse(
    file: Option<PathBuf>,
    stdin_file_path: Option<PathBuf>,
    quiet: bool,
    verify: bool,
    to: ParseFormat,
    syntax_edition: Option<SyntaxEdition>,
    mut config: CliConfig,
) -> Result<ExitCode, String> {
    // Clap caps `parse` at one positional, so the slice holds at most one path.
    let file = match configured_inputs(
        file.as_slice(),
        stdin_file_path.as_deref(),
        "parse",
        PARSE_MISSING_INPUT,
    ) {
        Inputs::Stdin => None,
        Inputs::Paths(paths) => Some(paths[0].as_path()),
    };
    let text = read_source(file)?;
    let selections = input_selections(
        &mut config,
        file.or(stdin_file_path.as_deref()),
        &text,
        syntax_edition,
    )?;
    let options = selections
        .first()
        .map(|(_, selection)| selection.options)
        .unwrap_or_default();
    let output = parse_with_options(&text, options);

    if !quiet {
        for (_, selection) in &selections {
            if let Some(issue) = &selection.issue {
                eprintln!(
                    "syntax edition: {}: {}",
                    issue.path.display(),
                    issue.message
                );
            }
        }
        match to {
            ParseFormat::Cst => print!("{:#?}", output.cst),
            ParseFormat::Sexpr => {
                println!(
                    "{}",
                    to_juliasyntax_sexpr_with_options(&output.cst, &output.diagnostics, options)
                )
            }
        }
        for diag in &output.diagnostics {
            eprintln!(
                "diagnostic [{}..{}]: {}",
                diag.start, diag.end, diag.message
            );
        }
    }

    if verify {
        let reconstructed = output.cst.text().to_string();
        if reconstructed == text {
            eprintln!("losslessness OK");
        } else {
            eprintln!("losslessness FAILED: reconstruction differs from input");
            return Ok(ExitCode::FAILURE);
        }
    }

    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
/// A virtual path may describe stdin, but a disk input already has its own path.
fn configured_inputs<'a>(
    paths: &'a [PathBuf],
    stdin_file_path: Option<&Path>,
    subcommand: &str,
    missing: &str,
) -> Inputs<'a> {
    if stdin_file_path.is_some() {
        if paths.is_empty() || (paths.len() == 1 && is_stdin_path(&paths[0])) {
            return Inputs::Stdin;
        }
        usage_error(
            subcommand,
            clap::error::ErrorKind::ArgumentConflict,
            "`--stdin-file-path` cannot be combined with file or directory inputs",
        );
    }
    inputs_or_exit(paths, subcommand, missing)
}

fn input_selections(
    config: &mut CliConfig,
    path: Option<&Path>,
    text: &str,
    edition: Option<SyntaxEdition>,
) -> Result<Vec<(SourceContext, EditionSelection)>, String> {
    if edition.is_some() {
        return Ok(standalone_selections(edition));
    }
    let Some(path) = path else {
        return Ok(standalone_selections(edition));
    };
    let (config, source) = config.for_file(Some(path))?;
    let path = crate::incremental::normalize_path(path);
    let directory = path.parent().unwrap_or(&path);
    let entries = config
        .project
        .resolved_entry_points(&source, directory)
        .map_err(|error| error.to_string())?;
    let buffers = BTreeMap::from([(path.clone(), std::sync::Arc::from(text))]);
    let catalog =
        ContextCatalog::discover(std::slice::from_ref(&path), &entries, &buffers, edition);
    Ok(catalog.selections(&path).to_vec())
}

struct FormatTarget<'a> {
    path: &'a Path,
    style: FormatStyle,
    safe: bool,
    catalog: &'a ContextCatalog,
}

fn format_catalogs(
    groups: &[ConfiguredFiles],
    edition: Option<SyntaxEdition>,
) -> BTreeMap<&[PathBuf], ContextCatalog> {
    files_by_entries(groups)
        .into_iter()
        .map(|(entries, paths)| {
            (
                entries,
                ContextCatalog::discover(&paths, entries, &Default::default(), edition),
            )
        })
        .collect()
}

fn format_targets<'a>(
    groups: &'a [ConfiguredFiles],
    catalogs: &'a BTreeMap<&[PathBuf], ContextCatalog>,
    safe: bool,
    line_width: Option<u32>,
    indent_width: Option<u32>,
) -> Vec<FormatTarget<'a>> {
    let mut targets = Vec::new();
    for group in groups {
        let catalog = &catalogs[group.entries.as_slice()];
        let style = style_with_overrides(&group.config, line_width, indent_width);
        targets.extend(group.files.iter().map(|path| FormatTarget {
            path,
            style,
            safe: safe || group.config.format.safe,
            catalog,
        }));
    }
    targets.sort_by_key(|target| target.path);
    targets
}

#[allow(clippy::too_many_arguments)]
fn run_format(
    paths: &[PathBuf],
    stdin_file_path: Option<&Path>,
    check: bool,
    safe: bool,
    line_width: Option<u32>,
    indent_width: Option<u32>,
    quiet: bool,
    syntax_edition: Option<SyntaxEdition>,
    mut config: CliConfig,
) -> Result<ExitCode, String> {
    // `--check` reports on files it leaves on disk.
    if check && (paths.is_empty() || paths.iter().any(|path| is_stdin_path(path))) {
        usage_error(
            "format",
            clap::error::ErrorKind::ArgumentConflict,
            "`--check` reports on files and cannot read from stdin; pass files or directories",
        );
    }

    let paths = match configured_inputs(paths, stdin_file_path, "format", FORMAT_MISSING_INPUT) {
        Inputs::Stdin => {
            let text = read_source(None)?;
            let (settings, source) = config.for_file(stdin_file_path)?;
            if config.excludes_stdin(stdin_file_path, &source)? {
                print!("{text}");
                return Ok(ExitCode::SUCCESS);
            }
            let selections = input_selections(&mut config, stdin_file_path, &text, syntax_edition)?;
            let style = style_with_overrides(&settings, line_width, indent_width);
            let formatted = crate::parse_context::format_source(
                &text,
                style,
                safe || settings.format.safe,
                &selections,
            )?;
            print!("{formatted}");
            return Ok(ExitCode::SUCCESS);
        }
        Inputs::Paths(paths) => paths,
    };

    let groups = config.discover(paths)?;
    let catalogs = format_catalogs(&groups, syntax_edition);
    let targets = format_targets(&groups, &catalogs, safe, line_width, indent_width);
    let check_file = |target: &FormatTarget<'_>| {
        formatter::check::check_file_in_context(
            target.path,
            target.style,
            target.safe,
            target.catalog,
        )
    };
    if !check && !targets.iter().any(|target| target.safe) {
        targets
            .par_iter()
            .try_for_each(|target| {
                if let Some(changed) = check_file(target)? {
                    changed.write()?;
                }
                Ok::<_, formatter::check::CheckError>(())
            })
            .map_err(|error| error.to_string())?;
        return Ok(ExitCode::SUCCESS);
    }

    // If any target requests safe formatting, verify the batch before writing.
    let changed = targets
        .par_iter()
        .map(check_file)
        .collect::<Vec<_>>()
        .into_iter()
        .collect::<Result<Vec<_>, _>>()
        .map_err(|error| error.to_string())?;
    let changed: Vec<_> = changed.into_iter().flatten().collect();
    if !check {
        changed
            .into_par_iter()
            .try_for_each(formatter::ChangedFile::write)
            .map_err(|error| error.to_string())?;
        return Ok(ExitCode::SUCCESS);
    }
    let changed_count = changed.len();
    if quiet {
        for changed in &changed {
            println!("would reformat {}", changed.path.display());
        }
        if changed_count > 0 {
            println!(
                "{changed_count} of {} file(s) would be reformatted",
                targets.len()
            );
        }
    } else {
        let rendered: Vec<_> = changed
            .into_par_iter()
            .map(formatter::ChangedFile::into_diff)
            .collect();
        for (path, diff) in rendered {
            println!("would reformat {}", path.display());
            print!("{diff}");
        }
    }
    Ok(if changed_count == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    })
}

#[allow(clippy::too_many_arguments)]
fn run_lint(
    paths: &[PathBuf],
    output: LintOutput,
    fix: bool,
    unsafe_fixes: bool,
    color: ColorChoice,
    julia_version: Option<&str>,
    edition: Option<SyntaxEdition>,
    config: CliConfig,
) -> Result<ExitCode, String> {
    if paths.iter().any(|path| is_stdin_path(path)) {
        let message = "`lint` cannot read from stdin; pass files or directories";
        if output == LintOutput::Json {
            return Err(message.to_string());
        }
        usage_error("lint", clap::error::ErrorKind::ArgumentConflict, message);
    }
    if paths.is_empty() {
        return Err("lint requires at least one path".to_string());
    }

    let groups = config.discover(paths)?;
    let rules = Arc::new(configure_lint_rules(&groups, julia_version, edition));

    let by_entries = files_by_entries(&groups);
    let load_batches = || {
        let mut libraries = LintLibraries::new(edition);
        by_entries
            .iter()
            .map(|(entries, files)| {
                LintTargets::new(files, entries, &mut libraries, Arc::clone(&rules), edition)
            })
            .collect::<Result<Vec<_>, _>>()
    };
    let mut batches = load_batches()?;

    let mut applied = 0;
    let mut changed_files = 0;
    let mut reports = Vec::new();
    if fix || unsafe_fixes {
        let outcomes = batches
            .iter()
            .map(|batch| batch.fixes(unsafe_fixes))
            .collect::<Result<Vec<_>, _>>()?;
        for outcome in outcomes.into_iter().flatten() {
            applied += outcome.applied;
            if let Some(text) = outcome.output {
                std::fs::write(outcome.path, text).map_err(|error| error.to_string())?;
                changed_files += 1;
            }
            reports.push((outcome.path, outcome.remaining));
        }
    }

    // Fixes can affect sibling files through project resolution or script
    // includes. Rebuild the relevant views after all writes are complete.
    let recheck = changed_files > 0
        && batches
            .iter()
            .any(|targets| targets.batch.has_library() || targets.scripts.is_some());
    if recheck {
        batches = load_batches()?;
    }
    if recheck || !(fix || unsafe_fixes) {
        reports = batches
            .iter()
            .map(LintTargets::reports)
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
    }
    reports.sort_by_key(|(path, _)| *path);
    let checked = reports.len();
    let diagnostics: Vec<_> = reports
        .into_iter()
        .flat_map(|(_, diagnostics)| diagnostics)
        .collect();
    emit_lint_diagnostics(&diagnostics, output, color)?;

    if applied > 0 {
        eprintln!("fixed {applied} issue(s) in {changed_files} file(s)");
    }
    if diagnostics.iter().any(|diagnostic| !diagnostic.is_notice()) {
        return Ok(ExitCode::FAILURE);
    }
    if !(fix || unsafe_fixes) {
        if diagnostics.iter().any(Diagnostic::is_notice) {
            eprintln!("checked {checked} file(s): no findings (analysis incomplete)");
        } else {
            eprintln!("checked {checked} file(s): clean");
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn configure_lint_rules(
    groups: &[ConfiguredFiles],
    julia_version: Option<&str>,
    edition: Option<SyntaxEdition>,
) -> HashMap<PathBuf, Arc<BatchRules>> {
    let explicit = julia_version.map(|spec| {
        let range = crate::julia_version::parse_compat(spec).ok();
        if range.is_none() {
            eprintln!("warning: --julia-version `{spec}` is not a valid Julia version");
        }
        range
    });
    let mut unknown = BTreeSet::new();
    let mut by_config = HashMap::new();
    let mut by_directory = HashMap::new();
    let mut rules = HashMap::new();
    for group in groups {
        for path in &group.files {
            let path = crate::incremental::normalize_path(path);
            let target = explicit.unwrap_or_else(|| {
                group.config.julia.version.or_else(|| {
                    let directory = path.parent().unwrap_or(&path);
                    *by_directory
                        .entry(directory.to_path_buf())
                        .or_insert_with(|| crate::environment::discover_julia_target(directory))
                })
            });
            let compiled = by_config
                .entry((Arc::as_ptr(&group.config), target))
                .or_insert_with(|| {
                    let (rules, warnings) = BatchRules::new(&group.config.lint, target, edition);
                    unknown.extend(warnings);
                    Arc::new(rules)
                });
            rules.insert(path, Arc::clone(compiled));
        }
    }
    for id in unknown {
        eprintln!("warning: unknown rule `{id}` in select/extend-select/ignore/severity");
    }
    rules
}

struct LintTargets<'a> {
    files: &'a [PathBuf],
    entries: &'a [PathBuf],
    batch: LintBatch,
    scripts: Option<(ContextCatalog, crate::project::scripts::ScriptAnalysis)>,
}

struct FileFix<'a> {
    path: &'a Path,
    output: Option<String>,
    applied: usize,
    remaining: Vec<Diagnostic>,
}

impl<'a> LintTargets<'a> {
    fn new(
        files: &'a [PathBuf],
        entries: &'a [PathBuf],
        libraries: &mut LintLibraries,
        rules: Arc<HashMap<PathBuf, Arc<BatchRules>>>,
        edition: Option<SyntaxEdition>,
    ) -> Result<Self, String> {
        let scripts = if entries.is_empty() {
            None
        } else {
            let catalog =
                crate::script_loading::load_contexts(entries, &Default::default(), edition);
            let scripts = crate::script_loading::analyze_contexts(entries, &catalog)?;
            Some((catalog, scripts))
        };
        let catalog = ContextCatalog::discover(files, entries, &BTreeMap::new(), edition);
        Ok(Self {
            files,
            entries,
            batch: LintBatch::configured(files, catalog, rules, edition, |context| {
                libraries.for_context(context)
            }),
            scripts,
        })
    }

    fn project(scripts: Option<&crate::project::scripts::ScriptAnalysis>) -> ProjectContext<'_> {
        scripts.map_or(ProjectContext::SystemOnly, |scripts| {
            ProjectContext::Scripts {
                library: None,
                scripts,
            }
        })
    }

    fn reports(&self) -> Result<Vec<(&'a Path, Vec<Diagnostic>)>, String> {
        let project = Self::project(self.scripts.as_ref().map(|(_, scripts)| scripts));
        self.files
            .par_iter()
            .map(|path| {
                let text = self.batch.source(path).map_err(|error| error.to_string())?;
                Ok((
                    path.as_path(),
                    self.batch.check(path, text, project).diagnostics,
                ))
            })
            .collect()
    }

    fn fixes(&self, unsafe_fixes: bool) -> Result<Vec<FileFix<'a>>, String> {
        self.files
            .par_iter()
            .map(|path| {
                let original = self.batch.source(path).map_err(|error| error.to_string())?;
                let outcome = linter::fix::fix_with(original, unsafe_fixes, |text| {
                    let updated;
                    let scripts = match &self.scripts {
                        Some((_, scripts)) if text == original => Some(scripts),
                        Some((catalog, _)) => {
                            let mut catalog = catalog.clone();
                            catalog.sources.insert(
                                crate::incremental::normalize_path(path),
                                Ok(Arc::from(text)),
                            );
                            updated = crate::project::scripts::ScriptAnalysis::from_catalog(
                                self.entries,
                                &catalog,
                            );
                            Some(&updated)
                        }
                        None => None,
                    };
                    self.batch.check(path, text, Self::project(scripts))
                });
                Ok(FileFix {
                    path,
                    output: (outcome.output != original).then_some(outcome.output),
                    applied: outcome.applied,
                    remaining: outcome.remaining,
                })
            })
            .collect()
    }
}

/// Package names are local to a Julia environment. Keep each project's index
/// separate so one manifest cannot shadow another project's pin.
struct LintLibraries {
    projects: HashMap<PathBuf, Option<Arc<HarvestedLibrary>>>,
    selected_project: Option<PathBuf>,
    pool: std::cell::OnceCell<Option<rayon::ThreadPool>>,
    cache: std::cell::OnceCell<Option<crate::index::IndexCache>>,
    edition: Option<SyntaxEdition>,
}

impl LintLibraries {
    fn new(edition: Option<SyntaxEdition>) -> Self {
        use crate::environment::{self, EnvContext};
        let selected_project = std::env::current_dir()
            .ok()
            .and_then(|cwd| {
                environment::explicitly_selected_project(&EnvContext::from_process(cwd))
            })
            .map(|path| crate::parse_context::disk_project_path(&path));
        Self {
            projects: HashMap::new(),
            selected_project,
            pool: Default::default(),
            cache: Default::default(),
            edition,
        }
    }

    fn for_context(&mut self, context: &SourceContext) -> Option<Arc<HarvestedLibrary>> {
        let project = match &context.source {
            EditionSource::Project { path, .. } => path.clone(),
            EditionSource::Manifest { path, .. } => {
                let directory = path.parent()?;
                self.selected_project
                    .as_ref()
                    .filter(|path| path.parent() == Some(directory))
                    .cloned()
                    .or_else(|| crate::environment::project_file_in(directory))?
            }
            EditionSource::Fixed(_) => return None,
        };
        let anchor = context.entry.parent().unwrap_or(&context.entry);
        self.projects
            .entry(project.clone())
            .or_insert_with(|| {
                let env = crate::environment::resolve_context_project(
                    &crate::environment::EnvContext::from_process(anchor.to_path_buf()),
                    &project,
                )
                .ok()?;
                let pool = self
                    .pool
                    .get_or_init(|| rayon::ThreadPoolBuilder::new().build().ok())
                    .as_ref()?;
                let cache = self
                    .cache
                    .get_or_init(crate::index::IndexCache::open)
                    .as_ref();
                Some(Arc::new(harvest_project(
                    &env,
                    anchor,
                    cache,
                    pool,
                    self.edition,
                )))
            })
            .clone()
    }
}

fn harvest_project(
    env: &crate::environment::Environment,
    anchor: &Path,
    cache: Option<&crate::index::IndexCache>,
    pool: &rayon::ThreadPool,
    syntax_edition: Option<SyntaxEdition>,
) -> HarvestedLibrary {
    let mut library =
        crate::index::harvest_libraries_parallel(std::slice::from_ref(env), cache, pool);
    // Membership uses lexical paths. Use the target's spelling of a workspace
    // root when JULIA_PROJECT reaches it through another alias, including
    // macOS's /var symlink to /private/var.
    for name in &library.workspaces {
        let Some(root) = library.roots.get_mut(name) else {
            continue;
        };
        let Ok(identity) = root.canonicalize() else {
            continue;
        };
        if let Some(alias) = anchor
            .ancestors()
            .find(|path| path.canonicalize().is_ok_and(|path| path == identity))
        {
            *root = alias.to_path_buf();
        }
    }
    if let Some(edition) = syntax_edition {
        let options = crate::parser::ParseOptions::new(edition);
        for (name, package) in &library.syntax.packages {
            if !library.workspaces.contains(name) {
                continue;
            }
            let index = std::sync::Arc::new(crate::index::harvest_package_with_options(
                &package.root,
                name,
                options,
            ));
            library
                .packages
                .insert(name.clone(), std::sync::Arc::clone(&index));
            library
                .syntax
                .variants
                .insert((name.clone(), options), index);
        }
    }
    library
}

fn emit_lint_diagnostics(
    diagnostics: &[Diagnostic],
    output: LintOutput,
    color: ColorChoice,
) -> Result<(), String> {
    let mode = match output {
        LintOutput::Pretty => OutputMode::Pretty,
        LintOutput::Concise => OutputMode::Concise,
        LintOutput::Json => {
            let rendered = serde_json::to_string_pretty(diagnostics)
                .map_err(|error| format!("failed to serialize lint diagnostics: {error}"))?;
            print!("{rendered}");
            return Ok(());
        }
    };
    let use_color = color_enabled(color, std::io::stderr().is_terminal());
    let rendered =
        linter::render_findings(diagnostics, RenderOptions::new(mode, use_color), &|path| {
            path.and_then(|p| std::fs::read_to_string(p).ok())
        });
    eprint!("{rendered}");
    Ok(())
}

fn color_enabled(choice: ColorChoice, is_terminal: bool) -> bool {
    match choice {
        ColorChoice::Always => true,
        ColorChoice::Never => false,
        ColorChoice::Auto => std::env::var_os("NO_COLOR").is_none() && is_terminal,
    }
}

fn style_with_overrides(
    config: &Config,
    line_width: Option<u32>,
    indent_width: Option<u32>,
) -> FormatStyle {
    let mut style = FormatStyle::from(&config.format);
    if let Some(width) = line_width {
        style.line_width = width;
    }
    if let Some(width) = indent_width {
        style.indent_width = width;
    }
    style
}

fn read_source(path: Option<&Path>) -> Result<String, String> {
    match path {
        Some(path) => std::fs::read_to_string(path).map_err(|e| e.to_string()),
        None => {
            let mut buffer = String::new();
            std::io::stdin()
                .read_to_string(&mut buffer)
                .map_err(|e| e.to_string())?;
            Ok(buffer)
        }
    }
}

fn standalone_selections(edition: Option<SyntaxEdition>) -> Vec<(SourceContext, EditionSelection)> {
    let edition = edition.unwrap_or_default();
    vec![(
        SourceContext {
            entry: PathBuf::new(),
            source: EditionSource::Fixed(edition),
        },
        EditionSelection::known(edition),
    )]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::LintConfig;

    fn paths(entries: &[&str]) -> Vec<PathBuf> {
        entries.iter().map(PathBuf::from).collect()
    }

    #[test]
    fn no_paths_reads_stdin_unless_it_is_a_terminal() {
        // Behind a pipe, a redirect, or a CI runner, bare `fatou format` keeps
        // reading stdin exactly as rustfmt/gofmt do — the gate cannot reach any
        // scripted invocation.
        assert_eq!(resolve_inputs(&[], false), Ok(Inputs::Stdin));
        // At a prompt there is nothing to read, so it is a usage error instead of
        // a silent wait on the terminal.
        assert_eq!(resolve_inputs(&[], true), Err(InputError::NoInput));
    }

    #[test]
    fn dash_names_stdin_even_at_a_terminal() {
        let dash = paths(&["-"]);
        assert_eq!(resolve_inputs(&dash, true), Ok(Inputs::Stdin));
        assert_eq!(resolve_inputs(&dash, false), Ok(Inputs::Stdin));
    }

    #[test]
    fn dash_cannot_be_mixed_with_file_paths() {
        assert_eq!(
            resolve_inputs(&paths(&["-", "a.jl"]), false),
            Err(InputError::StdinWithPaths)
        );
        assert_eq!(
            resolve_inputs(&paths(&["a.jl", "-"]), false),
            Err(InputError::StdinWithPaths)
        );
    }

    #[test]
    fn named_paths_are_passed_through() {
        let named = paths(&["a.jl", "src"]);
        assert_eq!(resolve_inputs(&named, true), Ok(Inputs::Paths(&named)));
    }

    fn wants_project_resolution(config: &LintConfig) -> bool {
        BatchRules::new(config, None, None)
            .0
            .needs_project_resolution()
    }

    #[test]
    fn project_harvest_tracks_effectively_enabled_resolution_rules() {
        assert!(wants_project_resolution(&LintConfig::default()));

        let syntax_only = LintConfig {
            select: Some(vec!["invalid-docstring-code".to_string()]),
            ..Default::default()
        };
        assert!(!wants_project_resolution(&syntax_only));

        let selected = LintConfig {
            select: Some(vec!["undefined-name".to_string()]),
            ..Default::default()
        };
        assert!(wants_project_resolution(&selected));

        let ignored = LintConfig {
            select: Some(vec!["undefined-name".to_string()]),
            ignore: vec!["undefined-name".to_string()],
            ..Default::default()
        };
        assert!(!wants_project_resolution(&ignored));
        // Workspace defaults still need a harvest when these loose-file and
        // script defaults are disabled.
        assert!(wants_project_resolution(&LintConfig {
            ignore: vec!["undefined-name".into(), "unused-import".into()],
            ..Default::default()
        }));
        assert!(!wants_project_resolution(&LintConfig {
            ignore: crate::linter::rules::RESOLUTION_RULES
                .iter()
                .map(|id| (*id).into())
                .collect(),
            ..Default::default()
        }));
    }

    #[test]
    fn project_harvest_tracks_extend_select_and_ignore() {
        for select in [
            None,
            Some(vec![]),
            Some(vec!["invalid-docstring-code".to_string()]),
        ] {
            let keeps_defaults = select.is_none();
            let mut config = LintConfig {
                select,
                extend_select: vec!["undefined-name".to_string()],
                ..Default::default()
            };
            assert!(wants_project_resolution(&config));
            config.ignore.push("undefined-name".to_string());
            assert_eq!(wants_project_resolution(&config), keeps_defaults);
            config.ignore.push("unused-import".to_string());
            assert_eq!(wants_project_resolution(&config), keeps_defaults);
            config.ignore.extend(
                crate::linter::rules::RESOLUTION_RULES
                    .iter()
                    .map(|id| (*id).into()),
            );
            assert!(!wants_project_resolution(&config));
        }

        let syntax_only = LintConfig {
            select: Some(vec!["unused-argument".to_string()]),
            ..Default::default()
        };
        assert!(!wants_project_resolution(&syntax_only));
    }
}
