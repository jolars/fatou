# Agent Instructions

This file is the repository-wide contract for coding agents. Keep it terse and
operational; history belongs in tests, issues, or `git log`. `TODO.md` is the
live roadmap and priority source of truth. `CONTRIBUTING.md` is the
human-readable guide for new contributors.

## Project contract

Fatou is a Rust CLI for Julia with a lossless incremental parser, canonical
formatter, semantic linter, language server, and static package/environment
index. It is a Cargo workspace (edition 2024): the root `fatou` package plus
`crates/fatou-parser`, `crates/fatou-formatter`, and the unpublished
`crates/fatou-wasm` playground bridge. The root package is binary-only.
`crates/fatou-dev` is an unpublished library for root integration tests,
benchmarks, and examples, which import it as `fatou`.

The dependency direction is source text → parser/CST → typed AST → single-file
semantics → project projections and resolution → linter, index, CLI, and LSP
consumers. Fix defects at the layer that owns them: never compensate downstream
for a parser mistake, recreate shared resolution in a consumer, or move
filesystem/process concerns into a Wasm-clean engine.

### Invariants

1. Formatting is deterministic and canonical: semantically equivalent inputs
   format identically.
2. Incremental parsing is first-class.
3. Parsing belongs in the parser; never patch parser mistakes downstream.
4. The parser is lossless: `reconstruct(text) == text` byte-for-byte.

Global constraints:

- The formatter alone controls layout. `lint --fix` performs byte-range rewrites
  and never formats; the pipeline is fix, then format.
- Analysis, linting, indexing, and environment discovery never evaluate or
  invoke Julia.
- Parser, formatter, and browser bindings remain `wasm32-unknown-unknown`-clean:
  no filesystem, process, thread, or clock APIs.
- Treat exported parser and formatter APIs as semver-governed public interfaces;
  accompany intentional API changes with tests and documentation.
- Do not hand-edit generated files. Performance claims require measurements and
  benchmark artifacts.

## Working in the repository

### Environment

Development uses Nix/devenv. Julia packages are Pkg-managed through the root
`Project.toml` and `Manifest.toml`, with `JULIA_PROJECT=@.`. Julia is needed for
oracle/table generation, not normal Rust build and test flows. Remote session
bootstrap may continue when Julia cannot be provisioned.

The development parser oracle uses `scripts/julia-oracle.lock.json` instead: its
verified Julia binary and JuliaSyntax checkout share one pinned commit. Only the
weekly refresh or an explicit `--update` discovers a newer nightly. On Linux
x86-64, devenv's `julia` also follows that lock.

Noninteractive agent shells may not inherit the Fish/direnv hook. Verify that
the project environment is active before running repository tools; otherwise,
invoke them with `devenv shell -- <command>` instead of relying on a global
toolchain.

### Build and test workflow

```sh
cargo build --workspace
cargo test --workspace
cargo test --workspace <substring>
cargo test -p fatou-parser --test parser_snapshots
cargo test --test linter_rules
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo fmt --all -- --check
```

Useful flows:

```sh
cat file.jl | cargo run -- parse --verify --quiet
cargo run -- parse --to sexpr <file.jl>
cargo run -- format --check <path>
cargo run -- lint --fix <path>
cargo run -- debug format <path>
```

`task <name>` wraps common flows; see `task --list`. Use TDD: first add a
failing test or fixture, implement the change, run focused tests, then
`cargo test --workspace`. Parser fixtures live under
`crates/fatou-parser/tests/`, formatter fixtures under
`crates/fatou-formatter/tests/`, and root integration suites in `tests/*.rs`.
Review snapshot changes with `cargo insta review`; never accept an unread
snapshot. Tests asserting absolute paths or `file:` URIs must use native Windows
paths rather than Unix-style `/work` paths.

Use the smallest focused gate before the workspace suite:

  | Change             | Focused gate                                                                   |
  | ------------------ | ------------------------------------------------------------------------------ |
  | Parser shape       | `cargo test -p fatou-parser --test parser_snapshots --test juliasyntax_oracle` |
  | Formatter          | `cargo test -p fatou-formatter --test formatter`                               |
  | Semantics or salsa | `cargo test --test salsa_incremental`                                          |
  | Linter             | `cargo test --test linter_rules`, plus `cargo test --test autofix` for fixes   |
  | Configuration      | `cargo test --test config_discovery`                                           |
  | Language server    | `cargo test --test lsp`                                                        |

