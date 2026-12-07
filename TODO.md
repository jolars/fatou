# TODOs

## 1.0.0 preparation

- [x] Make the parser API extensible. Mark `SyntaxEdition`, `SyntaxKind`,
  `Expr`, and the Markdown AST enums that can grow as non-exhaustive. Expose
  `SyntaxEdition::ALL` as a slice. Document that the default tracks the latest
  supported edition and that an expression can move from `Expr::Other` to a
  typed variant.
- [x] Give single-edit and batched reparsing the same validation contract.
  Reject stale edits with `None` and guarantee that a successful reparse
  matches a fresh parse under the same options. Treat reparse tiers as
  instrumentation.
- [ ] Decide whether to expose an extensible parser diagnostic classification
  or keep the oracle-specific kind private. Document how CST shape can evolve
  and that raw Rowan kind numbers and oracle S-expressions are version-specific.
- [ ] Narrow the formatter API to text, verified text, CST, and range
  formatting. Make the layout IR, lowering, and printer private. Provide
  extensible construction for `FormatStyle`, `FormatOptions`, and
  `ParseOptions`. Decide whether to commit to Rowan interoperability across
  the parser and formatter crates.
- [x] Return a typed error for invalid range formatting selections. Reserve
  `Ok(None)` for valid selections the formatter skips. Document UTF-8 byte
  offsets and how the replacement span can widen.
- [ ] Define the root `fatou` package's supported surface around the CLI,
  configuration, and LSP integration. Narrow its Rust exports or put internal
  APIs behind an explicitly unstable opt-in.
- [ ] Define CLI exit statuses for findings, formatting drift, and execution
  errors. Propagate lint JSON serialization failures, including for non-UTF-8
  paths, and document the array schema, byte ranges, and stdout/stderr
  behavior.
- [ ] Decouple CLI format verification from the latest syntax edition. Keep
  verification behavior stable for invocations pinned to an explicit edition
  and account for files shared by multiple project contexts.
- [ ] Publish the 1.x compatibility policy for the CLI and both Rust crates.
  Document which interfaces are stable, how formatter output and lint
  diagnostics and defaults can evolve, and when scripts should pin an exact
  version.

## Documentation

- [ ] **Formatting docstrings (opt-in):** only consider docstring reflow after
  corpus validation. Gate it behind `[format] docstrings = true` and require
  static content, a clean documentation parse, preserved documentation
  shape, protected code/table/math regions, idempotence, and clean Julia
  reparsing.

## Parser

## Formatter

## Semantic analysis

## Linter

### Rules

- [x] Detect dead assignments with control-flow-aware liveness analysis,
  separately from `unused-binding` and `loop-variable-shadow`. Report only
  when an assigned value cannot be read before it is overwritten or leaves
  scope, including when the next loop iteration rebinds it. Keep valid
  within-iteration normalization quiet, and handle closures and macros
  conservatively. Default warning with no autofix.

- [ ] Add an opt-in rule for functions that read known nonconstant, untyped
  globals (#109). Use the shared resolver to distinguish global bindings
  from locals and captured variables. Exempt constants, functions, types,
  and typed globals. Keep this separate from `undefined-name`: the name
  resolves, but passing its value as an argument would make the dependency
  explicit and avoid the performance cost of an untyped global.

## Language server

- [ ] `workspace/willCreateFiles` and `workspace/willDeleteFiles`, the siblings
  of the rename handlers. The `RenameMap` machinery in
  `src/lsp/rename_files.rs` is most of what a delete needs; the open
  question is what a delete *should* edit, since dropping the `include` call
  that names a deleted file is a destructive default and leaving it dangling
  is what the include-graph diagnostics already report. Create is close to a
  no-op. Design first.

### Performance

The 2026-12-02 `task bench-lsp` run opened five files from DataFrames.jl 1.8.2
on a Ryzen 9 7900. It compared Fatou 0.28.0 (`8d0ea7b`), LanguageServer.jl
6.0.1, and JETLS `40a5e9cb8` with Julia 1.13.0 for the two Julia servers.
These are medians across five completed sessions per server. For requests,
each session contributes its median latency.

  | Metric                                            | Fatou  | LanguageServer.jl | JETLS     |
  | ------------------------------------------------- | -----: | ----------------: | --------: |
  | Baseline RSS (MiB)                                |   54.9 |           1,290.6 |     777.8 |
  | Settled RSS (MiB)                                 |   62.2 |       Unavailable |   2,015.3 |
  | Peak RSS (MiB)                                    |  118.5 |           2,408.7 |   2,619.3 |
  | Document symbols (ms)                             |  0.929 |             6.002 |     1.576 |
  | Hover (ms)                                        |  0.136 |             0.144 |     0.610 |
  | Go to definition (ms)                             |  0.398 |             0.356 |     0.315 |
  | Find references (ms)                              |  0.777 |            72.189 |     0.608 |
  | Rename (ms)                                       |  5.199 |            72.866 |    20.522 |
  | Completion after edit (ms)                        |  8.240 |            24.349 |    28.402 |
  | Diagnostics after introducing a syntax error (ms) |  1.236 |            37.281 | 1,020.504 |
  | Diagnostics after repairing the error (ms)        | 60.337 |            17.623 | 1,066.542 |

LanguageServer.jl's open-file readiness check expired with a 90-second settle
timeout. JETLS segfaulted during type inference in round six, and a broken pipe
during harness cleanup prevented the aggregate JSON from being written. The
table uses the five completed rounds from the log. A separate recovery round
completed all timed requests for all three servers.

- [x] Reduce go-to-definition latency to 0.3 ms or less. In six paired
  DataFrames.jl sessions, the median fell from 0.321 ms to 0.173 ms after
  filtering occurrences before building locations. Both Fatou builds returned
  identical ranges. LanguageServer.jl reached the same five methods, and JETLS
  reached the two methods for `Index` and `SubIndex`.
- [x] Reduce the time to clear a repaired syntax error. Measure from
  `didChange` to the first diagnostic update for the repaired version that
  drops the syntax error. Check how much time elapses before parsing,
  linting, and publication.

## Project files (`Project.toml`/`Manifest.toml`)

- [ ] Completion of dependency names, the expensive one. On a default depot the
  registry is a `General.tar.gz`, so the full version needs gzip and tar to
  reach `Registry.toml`. Scope the first pass to packages already installed
  in the depot: no new dependency, no network. Note that *nothing*
  enumerates `<depot>/packages` today — it is only ever probed by exact slug
  — so even the cheap pass is new code.

- [x] Keep the workspace package and declared dependencies when the manifest
  fails to load. Report the manifest error in the editor and skip its pins.

- [ ] An *unused dependency* check (a `[deps]` entry never `using`'d anywhere in
  the package), the inverse of `unresolved-import`. A different cost class
  from everything above: it needs a whole-package union of free reads, which
  is a new cross-file query and the likeliest thing to punch through the
  range-free projection firewall in `src/project.rs`.

- [ ] Only `Project.toml` carries semantic findings. A manifest is checked for
  syntax alone, which is deliberate (nothing anchors inside one), but a
  `[[deps.X]]` entry naming a package absent from every dependency's `deps`
  list would be a real finding if the shape ever earns one.

- [ ] A code action that *adds* a missing dependency can only ever be a plain
  TOML text edit. Resolving a name to its UUID means reading the registry,
  and shelling out to `Pkg` is off the table: no Julia runtime, at any point
  in the pipeline.
