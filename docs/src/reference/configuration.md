# Configuration

<span id="configuration-reference"></span>

Fatou is configured with a TOML file named `fatou.toml`. Every key is optional,
so a config only needs to mention what you want to change from the defaults.
Unknown keys are rejected with an error, which means a typo never silently falls
back to a default.

Configure the [dprint plugin](../guide/integrations.md#configuration) through
the `fatou` object in `dprint.json`.

This project config excludes vendored files, sets the formatting line width, and
disables one lint rule.

```toml
exclude = ["vendored/"]

[format]
line-width = 100

[lint]
ignore = ["unused-argument"]
```

## Editor support

Fatou publishes a [JSON Schema](https://json-schema.org/) for `fatou.toml`, so
editors with TOML support can offer key and value completion, inline
documentation, and validation while you edit the configuration.

Use <https://fatou.dev/fatou.schema.json> as the schema URL.

The schema is generated from the same configuration types Fatou uses at runtime
and checked for drift in the test suite.

### VS Code and Even Better TOML

With the [Even Better
TOML](https://marketplace.visualstudio.com/items?itemName=tamasfe.even-better-toml)
extension installed, add this association to your user or workspace
`settings.json`:

```jsonc
{
  "evenBetterToml.schema.associations": {
    "^(.*/)?fatou\\.toml$": "https://fatou.dev/fatou.schema.json"
  }
}
```

### Inline schema directive

Editors that recognize Taplo's schema directive can select the schema from the
configuration file itself:

```toml
#:schema https://fatou.dev/fatou.schema.json
```

Other editors and language servers, including Helix, Neovim with `taplo-lsp`,
Zed, and IntelliJ, can use the same URL through their TOML schema association
settings.

## Where Fatou looks for a config

For a given file, Fatou walks up from the file's directory through its
ancestors, and uses the first `fatou.toml` it finds. The usual layout is a
single `fatou.toml` beside `.git` at the root of the project. Both CLI file
arguments and files found during a recursive run use this per-file lookup, as
does the language server.

When formatting standard input, Fatou starts from the working directory. Supply
`--stdin-file-path <PATH>` to `fatou format` or `fatou parse` to start from that
file's directory. Fatou reads the source from stdin, and the supplied path can
point to a file that has yet to be saved.

The search stops at the repository root. See the full [resolution
order](#resolution-order) below for discovery rules and fallback paths.

### User-wide defaults

Use a global config to share settings across projects. When Fatou finds no
project `fatou.toml`, it looks in your user config directory, typically
`~/.config/fatou/fatou.toml`.

To use a config on a synced drive, set `FATOU_CONFIG` to its absolute path. A
non-empty value shadows the global config entirely. An unset or empty value uses
the normal user config location. Relative paths resolve from the process's
working directory; use an absolute path in editor settings.

In VS Code, add this to your user `settings.json`, then run **Fatou: Restart
Server**:

```json
{
  "fatou.serverEnv": {
    "FATOU_CONFIG": "P:/Softwares/fatou.toml"
  }
}
```

Project configs take precedence over user-wide defaults.

A missing or malformed config file makes the CLI fail. The language server logs
a configuration warning in the Fatou output channel and uses editor settings or
built-in defaults. Fix the file and restart the server to apply it.

The language server uses the same discovery rules as the CLI. It watches project
`fatou.toml` files and files reached through `extend`. An edit to the primary
global or `FATOU_CONFIG` file is picked up when the server restarts.

### Bypassing discovery

On the command line, `--config <PATH>` loads an explicit file and skips
discovery altogether, and `--no-config` ignores every file (project,
`FATOU_CONFIG`, and global) and runs with the built-in defaults.

### Resolution order

Fatou uses the first source that applies:

1. `--config <PATH>`, which loads that file and skips discovery.
2. `--no-config`, which ignores every file and uses the built-in defaults.
3. The nearest `fatou.toml`, found by walking up from the file's directory. The
   walk stops at the repository root (the directory holding `.git`, whether a
   directory or a file), inclusive. This also bounds worktrees and submodules. A
   directory with no `.git` ancestor is walked to the filesystem root.
4. `$FATOU_CONFIG`, when set and non-empty. A missing or malformed file here is
   a configuration error.
5. The first existing global user config in the platform's search order below.
6. The built-in defaults.

Fatou selects one source without merging it with the other fallbacks. A config
inherits another file only through an explicit `extend`. If a parent directory
excludes a subtree, discovery skips that subtree before it reads any config
inside it. Once the walk enters a directory with its own config, that config
controls the files and directories below it.

Fatou checks the global config paths in this order.

  | Platform | First                                       | Second                       | Third                                            |
  | -------- | ------------------------------------------- | ---------------------------- | ------------------------------------------------ |
  | Linux    | `$XDG_CONFIG_HOME/fatou/fatou.toml`, if set | `~/.config/fatou/fatou.toml` | —                                                |
  | macOS    | `$XDG_CONFIG_HOME/fatou/fatou.toml`, if set | `~/.config/fatou/fatou.toml` | `~/Library/Application Support/fatou/fatou.toml` |
  | Windows  | `$XDG_CONFIG_HOME/fatou/fatou.toml`, if set | `%APPDATA%/fatou/fatou.toml` | `~/.config/fatou/fatou.toml`                     |

### Extending another config

Use `extend` to inherit settings from a shared file and override individual
keys. The example changes only the formatter's line width.

```toml
extend = "../shared/fatou.toml"

[format]
line-width = 100
```

`extend` resolves relative to the file that declares it. Absolute paths and `~/`
paths also work. Missing files and inheritance cycles are configuration errors.

Sections merge key by key. Values in the extending file win, including lists
such as `exclude`, `select`, and `ignore`. `extend-exclude` and `extend-select`
lists accumulate across the chain, with inherited entries first.

Inherited `[project] entry-points` remain relative to the file that declares
them. Exclude patterns in an inherited file apply relative to the extending
config's directory, or to the working or document directory for an environment
or global config. See [top-level keys](#top-level-keys) for exclusion behavior.

## Top-level keys

  | Key              | Type             | Default | Description                                 |
  | ---------------- | ---------------- | ------- | ------------------------------------------- |
  | `extend`         | string           | unset   | Path to another config file to inherit.     |
  | `exclude`        | array of strings | `[]`    | Patterns to exclude from file discovery.    |
  | `extend-exclude` | array of strings | `[]`    | Additional patterns, appended to `exclude`. |

### Excluding files

`exclude` and `extend-exclude` take gitignore-style patterns. `extend-exclude`
adds to the `exclude` list. Patterns resolve relative to the directory
containing the selected project or explicit config. For a `FATOU_CONFIG` or
global config, they resolve relative to the working directory on the command
line or the document's directory in the language server, rather than the config
file's own directory.

Files named explicitly on the command line are processed even when they match a
pattern, unless `--force-exclude` is passed. Extra patterns can be added per run
with `--exclude` on `fatou format` and `fatou lint`.

```toml
# Keep inherited exclusions and skip this file too.
extend-exclude = ["generated.jl"]
```

## `[project]`

  | Key                   | Type             | Default                  | Description                      |
  | --------------------- | ---------------- | ------------------------ | -------------------------------- |
  | `entry-points`        | array of strings | Conventional files below | Replace the script entry points. |
  | `extend-entry-points` | array of strings | `[]`                     | Add script entry points.         |

### Checking standalone scripts

The default `entry-points` list contains `test/runtests.jl`, `docs/make.jl`, and
`deps/build.jl`. Fatou discovers these files relative to Julia projects above
the lint target or open document, stopping at the repository boundary. Missing
default files are ignored. Setting `entry-points` replaces the default list;
`entry-points = []` disables it. `extend-entry-points` adds paths to either the
defaults or an explicit replacement list. Fatou does not infer benchmark files
or other include-graph roots.

Configured paths can be literal files or globs, relative to the containing
configuration file. Globs such as `scripts/**/*.jl` expand to Julia files, honor
`.gitignore`, and contribute no files when unmatched. Invalid globs and missing
explicit literal paths are errors. Paths remain relative to the configuration
file when using `--config`, `FATOU_CONFIG`, or a global config. Duplicate paths
are ignored. Set entry points in `fatou.toml`. Explicit paths also work for
scripts outside a Julia package.

```toml
[project]
extend-entry-points = ["scripts/**/*.jl"]
```

Entry points let Fatou resolve names across static `include("path")` calls. The
[`undefined-name`](rules.md#undefined-name) rule is enabled by default for entry
points and their included files. An explicit `[lint] select` replaces these
defaults; `ignore = ["undefined-name"]` disables the rule.

Configuring entry points does not add files to the lint targets. Included files
can contribute definitions even when excluded from diagnostic reporting. Dynamic
includes or dependencies that cannot be analyzed can prevent undefined-name
checking. Fatou reports missing includes as errors and can emit
`analysis-incomplete` notices when it lacks information to check a program.

If `main.jl` includes `settings.jl` and `worker.jl`, functions in `worker.jl`
can use globals defined in `settings.jl`. Separate entry points do not share
globals, even when they include the same helper file. Findings identify the
entry point and module where the name is undefined.

For CLI linting, Fatou resolves imports in an included file using the Julia
project of its entry point. By default, Fatou looks for the project from the
entry point's directory. An explicit `JULIA_PROJECT` can select an environment
for the scripts in a run.

Run `fatou lint .` to check the discovered Julia files. Running
`fatou lint scripts/main.jl` reports findings only in that file. Its includes
still supply resolution context. The language server also uses unsaved changes
in included files.

## `[julia]`

  | Key       | Type   | Default | Description                                                       |
  | --------- | ------ | ------- | ----------------------------------------------------------------- |
  | `version` | string | unset   | Target Julia version or support range for compatibility checking. |

`version` supplies the support range used by
[`julia-version-compat`](rules.md#julia-version-compat). It accepts Julia Pkg
compatibility expressions: `"1.6"` means at least Julia 1.6.0 and below 2.0.0,
`"1.6 - 1.11"` is an inclusive range, and commas form unions. Compatibility
checks use the lowest supported version in the range.

When unset, Fatou discovers the target from `Project.toml`'s `[compat].julia`,
then `Manifest.toml`'s `julia_version`. The `--julia-version` flag on
`fatou lint` overrides this setting. An invalid expression produces a warning
and leaves the setting unset.

```toml
[julia]
version = "1.6"
```

## Julia syntax editions

<span id="choosing-a-syntax-edition"></span>

Julia's syntax edition controls which grammar Fatou parses. Declare it in
`Project.toml` alongside the runtime range used for compatibility linting.

```toml
[compat]
julia = "1.6"

[syntax]
julia_version = "1.14"
```

Fatou supports editions **1.13, 1.14, and 1.15**.

  | Source context             | Selection order                                                          | Default                  |
  | -------------------------- | ------------------------------------------------------------------------ | ------------------------ |
  | Package source             | Owning project's `[syntax].julia_version`, then minimum `[compat].julia` | 1.13                     |
  | Script                     | Active project's `[syntax].julia_version`, then minimum `[compat].julia` | Latest supported edition |
  | Manifest dependency        | Matching dependency entry's `syntax.julia_version`                       | 1.13                     |
  | Standalone source or stdin | No project metadata                                                      | Latest supported edition |

Versions below 1.13 select 1.13. Other versions select the greatest supported
edition no newer than that version, capped at 1.15. Patch versions do not change
the edition. Fatou finds the active Julia project for a script through
`JULIA_PROJECT` or project discovery.

A manifest dependency uses its own `syntax.julia_version` field, defaulting to
1.13 when absent. The manifest's top-level `julia_version` describes the runtime
and never selects a syntax edition. Fatou reads this metadata statically.

Use `--syntax-edition` for a command-local override. Dependencies keep their
recorded editions.

```sh
fatou format --safe --syntax-edition 1.13 src/Example.jl
fatou lint --syntax-edition 1.14 src/Example.jl
fatou parse --syntax-edition 1.14 --to sexpr src/Example.jl
fatou debug format --syntax-edition 1.14 src/Example.jl
```

The flag accepts only supported editions. Use `--julia-version` or
`[julia].version` to set the runtime range for compatibility checks.

Use `fatou parse --to sexpr` for parser debugging. Its output can change between
Fatou releases even when you select an explicit syntax edition.

Includes inherit the loading program's edition, even across project boundaries.
When several programs include the same file, Fatou analyzes every context and
combines diagnostics. Formatting and fixes require agreement across those
contexts and valid output in every edition.

The language server honors unsaved project and manifest edits immediately.
Malformed metadata selects the role's default edition for analysis and reports
an error. Fatou withholds source rewrites until the metadata is valid or a CLI
override supplies a certain edition. Tokens, folding, and the document outline
use the owning package's context first, then configured entry-point order.

## `[format]`

<span id="formatting"></span>

  | Key            | Type    | Default  | Description                                                |
  | -------------- | ------- | -------- | ---------------------------------------------------------- |
  | `line-width`   | integer | `92`     | The width the formatter tries to keep lines within.        |
  | `indent-width` | integer | `4`      | Number of spaces per indentation level.                    |
  | `line-ending`  | string  | `"auto"` | The newline style emitted at the end of each line.         |
  | `safe`         | boolean | `false`  | Verify that formatting preserves the program and comments. |

`line-width` and `indent-width` can be overridden per run with the
`--line-width` and `--indent-width` flags on `fatou format`.

`safe = true` verifies that formatting preserves program structure and comments
in both the CLI and language server. Malformed or unverifiable input, changed
program structure, or changed comments cause an error without writing files or
returning formatting edits. Range formatting verifies the entire document,
including code outside the selection. `fatou format --safe` enables verification
even when the config sets `safe = false`.

`line-ending` accepts:

- `auto` (default): mirror the source file's first line ending, defaulting to
  `lf` when the file has none.
- `lf`: always `\n` (Unix).
- `crlf`: always `\r\n` (Windows).
- `native`: `\n` on Unix, `\r\n` on Windows.

This config allows longer lines, uses Unix line endings, and verifies the
formatted result.

```toml
[format]
line-width = 100
line-ending = "lf"
safe = true
```

> **Deprecation**: the snake_case keys `line_width` and `indent_width` are still
> accepted but print a warning. Use the kebab-case `line-width` and
> `indent-width` instead.

## `[lint]`

  | Key             | Type             | Default | Description                                                   |
  | --------------- | ---------------- | ------- | ------------------------------------------------------------- |
  | `select`        | array of strings | unset   | Base rule IDs to enable, replacing the defaults when set.     |
  | `extend-select` | array of strings | `[]`    | Additional rule IDs to enable alongside `select` or defaults. |
  | `ignore`        | array of strings | `[]`    | Rule IDs to disable, including those in `extend-select`.      |
  | `severity`      | table            | `{}`    | Per-rule severity overrides.                                  |
  | `rules`         | table            | `{}`    | Per-rule option tables.                                       |

### Choosing lint rules

Most rules run by default. See [Lint rules](rules.md) for all rule IDs and which
rules are opt-in. Fatou warns about unrecognized IDs in `select`,
`extend-select`, `ignore`, or `severity`.

Fatou starts with the defaults, or `select` when set, adds `extend-select`, and
then removes rules in `ignore`. Repeated IDs do not run a rule more than once.
An empty `select = []` disables the defaults; `extend-select` can still add
rules.

Default rule selection depends on the file context:

- Workspace package files also enable rules that need project resolution.
- Declared script entry points and their static includes also enable
  `undefined-name`.
- Loose files use the conservative defaults listed in the rule reference.

An explicit `select` replaces all of these context-dependent defaults.

`[lint.severity]` maps a rule ID to the severity its findings report, one of
`"error"`, `"warning"`, `"info"`, or `"hint"`. Rules not listed keep their
default severity.

This config adds `undefined-name` to the defaults, sets its severity to `error`,
and disables `unused-binding`.

```toml
[lint]
extend-select = ["undefined-name"]
ignore = ["unused-binding"]

[lint.severity]
undefined-name = "error"
```

## `[lint.rules.<id>]`

<span id="tuning-a-rule"></span>

Configure rule options in a table named after the rule ID. Only rules with
options accept a table. Unknown rule IDs or option keys in these tables are
configuration errors. Set severity separately in [`[lint.severity]`](#lint).

### `[lint.rules.discouraged-function]`

Options for [`discouraged-function`](rules.md#discouraged-function). Both keys
are tables mapping a function name to the suggestion shown in the diagnostic.

  | Key                | Type  | Default          | Description                                                                    |
  | ------------------ | ----- | ---------------- | ------------------------------------------------------------------------------ |
  | `functions`        | table | the built-in set | Replaces the built-in deny-list.                                               |
  | `extend-functions` | table | `{}`             | Adds to `functions`; an entry here also wins over a built-in of the same name. |

The built-in set covers Base functions with process-wide or memory-unsafe
effects: `exit`, `cd`, `redirect_stdout`, `redirect_stderr`, `unsafe_load`,
`unsafe_store!`, `unsafe_wrap`, `unsafe_string`, `pointer_from_objref`, and
`unsafe_pointer_to_objref`.

Setting `functions = {}` removes the built-in list; only entries in
`extend-functions`, if any, are then checked.

```toml
# Add to the built-in list.
[lint.rules.discouraged-function]
extend-functions = { sleep = "use a timer instead of blocking the task" }

# Or replace the built-in list.
# functions = { my_legacy_helper = "call `new_helper` instead" }
```