When a change can affect the Wasm boundary, run:

```sh
cargo build -p fatou-parser --release --target wasm32-unknown-unknown
cargo build -p fatou-formatter --release \
  --target wasm32-unknown-unknown --features schema
```

CI workflows are authoritative. Use Conventional Commits and semver; keep
subjects concise and commits atomic by release area (root, each member crate,
and `editors/`).

### Generated and pinned files

Never hand-edit:

- `CHANGELOG.md` and all package version fields (managed by `versionary`)
- `fatou.schema.json` (generated by
  `UPDATE_EXPECTED=1 cargo test config_schema`)
- `docs/src/reference/cli.md` (generated by `build.rs`)
- `docs/src/reference/rules.md` (generated by `cargo run --example docgen`)
- `crates/fatou-parser/src/parser/unicode_ident.rs` (generated by
  `scripts/generate-unicode-ident.jl`)
- `crates/fatou-parser/src/parser/unicode_ops.rs` (regenerated from JuliaSyntax
  through the `parser-parity` workflow)
- documentation oracle `expected.sexpr` projections and `.markdown-source`
  metadata under `crates/fatou-parser/tests/fixtures/documentation/oracle/`
  (generated by `scripts/update-markdown-corpus.sh`)
- `src/lsp/latex_symbols.rs` (generated by `scripts/generate-latex-symbols.jl`)
- `src/index/fallback/{base,core}_exports.txt`
- pinned JuliaSyntax oracle corpus artifacts
- `scripts/julia-oracle.lock.json` (generated by
  `python3 scripts/julia-oracle.py update`)

## Components

### Parser and typed AST

Scope: `crates/fatou-parser/` and parser boundaries in `src/incremental.rs`. The
pipeline is lexer → Pratt/recursive-descent parser → events → rowan CST.

- Preserve every byte, including whitespace, comments, nested block comments,
  and line endings. Errors use a diagnostics side channel and never prevent a
  recoverable tree.
- Recognize lexical shape only; keep salsa above the parser crate.
- Grammar changes must survive reparse tiers. `PrevParse` and staged `Edit`s are
  hints only: `parsed_document` must equal a fresh `parse(text)` result.
- Store green nodes in salsa, never red `SyntaxNode`s (`SyntaxNode` is not
  `Send`/`Eq`).
- Add fixed ASCII operators as longest-first `OPS` table rows, tokens as
  `tokens.rs` `token_table!` rows, and keywords as `keywords.rs`
  `keyword_table!` rows; do not add parallel match arms.
- Regenerate `unicode_ident.rs` and `unicode_ops.rs` from Julia on a Julia bump.

The typed AST is a zero-cost, read-only navigation view, not another model. Grow
it with the relevant `ast_node!`/`ast_token!` entry, typed accessors, `Has*`
traits, exports, and accessor tests. Keep `Expr::Other` total over unwrapped
expression kinds. Linter, semantics, project code, code actions, and ordinary
LSP handlers use typed AST wrappers. The formatter intentionally uses raw CST;
polymorphic LSP kind-classification walkers may also do so.

Parser snapshots assert CST shape, diagnostics, and losslessness. JuliaSyntax is
the differential oracle: its projector exposes parser differences and must never
conceal them. Use the `parser-parity` skill for grammar changes, corpus
regeneration, allowlist maintenance, and oracle version bumps.

The `documentation` module separately parses decoded Julia Markdown into a
lossless CST with typed navigation. It remains Wasm-clean, classifies Documenter
syntax without resolving it, and never invokes Julia at runtime. Julia's
Markdown stdlib is only a test-time differential oracle; regenerate its pinned
projections with `scripts/update-markdown-corpus.sh`.

### Formatter

Scope: `crates/fatou-formatter/`, `src/formatter*`, and `src/debug.rs`. Use the
`formatter` skill when growing formatting behavior and `smoke-test-triage` for
`debug format` regressions.

