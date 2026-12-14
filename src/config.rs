//! `fatou.toml` configuration: schema, defaults, and discovery.
//!
//! Defaults follow common Julia conventions (line width 92, 4-space indent).
//! Discovery walks up from an anchor directory looking for a `fatou.toml`,
//! then falls back to [`$FATOU_CONFIG`](CONFIG_ENV_VAR) and the
//! [global user config](global_config_path).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use serde::Deserialize;

use crate::file_discovery::{ExcludeError, ExcludeFilter};
use crate::formatter::{FormatStyle, LineEnding};
use crate::julia_version::{VersionRange, parse_compat};
use crate::linter::Severity;

#[cfg(test)]
mod schema;

pub const CONFIG_FILE_NAME: &str = "fatou.toml";

/// Environment variable naming a config file to use when the ancestor walk
/// finds no project `fatou.toml`. Checked before the
/// [global user config](global_config_path) in [`Config::resolve`].
pub const CONFIG_ENV_VAR: &str = "FATOU_CONFIG";

const DEFAULT_LINE_WIDTH: u32 = 92;
const DEFAULT_INDENT_WIDTH: u32 = 4;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Config {
    pub format: FormatConfig,
    pub lint: LintConfig,
    pub project: ProjectConfig,
    /// Julia-language settings (target version, and room to grow into
    /// environment-resolution overrides).
    pub julia: JuliaConfig,
    /// Gitignore-style patterns to exclude from file discovery, resolved
    /// relative to [`ConfigSource::exclude_root`].
    pub exclude: Vec<String>,
    /// Gitignore-style patterns to exclude *in addition to*
    /// [`exclude`](Self::exclude). Kept separate for forward compatibility: if
    /// `exclude` ever gains built-in defaults, setting it replaces them, while
    /// `extend-exclude` only ever adds patterns.
    pub extend_exclude: Vec<String>,
}

/// Independent programs, with conventional roots inferred when omitted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct ProjectConfig {
    /// Script entry files, relative to the containing configuration file.
    /// Omission infers conventional roots; an empty list disables inference.
    /// Includes supply resolution context without expanding lint targets.
    #[serde(default)]
    #[cfg_attr(
        test,
        schemars(with = "Vec<PathBuf>", default = "default_entry_points")
    )]
    pub entry_points: Option<Vec<PathBuf>>,
    /// Additional script paths or globs, relative to the configuration file.
    #[serde(default)]
    pub extend_entry_points: Vec<PathBuf>,
}

fn default_entry_points() -> Vec<PathBuf> {
    ["test/runtests.jl", "docs/make.jl", "deps/build.jl"]
        .into_iter()
        .map(PathBuf::from)
        .collect()
}

impl ProjectConfig {
    /// Resolve explicit programs, or infer existing conventional roots from
    /// Julia projects above the source directory.
    pub fn resolved_entry_points(
        &self,
        source: &ConfigSource,
        directory: &Path,
    ) -> Result<Vec<PathBuf>, crate::file_discovery::FileDiscoveryError> {
        if self.entry_points.is_some() {
            return self.entry_points(source);
        }
        let mut roots = Vec::new();
        for root in directory.ancestors() {
            if root.join("Project.toml").is_file() || root.join("JuliaProject.toml").is_file() {
                roots.push(root);
            }
            if root.join(".git").exists() {
                break;
            }
        }
        let mut entries: Vec<_> = roots
            .into_iter()
            .flat_map(|root| {
                default_entry_points()
                    .into_iter()
                    .map(move |entry| root.join(entry))
            })
            .filter(|entry| entry.is_file())
            .map(|entry| crate::incremental::normalize_path(&entry))
            .collect();
        entries.sort();
        entries.extend(self.entry_points(source)?);
        let mut seen = BTreeSet::new();
        entries.retain(|path| seen.insert(path.clone()));
        Ok(entries)
    }

