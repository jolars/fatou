# fatou-parser

A lossless CST parser, typed AST wrappers, and incremental reparser for the
Julia language, built on [rowan](https://crates.io/crates/rowan).

This is the parsing engine of [fatou](https://fatou.dev), extracted into its own
crate so other tools can embed it. The tree preserves every byte of the input
(including whitespace and comments), parse errors are recoverable diagnostics
rather than failures, and edited buffers can be reparsed incrementally. The
crate builds for `wasm32-unknown-unknown`: it uses no filesystem, process,
thread, or clock facilities.

## Usage

```rust
use fatou_parser::parser::parse;

let output = parse("f(x) = x + 1\n");
assert!(output.diagnostics.is_empty());
assert_eq!(output.cst.text().to_string(), "f(x) = x + 1\n");
```

Wrapping arithmetic includes broadcast `.+%`, `.-%`, and `.*%`, along with their
`.+%=`, `.-%=`, and `.*%=` assignment forms. Each has a distinct `SyntaxKind`
token and follows its undotted counterpart's precedence.

Space-form macro arguments stop before operators on following lines, even inside
parentheses: `(@m x\n - y)` parses as `(@m x) - y`. The boundary holds across
comments and CRLF. The special two-argument `@doc` continuation retains its own
newline rule.

`break label, y` forms an enclosing tuple, while `break label x, y` gives the
labeled break a tuple value. `continue` accepts a label without a value.
Trailing junk recovers beside the keyword node and leaves later statements
available to parse. If that recovery reaches EOF, `parser::ParseDiagnostic`
reports `premature end of input` with a zero-width range at EOF.

`parser::reparse` and `parser::reparse_edits` reuse a previous parse. They
require valid UTF-8 byte ranges and verify that the edits produce the requested
text exactly. In a batch, each range refers to the text after the preceding
edits. A successful reparse gives the same tree and diagnostics as a fresh parse
with the same options. If either function returns `None`, parse the new text in
full. Use `ReparseTier` for logging and measurement. The strategy and whether an
edit can be reparsed incrementally may change between releases.

Typed AST navigation is available through `fatou_parser::ast`. Its
`DocAttachment` view recognizes Julia's ordinary docstrings and exact
two-argument `@doc` calls. Standard ordinary and `raw` string payloads can be
decoded without evaluating Julia, with byte ranges mapped in both directions
between the decoded value and source; interpolated and custom payloads remain
opaque.

The CST preserves every source byte as parser releases add kinds or change node
nesting. Raw Rowan kind numbers are specific to the `fatou-parser` version that
produced them.

`parser::to_juliasyntax_sexpr` follows the pinned JuliaSyntax 2 encoding at
syntax version 1.15. Explicit macro names use `macro_name` nodes, modules carry
`v"1.15.0"` metadata, and compound assignment values use `op=` or `.op=` heads.
This diagnostic output can change between `fatou-parser` releases, even when you
select an explicit Julia syntax edition.

Decoded documentation can be parsed as Julia Markdown without invoking Julia:

```rust
use fatou_parser::documentation::{parse, reconstruct};

let source = "# API\n\nSee [`f`](@ref Main.f).\n";
let output = parse(source);
assert!(output.diagnostics.is_empty());
assert_eq!(reconstruct(&output.cst), source);
```

`fatou_parser::documentation::ast` provides typed navigation for Julia Markdown
blocks and inline content. It also classifies core Documenter links, fences, and
`jldoctest` info strings locally while preserving unknown extension syntax.
Inline constructs span paragraph continuations, including those in lists and
admonitions. Wrapped labels expose `Inline::SoftBreak` tokens, while inline code
and link destinations join continuations with spaces. The CST retains the
original newlines and container prefixes. A wrapped payload can contain several
content tokens, each with an exact decoded-text range; a range covering the
whole construct also includes the intervening prefixes.

Fences below list items and inside admonitions retain container prefixes as
whitespace trivia. Their `CodeBlock::content()` joins the `CODE_CONTENT` tokens
without those prefixes, preserving code indentation; each token has an exact
decoded-text range. Admonitions accept four-space and tab prefixes, including
mixed prefixes within one body. `content_range()` covers the whole body,
including prefixes between tokens, so consumers that transform the code should
map individual tokens rather than add offsets to that range.

## Status

This crate's API is still early and may change between releases; it is versioned
independently of the `fatou` CLI.

## Documentation

- [API documentation](https://docs.rs/fatou-parser)
- [fatou](https://fatou.dev), the project this crate is extracted from

### Syntax editions

`parse` uses Fatou's latest supported Julia syntax edition (currently 1.15).
This default advances as Fatou adds editions. Embedders can list supported
editions with `SyntaxEdition::ALL` and select an explicit edition with
`parse_with_options` and `ParseOptions::new(syntax_edition)`. This selects grammar
independently of a package's supported Julia runtime range. The engine never
reads project files.

For incremental parsing, pass a `ReparseBase` carrying the previous options to
`reparse_with_options` or `reparse_edits_with_options`. A change of edition
returns `None` and requires a full parse. All fragment parses use the same
options. Use `to_juliasyntax_sexpr` to project the resulting CST and
diagnostics.
