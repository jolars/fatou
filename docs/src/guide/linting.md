# Linting

Fatou checks Julia source without executing it. After
[installation](../installation.md), run the linter from your project directory.

## Check files

Check one file or a directory of Julia files:

```sh
fatou lint src/example.jl
fatou lint .
```

Directory walks honor `.gitignore` and the exclusions in `fatou.toml`.
Explicitly named files are still checked unless you add `--force-exclude`. See
[excluding files](../reference/configuration.md#excluding-files).

Findings include a source location, rule ID, and explanation. Use the exit
status to gate CI:

  | Status | Meaning                                                                                                                   |
  | ------ | ------------------------------------------------------------------------------------------------------------------------- |
  | `0`    | No lint findings or parse errors.                                                                                         |
  | `1`    | Lint findings or parse errors. With `--fix`, this means they remain after fixing.                                         |
  | `2`    | The command encountered an error, such as a bad configuration, an unreadable file, or a failure to serialize diagnostics. |

Fix parse errors before expecting lint rules to run on that file. Informational
`analysis-incomplete` notices explain skipped analysis and do not fail the
check.

For compact output or machine-readable diagnostics:

```sh
fatou lint --output concise .
fatou lint --output json .
```

With `--output json`, a completed check writes one JSON array to stdout. The
array contains diagnostics, including any parse errors and analysis notices, and
is empty (`[]`) when there are none. Each diagnostic has these fields:

  | Field      | Value                                                                                                                                                       |
  | ---------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------- |
  | `rule`     | Rule ID or diagnostic code.                                                                                                                                 |
  | `severity` | `error`, `warning`, `info`, or `hint`.                                                                                                                      |
  | `path`     | Source path as a string, or `null` if unavailable.                                                                                                          |
  | `range`    | Source span with integer `start` and `end` offsets.                                                                                                         |
  | `message`  | An object with a `name`, a `body`, and a `suggestion` that can be `null`.                                                                                   |
  | `fixes`    | An array of replacement objects, each with a `description`, replacement `content`, `start` and `end` offsets, and an `applicability` of `safe` or `unsafe`. |

Diagnostic and fix spans use zero-based UTF-8 byte offsets from the start of the
source file. The start is inclusive and the end is exclusive.

If execution fails after the command-line arguments have been parsed, JSON mode
writes an object such as
`{"error":"failed to serialize lint diagnostics: path contains invalid UTF-8 characters"}`
to stdout and exits with status `2`. A reported path must be valid UTF-8 to
appear in a diagnostic array. With `--fix`, an output error can occur after
edits have already been written.

Human-readable diagnostics in pretty and concise modes, warnings, summaries, and
error messages go to stderr. Argument parsing errors also go to stderr.

## Choose rules

The [Lint rules](../reference/rules.md) reference lists each rule and whether it
runs by default. Change the selection in `fatou.toml`:

```toml
[lint]
extend-select = ["undefined-name"]
ignore = ["unused-argument"]
```

`extend-select` adds rules while preserving the default selection. `select`
replaces that selection, and `ignore` removes rules. See
[Configuration](../reference/configuration.md#choosing-lint-rules) for severity
overrides and rule-specific options.

Rules that resolve names need project context. For standalone programs spread
across included files, declare their entry points:

```toml
[project]
entry-points = ["scripts/main.jl"]
```

This enables undefined-name checking for the program and its static includes.
Run `fatou lint .` to report findings throughout the discovered files; linting
only the entry-point file uses includes as context but reports findings only in
that file. See [checking standalone
scripts](../reference/configuration.md#checking-standalone-scripts) for the
limits of static analysis.

## Apply fixes

Apply safe fixes in place, then format the rewritten code:

```sh
fatou lint --fix .
fatou format .
```

Review the changes and remaining findings. A fix may change code without
choosing its final layout, so formatting runs separately afterward. Some
findings require manual edits.

To also apply fixes marked unsafe, use `fatou lint --fix --unsafe-fixes .`.
These can change behavior and need review. The rule reference describes the
fixes each rule offers.

## Suppress a finding

Put a suppression comment before the code it applies to:

```julia
# fatou-ignore unused-argument: the callback requires this signature
on_event(event) = nothing
```

`# fatou-ignore <rule>: <reason>` suppresses that rule on the next statement or
construct, including its body. To suppress a named rule throughout a file, use
`# fatou-ignore-file <rule>: <reason>`. Give each rule its own directive; rule
names are not comma-separated.

These are line comments, not `#= ... =#` block comments. They suppress lint
findings without disabling formatting, and they cannot suppress parse errors.
For a rule the entire project should disable, use `[lint] ignore` instead.

See [Language server](language-server.md#format-code-and-fix-problems) for
diagnostics and fixes while editing, and [Integrations](integrations.md) for
automated checks.