    /// Anchor paths and expand globs at the configuration file, including user configs.
    pub fn entry_points(
        &self,
        source: &ConfigSource,
    ) -> Result<Vec<PathBuf>, crate::file_discovery::FileDiscoveryError> {
        let Some(base) = source.path().and_then(Path::parent) else {
            return Ok(Vec::new());
        };
        let mut entries = Vec::new();
        for path in self
            .entry_points
            .iter()
            .flatten()
            .chain(&self.extend_entry_points)
        {
            let path = base.join(path);
            let mut expanded = crate::file_discovery::expand_entry_point_glob(&path)?;
            expanded.sort();
            entries.extend(
                expanded
                    .iter()
                    .map(|path| crate::incremental::normalize_path(path)),
            );
        }
        let mut seen = BTreeSet::new();
        entries.retain(|path| seen.insert(path.clone()));
        Ok(entries)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FormatConfig {
    /// Verify that formatting preserves the parsed program and its comments.
    pub safe: bool,
    pub line_width: u32,
    pub indent_width: u32,
    /// The newline style the formatter emits. See [`LineEndingConfig`].
    pub line_ending: LineEnding,
}

// Lives here rather than beside `FormatStyle`: the engine crate must not know
// about `fatou.toml`.
impl From<&FormatConfig> for FormatStyle {
    fn from(config: &FormatConfig) -> Self {
        FormatStyle::default()
            .with_line_width(config.line_width)
            .with_indent_width(config.indent_width)
            .with_line_ending(config.line_ending)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LintConfig {
    /// Base rule IDs to enable; `None` uses every default-on rule.
    pub select: Option<Vec<String>>,
    /// Additional rule IDs to enable alongside `select` or the defaults.
    pub extend_select: Vec<String>,
    /// Rule IDs to disable.
    pub ignore: Vec<String>,
    /// Per-rule severity overrides (`[lint.severity]`); rules not listed keep
    /// their default severity.
    pub severity: BTreeMap<String, Severity>,
    /// Per-rule option tables (`[lint.rules.<id>]`). See [`RulesConfig`].
    pub rules: RulesConfig,
}

/// Options for configurable lint rules under `[lint.rules]`.
///
/// Each table name is the rule's public ID. Rules without tunable options have
/// no table, and unknown rule tables or option names are rejected.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct RulesConfig {
    /// Options for the `discouraged-function` lint rule.
    #[serde(default)]
    pub discouraged_function: DiscouragedFunctionConfig,
}

/// Options for the `discouraged-function` rule.
///
/// `functions` replaces the built-in deny-list, while `extend-functions` adds
/// entries or overrides their suggestions. Setting `functions = {}` silences
/// the rule without adding it to `ignore`.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields, rename_all = "kebab-case")]
pub struct DiscouragedFunctionConfig {
    /// Function name to diagnostic suggestion. Defaults to the built-in
    /// deny-list; setting it replaces that set wholesale.
    #[serde(default = "default_discouraged_functions")]
    pub functions: BTreeMap<String, String>,
    /// Entries added on top of `functions`. An entry with the same name wins,
    /// so a project can reword a built-in suggestion without restating the map.
    #[serde(default)]
    pub extend_functions: BTreeMap<String, String>,
}

impl Default for DiscouragedFunctionConfig {
    /// Seeded from [`default_discouraged_functions`]. Written out rather than
    /// derived: `#[derive(Default)]` would hand back an empty map, and
    /// [`RulesConfig`] *does* derive `Default`, so the derive would silently
    /// disable the rule whenever the table is absent.
    fn default() -> Self {
        Self {
            functions: default_discouraged_functions(),
            extend_functions: BTreeMap::new(),
        }
    }
}

impl DiscouragedFunctionConfig {
    /// The suggestion for `name`, or `None` if it is not discouraged.
    /// `extend-functions` is consulted first so it can override a built-in
    /// entry. Allocation-free: this runs once per call expression, so it is the
    /// rule's hot path (see [`resolved`](Self::resolved) for the same answer as
    /// a map).
    pub fn lookup(&self, name: &str) -> Option<&str> {
        self.extend_functions
            .get(name)
            .or_else(|| self.functions.get(name))
            .map(String::as_str)
    }

    /// The effective deny-list, `functions` with `extend-functions` layered on
    /// top. Materializes what [`lookup`](Self::lookup) answers one name at a
    /// time; used by tests and documentation rather than the hot path.
    pub fn resolved(&self) -> BTreeMap<&str, &str> {
        self.functions
            .iter()
            .chain(&self.extend_functions)
            .map(|(name, suggestion)| (name.as_str(), suggestion.as_str()))
            .collect()
    }

    /// Whether `name` is one of the built-in Base/Core entries rather than a
    /// name the project added.
    ///
    /// The rule uses this to pick its namespace gate: a built-in name is
    /// confirmed against Base before being reported, while a user-configured
    /// name only has to survive a shadow check. Demanding Base confirmation for
    /// a name the project added would make that configuration silently inert,
    /// since such a name is by definition not one Base could confirm.
    ///
    /// Membership follows the *built-in table*, not the resolved deny-list, so
    /// rewording a built-in through `extend-functions` does not downgrade its
    /// gate.
    pub fn is_builtin(name: &str) -> bool {
        DEFAULT_DISCOURAGED_FUNCTIONS.contains_key(name)
    }
}

/// The built-in deny-list: Base/Core functions with process-wide or
/// memory-unsafe effects, each paired with the alternative to reach for.
///
/// Every entry must be a name the Base/Core snapshot exports, since the rule
/// only fires once [`resolves_to_base`](crate::linter::RuleContext::resolves_to_base)
/// confirms the callee. Deliberately excluded:
///
/// - `eval` — unreachable by construction. A file that calls it fails
///   [`trusts_resolution`](crate::linter::RuleContext::trusts_resolution), so
///   no call in it can ever be confirmed as Base's.
/// - `include` — essential to the Julia file model.
/// - Macros (`@eval`, `Base.@pure`) — a `MACRO_CALL`, not a `CALL_EXPR`, and so
///   outside a call-shape rule's reach.
fn default_discouraged_functions() -> BTreeMap<String, String> {
    DEFAULT_DISCOURAGED_FUNCTIONS.clone()
}

/// The built-in table itself, built once. Kept behind
/// [`default_discouraged_functions`] (which clones it, since the config struct
/// owns its map and a project may replace it) and queried directly by
/// [`DiscouragedFunctionConfig::is_builtin`].
static DEFAULT_DISCOURAGED_FUNCTIONS: LazyLock<BTreeMap<String, String>> = LazyLock::new(|| {
    const UNSAFE_POINTER: &str =
        "prefer a safe alternative; the caller must guarantee the pointer stays valid";
    [
        ("exit", "let the caller decide when the process ends"),
        (
            "cd",
            "use the `cd(f, dir)` do-block form so the working directory is restored",
        ),
        (
            "redirect_stdout",
            "use the `redirect_stdout(f, io)` do-block form",
        ),
        (
            "redirect_stderr",
            "use the `redirect_stderr(f, io)` do-block form",
        ),
        ("unsafe_load", UNSAFE_POINTER),
        ("unsafe_store!", UNSAFE_POINTER),
        ("unsafe_wrap", UNSAFE_POINTER),
        ("unsafe_string", UNSAFE_POINTER),
        ("pointer_from_objref", UNSAFE_POINTER),
        ("unsafe_pointer_to_objref", UNSAFE_POINTER),
    ]
    .into_iter()
    .map(|(name, suggestion)| (name.to_string(), suggestion.to_string()))
    .collect()
});

/// The `[julia]` section: settings tied to the Julia language and environment.
/// Currently just the target version; reserved as the home for future
/// environment-resolution overrides (project path, depots).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JuliaConfig {
    /// The declared target version or support range, used by the
    /// `julia-version-compat` rule. `None` leaves the version explicit-only,
    /// falling back to `Project.toml`/`Manifest.toml` discovery at the call site.
    pub version: Option<VersionRange>,
}

impl Default for FormatConfig {
    fn default() -> Self {
        Self {
            safe: false,
            line_width: DEFAULT_LINE_WIDTH,
            indent_width: DEFAULT_INDENT_WIDTH,
            line_ending: LineEnding::default(),
        }
    }
}

/// Newline style selected by `[format].line-ending`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Default)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "kebab-case")]
pub enum LineEndingConfig {
    /// Detect per file from the source; default `\n` when none is present.
    #[default]
    Auto,
    /// Always `\n` (Unix).
    Lf,
    /// Always `\r\n` (Windows).
    Crlf,
    /// `\n` on Unix, `\r\n` on Windows.
    Native,
}

impl From<LineEndingConfig> for LineEnding {
    fn from(value: LineEndingConfig) -> Self {
        match value {
            LineEndingConfig::Auto => LineEnding::Auto,
            LineEndingConfig::Lf => LineEnding::Lf,
            LineEndingConfig::Crlf => LineEnding::Crlf,
            LineEndingConfig::Native => LineEnding::Native,
        }
    }
}

#[derive(Debug)]
pub enum ConfigError {
    Read { path: PathBuf, message: String },
    Parse { path: PathBuf, message: String },
}

impl std::fmt::Display for ConfigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConfigError::Read { path, message } => {
                write!(f, "failed to read {}: {message}", path.display())
            }
            ConfigError::Parse { path, message } => {
                write!(f, "failed to parse {}: {message}", path.display())
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// The user-facing `fatou.toml` shape.
///
/// Every field is optional so a partial file falls back to defaults. The serde
/// derives are format-agnostic, so the LSP reuses this shape to parse
/// editor-pushed JSON settings (`initializationOptions`,
/// `workspace/didChangeConfiguration`). This type, rather than the resolved
/// [`Config`], owns the schema because it records optional keys and
/// compatibility aliases exactly as users write them.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct RawConfig {
    /// Another configuration file to inherit, relative to this file.
    extend: Option<String>,
    /// Explicit script entry points for project analysis.
    #[serde(default)]
    project: ProjectConfig,
    /// Formatter settings. Omitted values use Fatou's built-in defaults.
    #[serde(default)]
    format: RawFormat,
    /// Linter selection, severity, and per-rule settings.
    #[serde(default)]
    lint: RawLint,
    /// Julia language compatibility settings.
    #[serde(default)]
    julia: RawJulia,
    /// Gitignore-style patterns to exclude from file discovery.
    #[serde(default)]
    exclude: Vec<String>,
    /// Gitignore-style patterns appended to `exclude`.
    #[serde(rename = "extend-exclude", default)]
    extend_exclude: Vec<String>,
}

/// The `[format]` section.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(test, schemars(rename = "FormatConfig"))]
#[serde(deny_unknown_fields)]
struct RawFormat {
    /// Verify that formatting preserves the parsed program and comments. Defaults to false.
    safe: Option<bool>,
    /// Target line width. Defaults to 92.
    #[serde(rename = "line-width")]
    line_width: Option<u32>,
    /// Spaces per indentation level. Defaults to 4.
    #[serde(rename = "indent-width")]
    indent_width: Option<u32>,
    /// Deprecated snake_case alias for `line-width`, still accepted with a warning.
    #[serde(rename = "line_width")]
    line_width_snake: Option<u32>,
    /// Deprecated snake_case alias for `indent-width`, still accepted with a warning.
    #[serde(rename = "indent_width")]
    indent_width_snake: Option<u32>,
    /// Emitted newline style. Defaults to `auto`.
    #[serde(rename = "line-ending")]
    line_ending: Option<LineEndingConfig>,
}

impl RawFormat {
    /// Resolve to concrete widths, preferring the canonical kebab-case keys and
    /// recording a deprecation warning for any snake_case key that was present.
    fn resolve(self, defaults: &FormatConfig, warnings: &mut Vec<String>) -> FormatConfig {
        if self.line_width_snake.is_some() {
            warnings.push(deprecated_key("line_width", "line-width"));
        }
        if self.indent_width_snake.is_some() {
            warnings.push(deprecated_key("indent_width", "indent-width"));
        }
        FormatConfig {
            safe: self.safe.unwrap_or(defaults.safe),
            line_width: self
                .line_width
                .or(self.line_width_snake)
                .unwrap_or(defaults.line_width),
            indent_width: self
                .indent_width
                .or(self.indent_width_snake)
                .unwrap_or(defaults.indent_width),
            line_ending: self
                .line_ending
                .map(LineEnding::from)
                .unwrap_or(defaults.line_ending),
        }
    }
}

/// Message for a deprecated snake_case `[format]` key.
fn deprecated_key(old: &str, new: &str) -> String {
    format!("`{old}` in [format] is deprecated; use `{new}`")
}

/// The `[lint]` section.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(test, schemars(rename = "LintConfig"))]
#[serde(deny_unknown_fields)]
struct RawLint {
    /// Base rule IDs to enable, replacing the defaults when set.
    select: Option<Vec<String>>,
    /// Additional rule IDs to enable alongside `select` or the defaults.
    #[serde(rename = "extend-select", default)]
    extend_select: Vec<String>,
    /// Rule IDs to disable.
    #[serde(default)]
    ignore: Vec<String>,
    /// Per-rule severity overrides.
    #[serde(default)]
    severity: BTreeMap<String, Severity>,
    /// Per-rule option tables, keyed by configurable rule ID.
    #[serde(default)]
    rules: RulesConfig,
}

/// The `[julia]` section.
#[derive(Debug, Default, Deserialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(test, schemars(rename = "JuliaConfig"))]
#[serde(deny_unknown_fields)]
struct RawJulia {
    /// Julia compatibility expression used by `julia-version-compat`.
    version: Option<String>,
}

impl RawJulia {
    /// Resolve the target version, recording a warning (and leaving it unset)
    /// when the spelling does not parse rather than failing the whole run.
    fn resolve(self, warnings: &mut Vec<String>) -> JuliaConfig {
        let version = self.version.and_then(|spec| match parse_compat(&spec) {
            Ok(range) => Some(range),
            Err(_) => {
                warnings.push(format!(
                    "`version` in [julia] is not a valid Julia version: `{spec}`"
                ));
                None
            }
        });
        JuliaConfig { version }
    }
}

impl Config {
    /// Resolve configuration for the CLI and the language server. Precedence:
    /// an explicit `--config` path, then a project `fatou.toml` discovered by
    /// walking up from `anchor`, then a file named by
    /// [`$FATOU_CONFIG`](CONFIG_ENV_VAR), then the
    /// [global user config](global_config_path), then built-in defaults.
    /// Whole-file fallback, never a merge. `no_config` skips every file
    /// (project, env, and global).
    ///
    /// Along with the config and [where it came from](ConfigSource), returns any
    /// deprecation warnings raised while parsing (e.g. snake_case `[format]`
    /// keys).
    pub fn resolve(
        explicit: Option<&Path>,
        no_config: bool,
        anchor: &Path,
    ) -> Result<(Self, ConfigSource, Vec<String>), ConfigError> {
        let source = ConfigSource::for_directory(explicit, no_config, anchor);
        let (config, warnings) = source.load()?;
        Ok((config, source, warnings))
    }

    /// [`resolve`](Self::resolve) with the env and global fallback paths
    /// injected, so tests can exercise them without touching the real
    /// environment or home directory.
    #[cfg(test)]
    fn resolve_with_fallbacks(
        explicit: Option<&Path>,
        no_config: bool,
        anchor: &Path,
        env: Option<&Path>,
        global: Option<&Path>,
    ) -> Result<(Self, ConfigSource, Vec<String>), ConfigError> {
        let source = ConfigSource::select(
            explicit,
            no_config,
            anchor,
            || env.map(Path::to_path_buf),
            || global.map(Path::to_path_buf),
        );
        let (config, warnings) = source.load()?;
        Ok((config, source, warnings))
    }

    /// Build the file-discovery [`ExcludeFilter`] from this config's `exclude`
    /// and `extend-exclude` plus any `extra` patterns (e.g. CLI `--exclude`).
    /// Patterns are rooted at [`ConfigSource::exclude_root`]: the directory
    /// containing a project-local config file, or `anchor` for the env and
    /// global configs and the no-config case.
    pub fn exclude_filter(
        &self,
        source: &ConfigSource,
        anchor: &Path,
        extra: &[String],
    ) -> Result<ExcludeFilter, ExcludeError> {
        let root = source.exclude_root(anchor);
        let mut patterns = self.exclude.clone();
        patterns.extend(self.extend_exclude.iter().cloned());
        patterns.extend(extra.iter().cloned());
        ExcludeFilter::new(root, &patterns)
    }

    fn load(path: &Path) -> Result<(Self, Vec<String>), ConfigError> {
        let mut stack = Vec::new();
        let table = load_merged_table(path, &mut stack, &mut Vec::new())?;
        let raw: RawConfig =
            toml::Value::Table(table)
                .try_into()
                .map_err(|err: toml::de::Error| ConfigError::Parse {
                    path: path.to_path_buf(),
                    message: err.to_string(),
                })?;
        Ok(raw.into_config())
    }

    /// Files inherited by `path`, for language-server change tracking.
    pub(crate) fn extended_paths(path: &Path) -> Result<Vec<PathBuf>, ConfigError> {
        let mut visited = Vec::new();
        load_merged_table(path, &mut Vec::new(), &mut visited)?;
        Ok(visited.into_iter().skip(1).collect())
    }
}

fn load_merged_table(
    path: &Path,
    stack: &mut Vec<PathBuf>,
    visited: &mut Vec<PathBuf>,
) -> Result<toml::Table, ConfigError> {
    let identity = path.canonicalize().map_err(|err| ConfigError::Read {
        path: path.to_path_buf(),
        message: err.to_string(),
    })?;
    if stack.contains(&identity) {
        return Err(ConfigError::Parse {
            path: path.to_path_buf(),
            message: format!("configuration extend cycle at {}", identity.display()),
        });
    }
    stack.push(identity);
    visited.push(crate::incremental::normalize_path(path));
    let result = (|| {
        let text = std::fs::read_to_string(path).map_err(|err| ConfigError::Read {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        let raw: RawConfig = toml::from_str(&text).map_err(|err| ConfigError::Parse {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        let mut table: toml::Table = toml::from_str(&text).map_err(|err| ConfigError::Parse {
            path: path.to_path_buf(),
            message: err.to_string(),
        })?;
        table.remove("extend");
        if stack.len() > 1 {
            rebase_entry_points(&mut table, path);
        }
        let Some(extend) = raw.extend else {
            return Ok(table);
        };
        let expanded = if extend == "~" {
            home_dir().unwrap_or_else(|| PathBuf::from(&extend))
        } else if let Some(rest) = extend.strip_prefix("~/") {
            home_dir()
                .map(|home| home.join(rest))
                .unwrap_or_else(|| PathBuf::from(&extend))
        } else {
            PathBuf::from(&extend)
        };
        let base = if expanded.is_absolute() {
            expanded
        } else {
            path.parent()
                .unwrap_or_else(|| Path::new("."))
                .join(expanded)
        };
        let mut inherited = load_merged_table(&base, stack, visited)?;
        merge_config_tables(&mut inherited, table);
        Ok(inherited)
    })();
    stack.pop();
    result
}

fn rebase_entry_points(table: &mut toml::Table, path: &Path) {
    let Some(project) = table.get_mut("project").and_then(toml::Value::as_table_mut) else {
        return;
    };
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    for key in ["entry-points", "extend-entry-points"] {
        let Some(points) = project.get_mut(key).and_then(toml::Value::as_array_mut) else {
            continue;
        };
        for point in points {
            if let Some(name) = point.as_str()
                && !Path::new(name).is_absolute()
            {
                *point = toml::Value::String(base.join(name).to_string_lossy().into_owned());
            }
        }
    }
}

fn merge_config_tables(base: &mut toml::Table, child: toml::Table) {
    for (key, value) in child {
        match (base.get_mut(&key), value) {
            (Some(toml::Value::Table(existing)), toml::Value::Table(incoming)) => {
                if key == "functions" {
                    *existing = incoming;
                } else {
                    if key == "format" {
                        for (canonical, legacy) in [
                            ("line-width", "line_width"),
                            ("indent-width", "indent_width"),
                        ] {
                            if incoming.contains_key(canonical) {
                                existing.remove(legacy);
                            } else if incoming.contains_key(legacy) {
                                existing.remove(canonical);
                            }
                        }
                    }
                    merge_config_tables(existing, incoming);
                }
            }
            (Some(toml::Value::Array(existing)), toml::Value::Array(incoming))
                if matches!(
                    key.as_str(),
                    "extend-exclude" | "extend-select" | "extend-entry-points"
                ) =>
            {
                existing.extend(incoming);
            }
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

impl RawConfig {
    pub(crate) fn into_config(self) -> (Config, Vec<String>) {
        let defaults = FormatConfig::default();
        let mut warnings = Vec::new();
        let config = Config {
            project: self.project,
            format: self.format.resolve(&defaults, &mut warnings),
            lint: LintConfig {
                select: self.lint.select,
                extend_select: self.lint.extend_select,
                ignore: self.lint.ignore,
                severity: self.lint.severity,
                rules: self.lint.rules,
            },
            julia: self.julia.resolve(&mut warnings),
            exclude: self.exclude,
            extend_exclude: self.extend_exclude,
        };
        (config, warnings)
    }
}

/// Walk up from `anchor` looking for a `fatou.toml`. Stops at the first match
/// or at the repository root, whichever comes first; the root itself is
/// searched, so a `fatou.toml` beside `.git` still applies. Returns `None` if
/// neither is found before the filesystem root.
///
/// The boundary keeps a project from silently inheriting a `fatou.toml` that
/// sits above its repository — a stray file in `~` or `~/projects` would
/// otherwise govern every repo under it. User-wide defaults belong in the
/// [global user config](global_config_path) instead, which is consulted (with
/// [`$FATOU_CONFIG`](CONFIG_ENV_VAR)) by [`Config::resolve`] when this walk
/// comes up empty. A tree with no `.git` ancestor at all keeps the unbounded
/// walk.
fn discover(anchor: &Path) -> Option<PathBuf> {
    for dir in anchor.ancestors() {
        let candidate = dir.join(CONFIG_FILE_NAME);
        if candidate.is_file() {
            return Some(candidate);
        }
        // `.exists()` rather than `.is_dir()`: a worktree or submodule checkout
        // has a `.git` *file* pointing at the real git directory, and it bounds
        // the walk just the same.
        if dir.join(".git").exists() {
            return None;
        }
    }
    None
}

/// Which configuration source [`Config::resolve`] loaded, carrying its path.
///
/// The distinction matters for relative exclude patterns: a project-local file
/// anchors them at its own directory, while the env and global configs have no
/// project location and anchor at the caller's directory instead (see
/// [`exclude_root`](Self::exclude_root)).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConfigSource {
    /// Loaded from an explicit `--config <path>`.
    Explicit(PathBuf),
    /// Discovered by the ancestor walk from the anchor directory.
    Discovered(PathBuf),
    /// Named by the [`$FATOU_CONFIG`](CONFIG_ENV_VAR) environment variable,
    /// used when no project config is discovered.
    Env(PathBuf),
    /// The global user config (e.g. `~/.config/fatou/fatou.toml`), used when no
    /// project config is discovered and `$FATOU_CONFIG` is unset.
    Global(PathBuf),
    /// No config file found; built-in defaults are in use.
    None,
}

impl ConfigSource {
    pub fn for_directory(explicit: Option<&Path>, no_config: bool, anchor: &Path) -> Self {
        Self::select(
            explicit,
            no_config,
            anchor,
            env_config_path,
            global_config_path,
        )
    }

    fn select(
        explicit: Option<&Path>,
        no_config: bool,
        anchor: &Path,
        env: impl FnOnce() -> Option<PathBuf>,
        global: impl FnOnce() -> Option<PathBuf>,
    ) -> Self {
        if no_config {
            Self::None
        } else if let Some(path) = explicit {
            Self::Explicit(path.to_path_buf())
        } else if let Some(path) = discover(anchor) {
            Self::Discovered(path)
        } else if let Some(path) = env() {
            Self::Env(path)
        } else if let Some(path) = global() {
            Self::Global(path)
        } else {
            Self::None
        }
    }

    pub fn load(&self) -> Result<(Config, Vec<String>), ConfigError> {
        match self.path() {
            Some(path) => Config::load(path),
            None => Ok((Config::default(), Vec::new())),
        }
    }

    /// Path of the resolved config file, if any.
    pub fn path(&self) -> Option<&Path> {
        match self {
            Self::Explicit(p) | Self::Discovered(p) | Self::Env(p) | Self::Global(p) => Some(p),
            Self::None => None,
        }
    }

    /// The directory relative exclude patterns resolve against: the config
    /// file's own directory for a project-local file, or `anchor` (the CLI
    /// working directory, or the document's directory in the LSP) for the env
    /// and global configs and the no-config case, which have no project
    /// location.
    pub fn exclude_root<'a>(&'a self, anchor: &'a Path) -> &'a Path {
        match self {
            Self::Explicit(p) | Self::Discovered(p) => p.parent().unwrap_or(anchor),
            Self::Env(_) | Self::Global(_) | Self::None => anchor,
        }
    }
}

/// Path named by the [`$FATOU_CONFIG`](CONFIG_ENV_VAR) environment variable, or
/// `None` when unset or empty (an empty value counts as unset, the usual shell
/// convention).
fn env_config_path() -> Option<PathBuf> {
    let value = std::env::var_os(CONFIG_ENV_VAR)?;
    if value.is_empty() {
        return None;
    }
    Some(PathBuf::from(value))
}

/// Path to the global user config, the fallback when no project `fatou.toml` is
/// discovered and `$FATOU_CONFIG` is unset: the first existing
/// `<dir>/fatou/fatou.toml` among the candidate directories below.
///
/// `$XDG_CONFIG_HOME` comes first everywhere — setting it is an explicit
/// opt-in. After it, `~/.config` is checked on every platform so the
/// CLI-dotfile convention works on macOS and Windows too, but it is checked
/// *after* the platform config dir on Windows: there a `~/.config` tree is
/// usually incidental (synced dotfiles, WSL interop) while `%APPDATA%` is where
/// a Windows user deliberately puts a config, so the incidental location must
/// not shadow the deliberate one. On macOS the order is reversed for the same
/// reason read the other way: `~/Library/Application Support` is a GUI-app
/// convention, and a CLI user who writes `~/.config/fatou/fatou.toml` expects it
/// to win. On Linux the two coincide (`dirs::config_dir()` is `~/.config` when
/// `$XDG_CONFIG_HOME` is unset), so the order is moot.
fn global_config_path() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = Vec::new();
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        candidates.push(PathBuf::from(xdg));
    }
    // Windows `%APPDATA%`, macOS `~/Library/Application Support`, Linux
    // `~/.config`.
    let native = native_config_dir();
    let dotfile = home_dir().map(|home| home.join(".config"));
    if cfg!(windows) {
        candidates.extend(native);
        candidates.extend(dotfile);
    } else {
        candidates.extend(dotfile);
        candidates.extend(native);
    }
    candidates
        .into_iter()
        .map(|dir| dir.join("fatou").join(CONFIG_FILE_NAME))
        .find(|path| path.is_file())
}

/// The native config directory: `%APPDATA%` on Windows, and otherwise whatever
/// [`dirs::config_dir`] reports.
///
/// On Windows `dirs::config_dir()` asks the known-folder API and ignores
/// `%APPDATA%`, so the environment is consulted first: a user (or a test
/// harness) who sets it means it.
fn native_config_dir() -> Option<PathBuf> {
    if cfg!(windows)
        && let Some(appdata) = std::env::var_os("APPDATA")
        && !appdata.is_empty()
    {
        return Some(PathBuf::from(appdata));
    }
    dirs::config_dir()
}

/// The user's home directory, preferring `$HOME` on every platform.
///
/// Same rationale as [`native_config_dir`]: on Windows `dirs::home_dir()` reads
/// the known-folder profile path and ignores `$HOME`, which would leave the
/// `~/.config` candidate unredirectable there.
fn home_dir() -> Option<PathBuf> {
    if let Some(home) = std::env::var_os("HOME")
        && !home.is_empty()
    {
        return Some(PathBuf::from(home));
    }
    dirs::home_dir()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extending_config_merges_sections_and_additive_options() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("base.toml"),
            "exclude = [\"base/\"]\nextend-exclude = [\"one/\"]\n[format]\nline-width = 40\nindent-width = 2\n[lint]\nselect = [\"unused-binding\"]\nextend-select = [\"undefined-name\"]\n[lint.severity]\nunused-binding = \"error\"\n[lint.rules.discouraged-function]\nextend-functions = { sleep = \"base\" }\n",
        ).unwrap();
        std::fs::write(
            dir.path().join("fatou.toml"),
            "extend = \"base.toml\"\nexclude = [\"child/\"]\nextend-exclude = [\"two/\"]\n[format]\nline-width = 80\n[lint]\nextend-select = [\"call-arity\"]\n[lint.severity]\nundefined-name = \"warning\"\n[lint.rules.discouraged-function]\nextend-functions = { exit = \"child\" }\n",
        ).unwrap();
        let (config, _, _) =
            Config::resolve(Some(&dir.path().join("fatou.toml")), false, dir.path()).unwrap();
        assert_eq!(config.format.line_width, 80);
        assert_eq!(config.format.indent_width, 2);
        assert_eq!(config.exclude, ["child/"]);
        assert_eq!(config.extend_exclude, ["one/", "two/"]);
        assert_eq!(config.lint.select, Some(vec!["unused-binding".into()]));
        assert_eq!(config.lint.extend_select, ["undefined-name", "call-arity"]);
        assert_eq!(config.lint.severity.len(), 2);
        assert_eq!(
            config.lint.rules.discouraged_function.lookup("sleep"),
            Some("base")
        );
        assert_eq!(
            config.lint.rules.discouraged_function.lookup("exit"),
            Some("child")
        );
    }

    #[test]
    fn extend_resolves_relative_to_each_file_and_detects_cycles() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("nested")).unwrap();
        std::fs::write(dir.path().join("base.toml"), "[format]\nindent-width = 2\n").unwrap();
        std::fs::write(
            dir.path().join("nested/middle.toml"),
            "extend = \"../base.toml\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.path().join("fatou.toml"),
            "extend = \"nested/middle.toml\"\n",
        )
        .unwrap();
        let leaf = dir.path().join("fatou.toml");
        assert_eq!(
            Config::resolve(Some(&leaf), false, dir.path())
                .unwrap()
                .0
                .format
                .indent_width,
            2
        );
        std::fs::write(dir.path().join("base.toml"), "extend = \"fatou.toml\"\n").unwrap();
        let error = Config::resolve(Some(&leaf), false, dir.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains("cycle"), "{error}");
    }

    #[test]
    fn extend_reports_missing_or_invalid_base_file() {
        let dir = tempfile::tempdir().unwrap();
        let leaf = dir.path().join("fatou.toml");
        std::fs::write(&leaf, "extend = \"missing.toml\"\n").unwrap();
        let error = Config::resolve(Some(&leaf), false, dir.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains("missing.toml"), "{error}");
        std::fs::write(dir.path().join("missing.toml"), "unknown = true\n").unwrap();
        let error = Config::resolve(Some(&leaf), false, dir.path())
            .unwrap_err()
            .to_string();
        assert!(error.contains("missing.toml"), "{error}");
        assert!(error.contains("unknown"), "{error}");
    }

    #[test]
    fn conventional_entry_points_and_explicit_overrides() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("Project.toml"), "").unwrap();
        for entry in [
            "test/runtests.jl",
            "docs/make.jl",
            "deps/build.jl",
            "benchmark/benchmarks.jl",
            "scripts/main.jl",
        ] {
            let path = dir.path().join(entry);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        let nested = dir.path().join("test");
        let mut expected = ["test/runtests.jl", "docs/make.jl", "deps/build.jl"]
            .map(|entry| crate::incremental::normalize_path(&dir.path().join(entry)))
            .to_vec();
        expected.sort();
        assert_eq!(
            ProjectConfig::default()
                .resolved_entry_points(&ConfigSource::None, &nested)
                .unwrap(),
            expected
        );
        std::fs::write(nested.join("Project.toml"), "").unwrap();
        assert_eq!(
            ProjectConfig::default()
                .resolved_entry_points(&ConfigSource::None, &nested)
                .unwrap(),
            expected
        );
        std::fs::remove_file(nested.join("Project.toml")).unwrap();
        let config: ProjectConfig = toml::from_str("entry-points = []").unwrap();
        assert!(
            config
                .resolved_entry_points(&ConfigSource::None, &nested)
                .unwrap()
                .is_empty()
        );
        let config: ProjectConfig = toml::from_str("entry-points = ['scripts/main.jl']").unwrap();
        let source = ConfigSource::None;
        assert!(
            config
                .resolved_entry_points(&source, &nested)
                .unwrap()
                .is_empty()
        );
        std::fs::remove_file(dir.path().join("Project.toml")).unwrap();
        assert!(
            ProjectConfig::default()
                .resolved_entry_points(&source, dir.path())
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn extended_entry_point_globs_keep_declaring_roots_when_inherited() {
        let dir = tempfile::tempdir().unwrap();
        for entry in ["shared/scripts/base.jl", "scripts/child.jl"] {
            let path = dir.path().join(entry);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, "").unwrap();
        }
        std::fs::write(
            dir.path().join("shared/base.toml"),
            "[project]\nentry-points = []\nextend-entry-points = ['scripts/**/*.jl']\n",
        )
        .unwrap();
        let leaf = dir.path().join("fatou.toml");
        std::fs::write(&leaf,
            "extend = 'shared/base.toml'\n[project]\nextend-entry-points = ['scripts/**/*.jl', 'scripts/child.jl']\n").unwrap();
        let (config, source, _) = Config::resolve(Some(&leaf), false, dir.path()).unwrap();
        let expected = ["shared/scripts/base.jl", "scripts/child.jl"]
            .map(|entry| crate::incremental::normalize_path(&dir.path().join(entry)));
        assert_eq!(
            config
                .project
                .resolved_entry_points(&source, dir.path())
                .unwrap(),
            expected
        );
    }

    #[test]
    fn explicit_entry_points_keep_declared_order_and_first_occurrence() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("fatou.toml");
        for entries in [["z.jl", "a.jl"], ["a.jl", "z.jl"]] {
            std::fs::write(&path, format!(
                "[project]\nentry-points = ['{}', '{}']\nextend-entry-points = ['{}', 'extra.jl']\n",
                entries[0], entries[1], entries[0],
            )).unwrap();
            let (config, source, _) = Config::resolve(Some(&path), false, dir.path()).unwrap();
            let expected = [entries[0], entries[1], "extra.jl"]
                .map(|entry| crate::incremental::normalize_path(&dir.path().join(entry)));
            assert_eq!(
                config
                    .project
                    .resolved_entry_points(&source, dir.path())
                    .unwrap(),
                expected
            );
        }
    }

    #[test]
    fn inherited_entry_points_keep_their_declaring_directory() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("shared")).unwrap();
        std::fs::write(
            dir.path().join("shared/base.toml"),
            "[project]\nentry-points = [\"scripts/main.jl\"]\n",
        )
        .unwrap();
        let leaf = dir.path().join("fatou.toml");
        std::fs::write(&leaf, "extend = \"shared/base.toml\"\n").unwrap();
        let (config, source, _) = Config::resolve(Some(&leaf), false, dir.path()).unwrap();
        assert_eq!(
            config.project.entry_points(&source).unwrap(),
            [crate::incremental::normalize_path(
                &dir.path().join("shared/scripts/main.jl")
            )]
        );
    }

    #[cfg(unix)]
    #[test]
    fn inherited_entry_points_preserve_the_config_path_alias() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("shared")).unwrap();
        std::fs::write(
            dir.path().join("shared/base.toml"),
            "[project]\nentry-points = [\"scripts/main.jl\"]\n",
        )
        .unwrap();
        std::os::unix::fs::symlink(dir.path().join("shared"), dir.path().join("alias")).unwrap();
        let leaf = dir.path().join("fatou.toml");
        std::fs::write(&leaf, "extend = \"alias/base.toml\"\n").unwrap();

        let (config, source, _) = Config::resolve(Some(&leaf), false, dir.path()).unwrap();
        assert_eq!(
            config.project.entry_points(&source).unwrap(),
            [crate::incremental::normalize_path(
                &dir.path().join("alias/scripts/main.jl")
            )]
        );
    }

    #[test]
    fn extend_replaces_function_list_and_legacy_format_alias() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join("base.toml"),
            "[format]\nline-width = 40\n[lint.rules.discouraged-function]\nfunctions = { sleep = \"base\" }\n",
        )
        .unwrap();
        let leaf = dir.path().join("fatou.toml");
        std::fs::write(
            &leaf,
            "extend = \"base.toml\"\n[format]\nline_width = 80\n[lint.rules.discouraged-function]\nfunctions = {}\n",
        )
        .unwrap();
        let (config, _, warnings) = Config::resolve(Some(&leaf), false, dir.path()).unwrap();
        assert_eq!(config.format.line_width, 80);
        assert!(
            warnings
                .iter()
                .any(|warning| warning.contains("line_width"))
        );
        assert!(config.lint.rules.discouraged_function.functions.is_empty());
    }

    #[test]
    fn defaults_are_julia_conventions() {
        let config = Config::default();
        assert_eq!(config.format.line_width, 92);
        assert_eq!(config.format.indent_width, 4);
        assert_eq!(config.format.line_ending, LineEnding::Auto);
    }

    #[test]
    fn line_ending_defaults_to_auto() {
        let raw: RawConfig = toml::from_str("[format]\n").unwrap();
        let (config, _) = raw.into_config();
        assert_eq!(config.format.line_ending, LineEnding::Auto);
    }

    #[test]
    fn parses_line_ending_variants() {
        for (key, expected) in [
            ("auto", LineEnding::Auto),
            ("lf", LineEnding::Lf),
            ("crlf", LineEnding::Crlf),
            ("native", LineEnding::Native),
        ] {
            let text = format!("[format]\nline-ending = \"{key}\"\n");
            let raw: RawConfig = toml::from_str(&text).unwrap();
            let (config, _) = raw.into_config();
            assert_eq!(config.format.line_ending, expected, "for {key}");
        }
    }

    #[test]
    fn rejects_unknown_line_ending() {
        toml::from_str::<RawConfig>("[format]\nline-ending = \"mac\"\n")
            .expect_err("unknown variant should be rejected");
    }

    #[test]
    fn parses_partial_toml() {
        let raw: RawConfig = toml::from_str("[format]\nline-width = 100\n").unwrap();
        let (config, warnings) = raw.into_config();
        assert_eq!(config.format.line_width, 100);
        assert_eq!(config.format.indent_width, 4);
        assert!(warnings.is_empty());
    }

    #[test]
    fn parses_julia_version() {
        let raw: RawConfig = toml::from_str("[julia]\nversion = \"1.6\"\n").unwrap();
        let (config, warnings) = raw.into_config();
        let range = config.julia.version.expect("version parsed");
        assert_eq!(range.min, crate::julia_version::Version::new(1, 6, 0));
        assert!(warnings.is_empty());
    }

    #[test]
    fn julia_defaults_to_no_version() {
        let (config, _) = RawConfig::default().into_config();
        assert_eq!(config.julia.version, None);
    }

    #[test]
    fn invalid_julia_version_warns_and_stays_unset() {
        let raw: RawConfig = toml::from_str("[julia]\nversion = \"nope\"\n").unwrap();
        let (config, warnings) = raw.into_config();
        assert_eq!(config.julia.version, None);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("[julia]"));
    }

    #[test]
    fn rejects_unknown_julia_key() {
        toml::from_str::<RawConfig>("[julia]\ntarget = \"1.6\"\n")
            .expect_err("unknown [julia] key should be rejected");
    }

    #[test]
    fn snake_case_keys_are_accepted_with_a_warning() {
        let raw: RawConfig =
            toml::from_str("[format]\nline_width = 100\nindent_width = 2\n").unwrap();
        let (config, warnings) = raw.into_config();
        assert_eq!(config.format.line_width, 100);
        assert_eq!(config.format.indent_width, 2);
        assert_eq!(
            warnings,
            vec![
                "`line_width` in [format] is deprecated; use `line-width`".to_string(),
                "`indent_width` in [format] is deprecated; use `indent-width`".to_string(),
            ],
        );
    }

    #[test]
    fn kebab_case_wins_when_both_forms_present() {
        let raw: RawConfig =
            toml::from_str("[format]\nline-width = 100\nline_width = 80\n").unwrap();
        let (config, warnings) = raw.into_config();
        assert_eq!(config.format.line_width, 100);
        // The deprecated key is still reported even though it is overridden.
        assert_eq!(warnings.len(), 1);
    }

    #[test]
    fn parses_lint_severity_table() {
        let raw: RawConfig = toml::from_str(
            "[lint.severity]\nunused-binding = \"error\"\nunused-import = \"hint\"\n",
        )
        .unwrap();
        let (config, _) = raw.into_config();
        assert_eq!(
            config.lint.severity.get("unused-binding"),
            Some(&Severity::Error)
        );
        assert_eq!(
            config.lint.severity.get("unused-import"),
            Some(&Severity::Hint)
        );
    }

    #[test]
    fn rejects_unknown_severity_value() {
        toml::from_str::<RawConfig>("[lint.severity]\nunused-binding = \"fatal\"\n")
            .expect_err("unknown severity should be rejected");
    }

    /// The per-rule tables under `[lint.rules]`.
    fn lint_rules(toml_text: &str) -> RulesConfig {
        let raw: RawConfig = toml::from_str(toml_text).unwrap();
        raw.into_config().0.lint.rules
    }

    #[test]
    fn absent_lint_rules_section_keeps_the_builtin_deny_list() {
        let rules = lint_rules("");
        assert_eq!(
            rules.discouraged_function.lookup("exit"),
            Some("let the caller decide when the process ends")
        );
    }

    #[test]
    fn accepts_empty_lint_rules_section() {
        let rules = lint_rules("[lint.rules]\n");
        assert_eq!(rules, RulesConfig::default());
    }

    #[test]
    fn accepts_empty_discouraged_function_table() {
        let rules = lint_rules("[lint.rules.discouraged-function]\n");
        assert_eq!(
            rules.discouraged_function,
            DiscouragedFunctionConfig::default()
        );
    }

    #[test]
    fn discouraged_function_functions_replaces_the_builtin_set() {
        let rules = lint_rules(
            "[lint.rules.discouraged-function]\nfunctions = { sleep = \"use a timer\" }\n",
        );
        let cfg = &rules.discouraged_function;
        assert_eq!(cfg.lookup("sleep"), Some("use a timer"));
        assert_eq!(cfg.lookup("exit"), None, "the built-ins are replaced");
    }

    #[test]
    fn discouraged_function_extend_functions_adds_to_the_builtin_set() {
        let rules = lint_rules(
            "[lint.rules.discouraged-function]\nextend-functions = { sleep = \"use a timer\" }\n",
        );
        let cfg = &rules.discouraged_function;
        assert_eq!(cfg.lookup("sleep"), Some("use a timer"));
        assert!(cfg.lookup("exit").is_some(), "the built-ins survive");
    }

    #[test]
    fn discouraged_function_extend_overrides_a_default_entry() {
        let rules = lint_rules(
            "[lint.rules.discouraged-function]\nextend-functions = { exit = \"say why\" }\n",
        );
        assert_eq!(rules.discouraged_function.lookup("exit"), Some("say why"));
    }

    #[test]
    fn discouraged_function_empty_functions_table_disables_the_rule() {
        let rules = lint_rules("[lint.rules.discouraged-function]\nfunctions = {}\n");
        let cfg = &rules.discouraged_function;
        assert_eq!(cfg.lookup("exit"), None);
        assert!(cfg.resolved().is_empty());
    }

    #[test]
    fn discouraged_function_lookup_agrees_with_resolved() {
        let rules = lint_rules(
            "[lint.rules.discouraged-function]\n\
             functions = { sleep = \"use a timer\" }\n\
             extend-functions = { sleep = \"reworded\", exit = \"say why\" }\n",
        );
        let cfg = &rules.discouraged_function;
        let resolved = cfg.resolved();
        assert_eq!(
            resolved,
            BTreeMap::from([("sleep", "reworded"), ("exit", "say why")])
        );
        for (name, suggestion) in &resolved {
            assert_eq!(cfg.lookup(name), Some(*suggestion));
        }
    }

    #[test]
    fn rejects_unknown_rule_id_table() {
        let err = toml::from_str::<RawConfig>("[lint.rules.discouraged-funktion]\n")
            .expect_err("an unknown rule table should be rejected");
        assert!(
            err.to_string().contains("discouraged-funktion"),
            "the typo should be named: {err}"
        );
    }

    #[test]
    fn rejects_unknown_field_in_discouraged_function() {
        toml::from_str::<RawConfig>("[lint.rules.discouraged-function]\nfuncs = {}\n")
            .expect_err("an unknown key in a rule table should be rejected");
    }

    #[test]
    fn rejects_snake_case_in_discouraged_function() {
        toml::from_str::<RawConfig>("[lint.rules.discouraged-function]\nextend_functions = {}\n")
            .expect_err("rule-table keys are kebab-case only");
    }

    #[test]
    fn parses_top_level_exclude_and_extend_exclude() {
        let raw: RawConfig =
            toml::from_str("exclude = [\"vendor/\"]\nextend-exclude = [\"generated/\"]\n").unwrap();
        let (config, warnings) = raw.into_config();
        assert_eq!(config.exclude, vec!["vendor/".to_string()]);
        assert_eq!(config.extend_exclude, vec!["generated/".to_string()]);
        assert!(warnings.is_empty());
    }

    #[test]
    fn exclude_defaults_to_empty() {
        let config = Config::default();
        assert!(config.exclude.is_empty());
        assert!(config.extend_exclude.is_empty());
    }

    #[test]
    fn exclude_filter_combines_config_and_extra_patterns() {
        let config = Config {
            exclude: vec!["vendor/".to_string()],
            extend_exclude: vec!["generated/".to_string()],
            ..Config::default()
        };
        let filter = config
            .exclude_filter(
                &ConfigSource::None,
                Path::new("/tmp"),
                &["cli/".to_string()],
            )
            .unwrap()
            .with_force_exclude(true);
        for dir in ["vendor", "generated", "cli"] {
            assert!(
                filter.force_excludes(Path::new(&format!("/tmp/{dir}/a.jl"))),
                "{dir} should be excluded"
            );
        }
        assert!(!filter.force_excludes(Path::new("/tmp/src/a.jl")));
    }

    #[test]
    fn exclude_filter_roots_at_config_file_directory() {
        let config = Config {
            exclude: vec!["vendor/".to_string()],
            ..Config::default()
        };
        let filter = config
            .exclude_filter(
                &ConfigSource::Discovered(PathBuf::from("/project/fatou.toml")),
                Path::new("/elsewhere"),
                &[],
            )
            .unwrap()
            .with_force_exclude(true);
        assert!(filter.force_excludes(Path::new("/project/vendor/a.jl")));
        // Outside the config root, patterns cannot apply.
        assert!(!filter.force_excludes(Path::new("/elsewhere/vendor/a.jl")));
    }

    #[test]
    fn exclude_filter_roots_global_config_at_anchor() {
        let config = Config {
            exclude: vec!["vendor/".to_string()],
            ..Config::default()
        };
        // The global config has no project location, so its patterns apply
        // relative to the caller's directory, not `~/.config/fatou`.
        let filter = config
            .exclude_filter(
                &ConfigSource::Global(PathBuf::from("/home/u/.config/fatou/fatou.toml")),
                Path::new("/project"),
                &[],
            )
            .unwrap()
            .with_force_exclude(true);
        assert!(filter.force_excludes(Path::new("/project/vendor/a.jl")));
    }

    #[test]
    fn discovery_walks_up_to_a_config_in_an_ancestor() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("src/deep");
        std::fs::create_dir_all(&nested).unwrap();
        let config = dir.path().join(CONFIG_FILE_NAME);
        std::fs::write(&config, "[format]\nline-width = 70\n").unwrap();

        assert_eq!(discover(&nested), Some(config));
    }

    #[test]
    fn discovery_stops_at_the_repository_root() {
        let dir = tempfile::tempdir().unwrap();
        // A stray config above the repo must not govern the project inside it.
        std::fs::write(
            dir.path().join(CONFIG_FILE_NAME),
            "[format]\nline-width = 70\n",
        )
        .unwrap();
        let repo = dir.path().join("repo");
        let nested = repo.join("src");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir(repo.join(".git")).unwrap();

        assert_eq!(discover(&nested), None);
    }

    /// The boundary directory is searched before the walk stops, so the usual
    /// layout (`fatou.toml` beside `.git`) still resolves.
    #[test]
    fn discovery_finds_a_config_at_the_repository_root() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("src");
        std::fs::create_dir_all(&nested).unwrap();
        std::fs::create_dir(dir.path().join(".git")).unwrap();
        let config = dir.path().join(CONFIG_FILE_NAME);
        std::fs::write(&config, "[format]\nline-width = 70\n").unwrap();

        assert_eq!(discover(&nested), Some(config));
    }

    /// A worktree or submodule checkout has a `.git` file, not a directory; it
    /// bounds the walk just the same.
    #[test]
    fn a_dot_git_file_bounds_the_walk() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(
            dir.path().join(CONFIG_FILE_NAME),
            "[format]\nline-width = 70\n",
        )
        .unwrap();
        let worktree = dir.path().join("worktree");
        std::fs::create_dir_all(&worktree).unwrap();
        std::fs::write(worktree.join(".git"), "gitdir: ../repo/.git/worktrees/w\n").unwrap();

        assert_eq!(discover(&worktree), None);
    }

    /// A tree with no `.git` ancestor keeps the unbounded walk, so a plain
    /// directory of scripts still picks up a config above it.
    #[test]
    fn discovery_is_unbounded_outside_a_repository() {
        let dir = tempfile::tempdir().unwrap();
        let nested = dir.path().join("a/b/c");
        std::fs::create_dir_all(&nested).unwrap();
        let config = dir.path().join(CONFIG_FILE_NAME);
        std::fs::write(&config, "[format]\nline-width = 70\n").unwrap();

        assert_eq!(discover(&nested), Some(config));
    }

    /// The repo boundary stops project discovery, not resolution: the global
    /// config still applies below it.
    #[test]
    fn global_config_applies_below_the_repository_boundary() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(&repo).unwrap();
        std::fs::create_dir(repo.join(".git")).unwrap();
        std::fs::write(
            dir.path().join(CONFIG_FILE_NAME),
            "[format]\nline-width = 70\n",
        )
        .unwrap();
        let global = dir.path().join("global.toml");
        std::fs::write(&global, "[format]\nline-width = 60\n").unwrap();

        let (config, source, _) =
            Config::resolve_with_fallbacks(None, false, &repo, None, Some(&global)).unwrap();

        assert_eq!(config.format.line_width, 60);
        assert_eq!(source, ConfigSource::Global(global));
    }

    #[test]
    fn no_config_returns_defaults() {
        let (config, source, warnings) =
            Config::resolve(None, true, Path::new("/nonexistent")).unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(source, ConfigSource::None);
        assert!(warnings.is_empty());
    }

    /// `--no-config` must skip the env and global fallbacks too, not just
    /// project discovery.
    #[test]
    fn no_config_skips_env_and_global() {
        let dir = tempfile::tempdir().unwrap();
        let env = dir.path().join("env.toml");
        let global = dir.path().join("global.toml");
        std::fs::write(&env, "[format]\nline-width = 50\n").unwrap();
        std::fs::write(&global, "[format]\nline-width = 60\n").unwrap();
        let (config, source, _) =
            Config::resolve_with_fallbacks(None, true, dir.path(), Some(&env), Some(&global))
                .unwrap();
        assert_eq!(config, Config::default());
        assert_eq!(source, ConfigSource::None);
    }

    #[test]
    fn discovered_config_wins_over_env_and_global() {
        let dir = tempfile::tempdir().unwrap();
        let project = dir.path().join(CONFIG_FILE_NAME);
        let global = dir.path().join("global.toml");
        std::fs::write(&project, "[format]\nline-width = 70\n").unwrap();
        std::fs::write(&global, "[format]\nline-width = 60\n").unwrap();
        let (config, source, _) =
            Config::resolve_with_fallbacks(None, false, dir.path(), None, Some(&global)).unwrap();
        assert_eq!(config.format.line_width, 70);
        assert_eq!(source, ConfigSource::Discovered(project));
    }

    #[test]
    fn env_config_wins_over_global() {
        let dir = tempfile::tempdir().unwrap();
        let env = dir.path().join("env.toml");
        let global = dir.path().join("global.toml");
        std::fs::write(&env, "[format]\nline-width = 50\n").unwrap();
        std::fs::write(&global, "[format]\nline-width = 60\n").unwrap();
        let (config, source, _) =
            Config::resolve_with_fallbacks(None, false, dir.path(), Some(&env), Some(&global))
                .unwrap();
        assert_eq!(config.format.line_width, 50);
        assert_eq!(source, ConfigSource::Env(env));
    }

    #[test]
    fn global_config_applies_without_a_project_config() {
        let dir = tempfile::tempdir().unwrap();
        let global = dir.path().join("global.toml");
        std::fs::write(&global, "[format]\nline-width = 60\n").unwrap();
        let (config, source, _) =
            Config::resolve_with_fallbacks(None, false, dir.path(), None, Some(&global)).unwrap();
        assert_eq!(config.format.line_width, 60);
        assert_eq!(source, ConfigSource::Global(global));
    }

    /// A set but dangling `$FATOU_CONFIG` (or an unparsable one) is a hard
    /// error, not a silent fall-through that would hide a typo indefinitely.
    #[test]
    fn broken_env_config_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("nope.toml");
        Config::resolve_with_fallbacks(None, false, dir.path(), Some(&missing), None)
            .expect_err("a dangling $FATOU_CONFIG must not be silently ignored");

        let broken = dir.path().join("broken.toml");
        std::fs::write(&broken, "[format\n").unwrap();
        Config::resolve_with_fallbacks(None, false, dir.path(), Some(&broken), None)
            .expect_err("an unparsable $FATOU_CONFIG must not be silently ignored");
    }

    #[test]
    fn broken_global_config_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let broken = dir.path().join("global.toml");
        std::fs::write(&broken, "line-width = 60\n").unwrap();
        Config::resolve_with_fallbacks(None, false, dir.path(), None, Some(&broken))
            .expect_err("an invalid global config must not be silently ignored");
    }

    #[test]
    fn empty_env_var_counts_as_unset() {
        // SAFETY: single-threaded test process section; no other thread reads
        // the environment concurrently here.
        unsafe {
            std::env::set_var(CONFIG_ENV_VAR, "");
        }
        let path = env_config_path();
        unsafe {
            std::env::remove_var(CONFIG_ENV_VAR);
        }
        assert!(path.is_none());
    }
}
