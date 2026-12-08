#[path = "modules.rs"]
mod modules;

pub use modules::*;

use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Parser;
use rayon::prelude::*;

use crate::cli::{
    Cli, ColorChoice, Commands, DebugChecksArg, DebugCommand, LintOutput, ParseFormat,
};
use crate::config::{Config, ConfigSource};
use crate::debug::{
    CheckKind, DebugArtifacts, DebugFailure, build_debug_report, checks_label,
    run_debug_checks_with_options, sanitize_path_for_filename, write_debug_artifacts,
};
use crate::file_discovery::ExcludeFilter;
use crate::formatter::FormatStyle;
use crate::linter::{Diagnostic, LintStatus, OutputMode, RenderOptions};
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
            verify,
            to,
            syntax_edition,
        } => run_parse(
            file,
            cli.quiet,
            verify,
            to,
            syntax_edition.map(Into::into),
            &cli.config,
            cli.no_config,
        ),
        Commands::Format {
            paths,
            syntax_edition,
            check,
            safe,
            line_width,
            indent_width,
            exclude,
            force_exclude,
        } => {
            let (config, source) = load_config(&cli.config, cli.no_config)?;
            let style = style_with_overrides(&config, line_width, indent_width);
            let filter = resolve_exclude_filter(&config, &source, &exclude, force_exclude)?;
            let entries = resolved_entries(&config, &source, &paths)?;
            run_format(
                paths,
                check,
                safe || config.format.safe,
                style,
                &filter,
                cli.quiet,
                syntax_edition.map(Into::into),
                &entries,
            )
        }
        Commands::Lint {
            paths,
            syntax_edition,
            fix,
            unsafe_fixes,
            exclude,
            force_exclude,
            julia_version,
            output,
        } => {
            let (config, source) = load_config(&cli.config, cli.no_config)?;
            let filter = resolve_exclude_filter(&config, &source, &exclude, force_exclude)?;
            let anchor = std::env::current_dir().map_err(|e| e.to_string())?;
            let julia_target = resolve_julia_target(julia_version.as_deref(), &config, &anchor);
            let mut entries = Vec::new();
            for path in &paths {
                let path = anchor.join(path);
                let directory = if path.is_dir() {
                    path.as_path()
                } else {
                    path.parent().unwrap_or(&anchor)
                };
                entries.extend(
                    config
                        .project
                        .resolved_entry_points(&source, directory)
                        .map_err(|err| err.to_string())?,
                );
            }
            let mut seen = std::collections::BTreeSet::new();
            entries.retain(|entry| seen.insert(entry.clone()));
            run_lint(
                paths,
                output,
                fix,
                unsafe_fixes,
                cli.color,
                &config,
                &entries,
                &filter,
                julia_target,
                syntax_edition.map(Into::into),
            )
        }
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
            } => {
                let (config, source) = load_config(&cli.config, cli.no_config)?;
                let style = style_with_overrides(&config, None, None);
                let filter = resolve_exclude_filter(&config, &source, &exclude, force_exclude)?;
                let entries = resolved_entries(&config, &source, &paths)?;
                run_debug_format(
                    &paths,
                    checks,
                    report,
                    dump_dir.as_deref(),
                    dump_passes,
                    style,
                    &filter,
                    syntax_edition.map(Into::into),
                    &entries,
                )
            }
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
    style: FormatStyle,
    exclude: &ExcludeFilter,
    syntax_edition: Option<SyntaxEdition>,
    entry_points: &[PathBuf],
) -> Result<ExitCode, String> {
    if paths.is_empty() {
        eprintln!("fatou: debug format requires at least one file or directory");
        return Ok(ExitCode::from(2));
    }
    let files =
        crate::file_discovery::collect_julia_files(paths, exclude).map_err(|e| e.to_string())?;
    if files.is_empty() {
        if exclude.force() {
            return Ok(ExitCode::SUCCESS);
        }
        return Err("no .jl files found under the provided input paths".to_string());
    }

    let catalog =
        ContextCatalog::discover(&files, entry_points, &Default::default(), syntax_edition);
    // Checks are pure functions of the file content, so they parallelize like
    // `run_format`; the order-preserving collect keeps output and report
    // numbering deterministic.
    let outcomes: Vec<(String, Result<DebugArtifacts, String>)> = files
        .par_iter()
        .map(|path| {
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
    quiet: bool,
    verify: bool,
    to: ParseFormat,
    syntax_edition: Option<SyntaxEdition>,
    config_path: &Option<PathBuf>,
    no_config: bool,
) -> Result<ExitCode, String> {
    // Clap caps `parse` at one positional, so the slice holds at most one path.
    let file = match inputs_or_exit(file.as_slice(), "parse", PARSE_MISSING_INPUT) {
        Inputs::Stdin => None,
        Inputs::Paths(paths) => Some(paths[0].as_path()),
    };
    let text = read_source(file)?;
    let selections = if let Some(path) = file.filter(|_| syntax_edition.is_none()) {
        let (config, source) = load_config(config_path, no_config)?;
        let entries = resolved_entries(&config, &source, &[path.to_path_buf()])?;
        let path = crate::incremental::normalize_path(path);
        let buffers =
            std::collections::BTreeMap::from([(path.clone(), std::sync::Arc::from(text.as_str()))]);
        let catalog = ContextCatalog::discover(
            std::slice::from_ref(&path),
            &entries,
            &buffers,
            syntax_edition,
        );
        catalog.selections(&path).to_vec()
    } else {
        standalone_selections(syntax_edition)
    };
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
fn run_format(
    paths: Vec<PathBuf>,
    check: bool,
    safe: bool,
    style: FormatStyle,
    exclude: &ExcludeFilter,
    quiet: bool,
    syntax_edition: Option<SyntaxEdition>,
    entry_points: &[PathBuf],
) -> Result<ExitCode, String> {
    // `--check` reports on files it leaves on disk, so stdin is not an input
    // here: a diff has nowhere to point and there is nothing to reformat later.
    if check && (paths.is_empty() || paths.iter().any(|path| is_stdin_path(path))) {
        usage_error(
            "format",
            clap::error::ErrorKind::ArgumentConflict,
            "`--check` reports on files and cannot read from stdin; pass files or directories",
        );
    }

    // No paths (or `-`): format stdin to stdout.
    let paths = match inputs_or_exit(&paths, "format", FORMAT_MISSING_INPUT) {
        Inputs::Stdin => {
            let text = read_source(None)?;
            let formatted = crate::parse_context::format_source(
                &text,
                style,
                safe,
                &standalone_selections(syntax_edition),
            )?;
            print!("{formatted}");
            return Ok(ExitCode::SUCCESS);
        }
        Inputs::Paths(paths) => paths,
    };

    let context_files = crate::file_discovery::collect_julia_files(paths, exclude)
        .map_err(|error| error.to_string())?;
    let catalog = ContextCatalog::discover(
        &context_files,
        entry_points,
        &Default::default(),
        syntax_edition,
    );
    if check {
        let result =
            formatter::check::check_paths_in_contexts(paths, style, exclude, safe, &catalog)
                .map_err(|e| e.to_string())?;
        let changed_count = result.changed.len();
        if quiet {
            for changed in &result.changed {
                println!("would reformat {}", changed.path.display());
            }
            if changed_count > 0 {
                println!(
                    "{} of {} file(s) would be reformatted",
                    changed_count, result.checked
                );
            }
        } else {
            // Diffing stays at the CLI edge and remains parallel. `collect`
            // preserves discovery order, so output is deterministic.
            let rendered: Vec<_> = result
                .changed
                .into_par_iter()
                .map(formatter::ChangedFile::into_diff)
                .collect();
            for (path, diff) in rendered {
                println!("would reformat {}", path.display());
                print!("{diff}");
            }
        }
        return Ok(if changed_count == 0 {
            ExitCode::SUCCESS
        } else {
            ExitCode::FAILURE
        });
    }

    let files =
        crate::file_discovery::collect_julia_files(paths, exclude).map_err(|e| e.to_string())?;
    if safe {
        let outcomes: Vec<_> = files
            .par_iter()
            .map(|path| {
                let original = std::fs::read_to_string(path)
                    .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
                let formatted = crate::parse_context::format_source(
                    &original,
                    style,
                    true,
                    catalog.selections(path),
                )
                .map_err(|e| format!("failed to format {}: {e}", path.display()))?;
                Ok::<_, String>((path.clone(), (formatted != original).then_some(formatted)))
            })
            .collect();
        // No writes begin until every read, format, and verification completed.
        let prepared = outcomes.into_iter().collect::<Result<Vec<_>, String>>()?;
        prepared.into_par_iter().try_for_each(|(path, formatted)| {
            if let Some(formatted) = formatted {
                std::fs::write(&path, formatted)
                    .map_err(|e| format!("failed to write {}: {e}", path.display()))?;
            }
            Ok::<(), String>(())
        })?;
        return Ok(ExitCode::SUCCESS);
    }
    files.par_iter().try_for_each(|path| {
        let original = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        let formatted =
            crate::parse_context::format_source(&original, style, false, catalog.selections(path))
                .map_err(|e| e.to_string())?;
        if formatted != original {
            std::fs::write(path, formatted).map_err(|e| e.to_string())?;
        }
        Ok::<(), String>(())
    })?;
    Ok(ExitCode::SUCCESS)
}

#[allow(clippy::too_many_arguments)]
fn run_lint(
    paths: Vec<PathBuf>,
    output: LintOutput,
    fix: bool,
    unsafe_fixes: bool,
    color: ColorChoice,
    config: &Config,
    entry_points: &[PathBuf],
    exclude: &ExcludeFilter,
    julia_target: Option<crate::julia_version::VersionRange>,
    syntax_edition: Option<SyntaxEdition>,
) -> Result<ExitCode, String> {
    // `lint` has no stdin pipeline (findings are reported against a path), so
    // `-` is rejected by name rather than walked into "path does not exist".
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

    let scripts = if entry_points.is_empty() {
        None
    } else {
        Some(crate::script_loading::analyze_with_edition(
            entry_points,
            syntax_edition,
        )?)
    };

    // A resolution-dependent rule resolves names across files: harvest the
    // enclosing project so a sibling file's `using`/`import`, same-module
    // globals, and documentation targets resolve exactly as in the language
    // server.
    let library = if wants_project_resolution(&config.lint) {
        harvest_project(&paths, syntax_edition)
    } else {
        None
    };
    if fix || unsafe_fixes {
        return run_lint_fix(
            paths,
            output,
            unsafe_fixes,
            color,
            config,
            exclude,
            entry_points,
            library.as_ref(),
            julia_target,
            syntax_edition,
        );
    }
    let project = match (&scripts, &library) {
        (Some(scripts), library) => linter::ProjectContext::Scripts {
            library: library.as_ref(),
            scripts,
        },
        (None, Some(lib)) => linter::ProjectContext::Harvested(lib),
        (None, None) => linter::ProjectContext::SystemOnly,
    };

    let result = linter::check_paths_with_edition(
        &paths,
        &config.lint,
        exclude,
        julia_target,
        project,
        syntax_edition,
    )
    .map_err(|e| e.to_string())?;
    warn_unknown_rules(&result.unknown_rules);

    let diagnostics: Vec<_> = result
        .reports
        .iter()
        .flat_map(|report| report.diagnostics.clone())
        .collect();
    emit_lint_diagnostics(&diagnostics, output, color)?;

    let has_parse_errors = result
        .reports
        .iter()
        .any(|report| matches!(report.status, LintStatus::ParseDiagnostics { .. }));
    if result.total_findings > 0 || has_parse_errors {
        Ok(ExitCode::FAILURE)
    } else {
        if diagnostics.iter().any(linter::Diagnostic::is_notice) {
            eprintln!(
                "checked {} file(s): no findings (analysis incomplete)",
                result.checked_files
            );
        } else {
            eprintln!("checked {} file(s): clean", result.checked_files);
        }
        Ok(ExitCode::SUCCESS)
    }
}

/// Whether any effectively enabled rule needs project-wide name resolution.
///
/// Resolve the workspace defaults before discovering membership, so disabling
/// a loose-file default cannot accidentally prevent package analysis. Script
/// defaults are a subset of these rules, and explicit selections still win.
fn wants_project_resolution(config: &crate::config::LintConfig) -> bool {
    let (rules, _) = linter::ResolvedRules::resolve_for_workspace(config);
    crate::linter::rules::RESOLUTION_RULES
        .iter()
        .any(|id| rules.enabled().contains(id))
}

/// Harvest the environment enclosing the lint targets — Base/Core/stdlib and
/// manifest dependencies plus the workspace package — cached and in parallel,
/// exactly as the language server does. `None` when no environment resolves (a
/// loose file outside any project), which leaves the lint in single-file mode.
fn harvest_project(
    paths: &[PathBuf],
    syntax_edition: Option<SyntaxEdition>,
) -> Option<crate::index::HarvestedLibrary> {
    use crate::environment::{self, EnvContext};
    let anchor = lint_anchor(paths);
    let env = environment::resolve(&EnvContext::from_process(anchor.clone()))
        .ok()
        .flatten()?;
    let pool = rayon::ThreadPoolBuilder::new().build().ok()?;
    let cache = crate::index::IndexCache::open();
    let mut library =
        crate::index::harvest_libraries_parallel(std::slice::from_ref(&env), cache.as_ref(), &pool);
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
    Some(library)
}

/// The directory to resolve the environment from: the first target's directory
/// (its parent when it is a file), else the current directory.
fn lint_anchor(paths: &[PathBuf]) -> PathBuf {
    let first = paths.first().cloned().unwrap_or_else(|| PathBuf::from("."));
    let anchor = if first.is_file() {
        first.parent().map(Path::to_path_buf).unwrap_or(first)
    } else {
        first
    };
    std::path::absolute(&anchor).unwrap_or(anchor)
}

/// Apply fixes across every discovered file, writing changed files back, then
/// report the remaining diagnostics. Exits non-zero if lint findings or parse
/// errors remain; informational analysis notices do not fail the command.
#[allow(clippy::too_many_arguments)]
fn run_lint_fix(
    paths: Vec<PathBuf>,
    output: LintOutput,
    unsafe_fixes: bool,
    color: ColorChoice,
    config: &Config,
    exclude: &ExcludeFilter,
    entry_points: &[PathBuf],
    library: Option<&crate::index::HarvestedLibrary>,
    julia_target: Option<crate::julia_version::VersionRange>,
    syntax_edition: Option<SyntaxEdition>,
) -> Result<ExitCode, String> {
    let files =
        crate::file_discovery::collect_julia_files(&paths, exclude).map_err(|e| e.to_string())?;
    let script_context = (!entry_points.is_empty()).then(|| {
        let catalog =
            crate::script_loading::load_contexts(entry_points, &Default::default(), syntax_edition);
        let scripts = crate::project::scripts::ScriptAnalysis::from_catalog(entry_points, &catalog);
        (catalog, scripts)
    });
    let (batch, unknown_rules) = linter::check::LintBatch::new(
        &files,
        entry_points,
        library,
        &config.lint,
        julia_target,
        syntax_edition,
    );
    warn_unknown_rules(&unknown_rules);

    // Analyze all candidates against the same batch before writing any of them.
    let outcomes = files
        .par_iter()
        .map(|path| {
            let original = batch.source(path).map_err(|error| error.to_string())?;
            let outcome = linter::fix::fix_with(original, unsafe_fixes, |text| {
                if let Some((script_catalog, scripts)) = &script_context {
                    let updated;
                    let scripts = if text == original {
                        scripts
                    } else {
                        let mut catalog = script_catalog.clone();
                        catalog.sources.insert(
                            crate::incremental::normalize_path(path),
                            Ok(std::sync::Arc::from(text)),
                        );
                        updated = crate::project::scripts::ScriptAnalysis::from_catalog(
                            entry_points,
                            &catalog,
                        );
                        &updated
                    };
                    batch.check(
                        path,
                        text,
                        linter::ProjectContext::Scripts { library, scripts },
                    )
                } else {
                    let project = library.map_or(
                        linter::ProjectContext::SystemOnly,
                        linter::ProjectContext::Harvested,
                    );
                    batch.check(path, text, project)
                }
            });
            let output = (outcome.output != original).then_some(outcome.output);
            Ok::<_, String>((output, outcome.applied, outcome.remaining))
        })
        .collect::<Result<Vec<_>, String>>()?;

    let mut applied = 0usize;
    let mut changed_files = 0usize;
    let mut remaining = Vec::new();
    for (path, (output, file_applied, file_remaining)) in files.iter().zip(outcomes) {
        applied += file_applied;
        if let Some(output) = output {
            std::fs::write(path, output).map_err(|error| error.to_string())?;
            changed_files += 1;
        }
        remaining.extend(file_remaining);
    }
    if !entry_points.is_empty() || library.is_some() {
        let scripts = (!entry_points.is_empty())
            .then(|| crate::script_loading::analyze_with_edition(entry_points, syntax_edition))
            .transpose()?;
        let project = match &scripts {
            Some(scripts) => linter::ProjectContext::Scripts { library, scripts },
            None => linter::ProjectContext::Harvested(library.expect("library is present")),
        };
        remaining = linter::check_paths_with_edition(
            &paths,
            &config.lint,
            exclude,
            julia_target,
            project,
            syntax_edition,
        )
        .map_err(|error| error.to_string())?
        .reports
        .into_iter()
        .flat_map(|report| report.diagnostics)
        .collect();
    }

    emit_lint_diagnostics(&remaining, output, color)?;

    if applied > 0 {
        eprintln!("fixed {applied} issue(s) in {changed_files} file(s)");
    }

    if remaining.iter().all(linter::Diagnostic::is_notice) {
        Ok(ExitCode::SUCCESS)
    } else {
        Ok(ExitCode::FAILURE)
    }
}

/// Warn once per unknown rule ID so misspelled selections are not silent.
fn warn_unknown_rules(unknown: &[String]) {
    for id in unknown {
        eprintln!("warning: unknown rule `{id}` in select/extend-select/ignore/severity");
    }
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

/// Resolve the effective Julia target range for version-compat checks, by
/// precedence: the `--julia-version` flag, then `[julia] version` from
/// `fatou.toml`, then the project's `Project.toml` `[compat]` / `Manifest.toml`
/// discovered from `anchor`. `None` (nothing declared) leaves the check silent.
///
/// A malformed `--julia-version` is reported as a warning and ignored, matching
/// how the config layer treats a bad `[julia] version`.
fn resolve_julia_target(
    cli: Option<&str>,
    config: &Config,
    anchor: &Path,
) -> Option<crate::julia_version::VersionRange> {
    if let Some(spec) = cli {
        return match crate::julia_version::parse_compat(spec) {
            Ok(range) => Some(range),
            Err(_) => {
                eprintln!("warning: --julia-version `{spec}` is not a valid Julia version");
                None
            }
        };
    }
    if let Some(range) = config.julia.version {
        return Some(range);
    }
    crate::environment::discover_julia_target(anchor)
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

/// Build the file-discovery exclude filter from the resolved config plus any
/// `--exclude` CLI patterns, applying `--force-exclude`. Patterns resolve
/// relative to the directory holding a project `fatou.toml`, or the working
/// directory for the env and global configs and the no-config case.
fn resolve_exclude_filter(
    config: &Config,
    source: &ConfigSource,
    cli_patterns: &[String],
    force: bool,
) -> Result<ExcludeFilter, String> {
    let anchor = std::env::current_dir().map_err(|e| e.to_string())?;
    let filter = config
        .exclude_filter(source, &anchor, cli_patterns)
        .map_err(|e| e.to_string())?;
    Ok(filter.with_force_exclude(force))
}

/// Resolve the config, returning it alongside the source it came from, needed
/// to root exclude patterns relative to the right directory.
fn load_config(
    explicit_config: &Option<PathBuf>,
    no_config: bool,
) -> Result<(Config, ConfigSource), String> {
    let anchor = std::env::current_dir().map_err(|e| e.to_string())?;
    let (config, source, warnings) =
        Config::resolve(explicit_config.as_deref(), no_config, &anchor)
            .map_err(|e| e.to_string())?;
    for warning in &warnings {
        eprintln!("warning: {warning}");
    }
    Ok((config, source))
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

fn resolved_entries(
    config: &Config,
    source: &ConfigSource,
    paths: &[PathBuf],
) -> Result<Vec<PathBuf>, String> {
    let anchor = std::env::current_dir().map_err(|error| error.to_string())?;
    let mut entries = Vec::new();
    for path in paths {
        let path = anchor.join(path);
        let directory = if path.is_dir() {
            path.as_path()
        } else {
            path.parent().unwrap_or(&anchor)
        };
        entries.extend(
            config
                .project
                .resolved_entry_points(source, directory)
                .map_err(|error| error.to_string())?,
        );
    }
    let mut seen = std::collections::BTreeSet::new();
    entries.retain(|entry| seen.insert(entry.clone()));
    Ok(entries)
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