- Fully reflow every handled construct from syntax and `FormatStyle`; source
  line breaks, whitespace, operator spelling, and literal spelling do not
  influence output. Reject construct-specific preservation hacks unless they are
  an explicit recorded policy.
- Require idempotence, clean reparsing, and byte-identical output from
  behavior-preserving refactors. Never compensate for a parser bug here.
- `rules::lower` lowers CST to document IR; `printer.rs` is the single best-fit
  layout engine and owns all line-break choices.
- Unhandled syntax lowers transparently by preserving tokens and recursively
  lowering children. Do not replace this load-bearing fallback with
  whole-construct verbatim output.
- Filesystem walking and rayon stay in the root bridge, outside the Wasm-clean
  engine crate. Config callers pass a fully resolved `FormatStyle`.

Fatou has no external reference formatter. Expected output is hand-authored; use
the `formatter` skill to add or change gated behavior. Every fixture remains
subject to idempotence and clean-reparse checks. The `fatou debug format` output
is a CI contract with `smoke-test.yml`; change its failure labels, approximate
diff-line syntax, and sanitized dump filenames together.

### Semantic analysis and project model

Keep four layers separate: `src/semantic/` is strictly single-file;
`src/project.rs` holds range-free cross-file projections; `src/resolve.rs` owns
the one resolution order; `src/incremental.rs` wires them through salsa.

- Build scopes, bindings, free reads, imports, signatures, and CFG in one CST
  walk, using structurally equal arena models so salsa can backdate unchanged
  results. Keep cross-file logic out of `semantic/`.
- Model noninteractive Julia file scoping: module/file globals; function-like,
  `let`, comprehension, and struct hard scopes; `for`/`while`/`try` soft scopes;
  locals hoisted across their entire scope. Do not emulate REPL soft scope.
- Share `collect_import_clauses` with the index harvester.
- All consumers use the same masking order: local/file bindings and explicit
  imports, whole-module `using` exports in source order, then implicit
  Base/Core. Add consumers to `Resolver`, not beside it. Macros use the parallel
  macro namespace.
- Per-file project projections remain range-free and order-independent so body
  edits do not invalidate the graph. Name sets derive from semantics;
  `include_edges` reads CST because `include` is an ordinary call.
- Only the `ProjectFiles` name-to-input mapping has HIGH durability; never put
  text there. `Project.toml` remains a normal `SourceFile` so unsaved `[deps]`
  edits work without reparsing Julia.
- Keep whole-value salsa leaves model-free and values `Arc`-wrapped. Salsa is
  single-writer; all writes obey the LSP analysis-thread ownership.

`tests/salsa_incremental.rs` guards these invalidation boundaries.

### Linter

Scope: `src/linter/` and lint integration tests. Use `add-lint-rule` for new
rules and `linter-investigation` for corpus triage.

- Rules are semantic, never formatting checks. Parse diagnostics block linting.
- Rules join the driver's one CST walk through `Rule::interests` and
  `Rule::check`; whole-file rules use `check_file`. No rule runs a private tree
  walk. `rules.rs::all_rules` is the sole rule registry.
- `ResolvedRules::run` alone applies suppression directives and their post-pass.
  The engine stamps severity and path; rules only override default severity.
- Use shared machinery: `rules/matchers.rs` for calls, `RuleContext` for
  resolution/scans/CFG, `rules/rewrite.rs` for safe text reuse, `rules/regex.rs`
  for regex literals, and `include_graph.rs` for includes. `RESOLUTION_RULES` is
  the sole list controlling project-resolution needs.
- Rule IDs are stable public kebab-case identifiers. Categories are internal and
  may change without changing IDs. Every rule supplies a description and
  executable `examples()`.

Fixes are byte-range replacements, not mini-formatters. They preserve syntax,
losslessness, comments, and local legibility but do not owe line width. When
correctness cannot be guaranteed for a shape, diagnose it but withhold the fix.
Only `Safe` fixes run under ordinary `lint --fix`; other fixes require
`--unsafe-fixes`.

### Package index and Julia environments

Scope: `src/index/`, `src/environment.rs`, and their root tests.

