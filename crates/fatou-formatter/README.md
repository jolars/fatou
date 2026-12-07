# fatou-formatter

A deterministic, rule-based formatter for the Julia language: a
Wadler/Prettier-style document IR printed by a single best-fit layout engine.

This is the formatting engine of [fatou](https://fatou.dev), extracted into its
own crate so embedders (such as a dprint Wasm plugin) can use it without the
CLI's filesystem and process machinery. The crate builds for
`wasm32-unknown-unknown`: it uses no filesystem, process, thread, or clock
facilities.

## Usage

```rust
use fatou_formatter::format;

let formatted = format("f( x )=x+1").unwrap();
assert_eq!(formatted, "f(x) = x + 1\n");
```

Use `format_verified` when formatting must fail closed unless Fatou can prove
that the parsed program and comment payloads are preserved:

```rust
use fatou_formatter::format_verified;

let formatted = format_verified("f( x )=x+1").unwrap();
assert_eq!(formatted, "f(x) = x + 1\n");
```

Verified formatting rejects malformed input and syntax outside the verifier's
projection rather than silently skipping the check.

Macro calls used as operator operands gain parentheses when needed to keep the
operator outside their argument list. For example, `(@m x\n - y)` formats to
`((@m x) - y)`.

`format_range` takes the source text and a half-open range of UTF-8 byte
offsets. Empty ranges represent cursor positions. Invalid offsets return
`FormatError::InvalidRange`, and `Ok(None)` means the formatter skipped a valid
selection. Apply the returned replacement span, which can extend to complete
statements and adjacent lines when aligning trailing comments.

## Status

This crate's API is still early and may change between releases; it is versioned
independently of the `fatou` CLI.

## Documentation

- [API documentation](https://docs.rs/fatou-formatter)
- [fatou](https://fatou.dev), the project this crate is extracted from

### Syntax editions

Build options from `FormatOptions::default()` using `with_style` and
`with_parse_options`. Pass `ParseOptions::new(edition)` from `fatou-parser` to
select a Julia syntax edition for `format_with_options`,
`format_verified_with_options`, or `format_range_with_options`. The default
tracks the latest supported edition. `verify_format_with_options` compares both
texts under the same edition.