- Harvest package APIs with Fatou's parser and mirror Julia environment loading
  statically. Never invoke Julia. Malformed, truncated, or missing installed
  files degrade to fewer symbols rather than panicking.
- The index is a cache: stale or missing entries may reduce precision but never
  alter formatting or make a lint incorrect. `PackageIndex` stays serializable
  and depot-independent; source roots live in `HarvestedLibrary`.
- Discovery precedence is `JULIA_PROJECT`, walk up from the workspace, then the
  newest default environment. Compute package slugs from UUID and
  `git-tree-sha1`; do not select an arbitrary installed version by scanning.
- Harvest Base, Core, and stdlibs from both supported installation layouts.
  Without Julia, synthesize minimal Base/Core indexes from generated fallback
  exports; never edit those snapshots manually.
- `ProjectFile::declared_dep_names` is the sole definition of declared deps and
  is independent of harvest success and UUID parsing. CLI disk state and LSP
  live-buffer state use their respective routes without drifting.
- Never overwrite an open unsaved project buffer during re-resolution. Watched
  file changes restore closed environment files from disk. Project files not
  belonging to a workspace package are tracked as buffers but expose no declared
  dependencies.

Use fixtures for new on-disk layouts; tests must not depend on a locally
installed Julia depot.

### CLI

Scope: `src/main.rs`, `src/cli.rs`, and command bridges in the root crate.

- Keep argument parsing and filesystem/process orchestration in the root crate;
  parser and formatter crates accept in-memory inputs and resolved options.
- Route configuration through `src/config.rs` and file traversal through shared
  discovery code so commands do not develop separate precedence rules.
- Test user-visible command behavior in root integration tests. Regenerate,
  never edit, `docs/src/reference/cli.md` when the CLI surface changes.
- Preserve exit-code and stdout/stderr contracts; machine-readable output must
  not acquire human-oriented noise.

### Language server

Scope: `src/lsp/`, `src/text/`, and `tests/lsp.rs`. Read the module
documentation in `src/lsp.rs` before changing the main loop.

- Keep the synchronous `lsp-server` architecture. Capabilities, including
  position encoding, are negotiated with the client.
- The main loop owns no salsa database. The dedicated analysis thread owns the
  persistent database and is the sole writer. Each operation has a cheap mutable
  write phase followed by an expensive immutable read phase on the read pool.
- Background indexing has its own single-thread pool. Never put unbounded work
  on the read pool.
- Preserve same-URI latest-version coalescing and cancellation without
  cross-canceling work for another URI. Drop results for closed or superseded
  documents. A canceled/cache-miss read falls back to a correct fresh parse.
- Keep analysis jobs, read jobs, and request handlers inside panic guards.

URI conversion goes only through `lsp/uri.rs`; offset conversion through
`text/line_index.rs`; change conversion through `text/edit.rs`. A live document
is `Arc<TextBuffer>`, not `String`: reuse its maintained line index and shared
`Arc<str>`. Do not rescan with `LineIndex::new`, clone via `to_string`, or lose
the `Arc::ptr_eq`-before-content-compare fast path on live dispatch. Pointer
equality is only a fast path; the content comparison prevents no-op salsa
invalidations. Disk reverts need no pointer fast path.

- Navigate ordinary features through typed AST. Raw CST is reserved for the
  polymorphic symbol/folding/semantic-token classifiers.
- Access documents through `julia_text`, `project_text`, or `manifest_text`,
  never the document map directly. Julia features return null for TOML. Project
  features use the project route; manifests only answer their supported path
  document links. Buffer diagnostics supersede, rather than join, harvested
  diagnostics in `publish_merged`.
- Features depending on a completed harvest send the corresponding
  capability-guarded workspace refresh where the protocol provides one.
- Formatting returns line-diff edits and falls back to one replacement only for
  a diff covering more than half the span. Returned edits reproduce formatter
  output byte-for-byte.
- Machine facts belong in editor settings; project facts in `fatou.toml`. Rename
  covers symbols, files, and folders.
- `latex_symbols.rs` is generated and sorted for binary search; regenerate it on
  a Julia bump.

### Configuration and file discovery

`src/config.rs` owns the `fatou.toml` schema, defaults, and config discovery;
`src/file_discovery.rs` owns Julia source discovery. Every CLI surface and the
LSP resolves configuration consistently.

- Config structs use `deny_unknown_fields` and kebab-case keys. Unknown IDs in
  `select`, `ignore`, and severity maps are user data reported at lint time;
  unknown `[lint.rules.<id>]` tables or keys are schema parse errors.
- Pair replacement and extension options (`exclude`/`extend-exclude`, etc.). A
  non-empty built-in default requires a manual `Default` implementation.
- Treat explicit files, directories, and globs as distinct inputs. Directory and
  glob walks honor `.gitignore`; excludes are rooted at the config directory and
  affect explicit files only under `--force-exclude`. Keep results sorted and
  deduplicated.
- Put shared project facts at the appropriate project level; machine facts go in
  editor settings. The formatter library accepts resolved `FormatStyle` and
  never reads config itself.
- Julia compatibility uses Pkg grammar, not Cargo semver: bare `1.6` is caret,
  hyphen is an inclusive range, and commas form unions. `parse_compat` needs
  only the union's outer floor and ceiling.

Schema changes require config discovery tests and updates to both
`docs/src/guide/configuration.md` and `docs/src/reference/configuration.md`.
Regenerate `fatou.schema.json` with
`UPDATE_EXPECTED=1 cargo test config_schema`, review the diff, and run
`cargo test config_schema`; the schema gate is generated from the actual raw
configuration types and validates representative accepted and rejected input.

## Project maintenance

### Documentation and assets

Use sentence case for documentation titles, headings, and navigation labels.
Preserve proper names, acronyms, and code identifiers.

The VitePress source lives under `docs/src/`; `docs/.vitepress/dist/` is ignored
output. Add hand-written pages to `docs/.vitepress/config.mjs` navigation. That
configuration owns canonical metadata; `docs/scripts/publish-content.mjs` owns
Markdown exports and the sitemap. Benchmark rendering stays in `docs/doc-utils/`
and reads only committed artifacts. Cloudflare Workers serves the entire site
through `docs/wrangler.toml`. Asset generation is manual through `task icons`
and `task logo` and requires Julia.

### Performance work

Benchmarks are opt-in local measurements, never test/CI gates. Tracked JSON
artifacts alone feed published performance pages; site builds never remeasure.
Compare published formatter performance using ratios. When refreshing the
published comparison is in scope, use `task bench` to update
`bench/results.json`. See [performance measurements](bench/PERFORMANCE.md) for
corpus and harness choices. Keep `bench/profile.sh` as the authority for
profiling flags. Keep rowan's `NodeCache` scoped to a parse so green nodes
cannot accumulate across language-server requests.

### Distribution and releases

Releases derive from Conventional Commits. `versionary` owns changelogs and
version fields; pre-1.0 breaking changes produce minor bumps. Root, parser, and
formatter tags are respectively `v*`, `fatou-parser-v*`, and
`fatou-formatter-v*`; only root releases carry GitHub assets. The Zed extension
adds `fatou-zed-v*`. Only the root stream may ever carry assets: the Zed
extension resolves its download with
`latest_github_release(require_assets: true)`, which cannot filter by tag
prefix, so an asset on any sibling stream would shadow the CLI release.

- Paths under `crates/` and `editors/` are excluded from root version
  calculation, so never mix release areas in one commit.
- Dependency changes pass audit, deny, Wasm, and minimal-version CI. Declare
  honest lower bounds and raise a minimum in the same commit that starts using
  its newer API.
- `editors/code` is Biome-gated, and its bundled binary must not be
  load-bearing—PATH lookup remains necessary for NixOS. `editors/zed` obeys the
  same rule by resolving `PATH` before downloading. It is a language-server-only
  Zed extension, deliberately outside the root workspace (its own `[workspace]`,
  edition 2021, `wasm32-wasip2`), so the `zed` CI job is the only thing that
  compiles it; a version bump must also refresh its `Cargo.lock`. Its registry
  entry in `zed-industries/extensions` is submitted by hand, which is why it
  does not `follow` the CLI version. Distribution sources live under `npm/`,
  `packaging/aur`, `scripts/`, and `pyproject.toml`; `publish-crates.yml`
  publishes workspace crates in dependency order.
