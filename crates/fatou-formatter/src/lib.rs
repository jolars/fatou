//! Deterministic, rule-based formatter for the Julia language.
//!
//! This crate is the formatting engine of the [fatou](https://fatou.dev) CLI,
//! extracted so embedders (such as a dprint Wasm plugin) can use it without
//! the CLI's filesystem and process machinery. It formats a source string or
//! an already-parsed [`fatou_parser`] CST; batch file walking, caching, and
//! config discovery stay host-side.
//!
//! # Main entry points
//!
//! - [`format()`] / [`format_with_style`] — format a source string.
//! - [`format_verified()`] / [`format_verified_with_style`] — format and prove
//!   that the result preserves the parsed program and comments.
//! - [`format_node`] / [`format_range`] — format an already-parsed
//!   [`fatou_parser::syntax::SyntaxNode`], whole or a byte range of it.
//! - [`FormatStyle`] — the layout knobs, with [`Default`] matching the fatou
//!   CLI's defaults.
//! - [`verify::verify_format`] — verify two source strings directly.
//! - [`verify::ast_shape`] — the formatting-invariant shape of a source string,
//!   for checking that formatting preserved the program (`ast(x) == ast(format(x))`).
//!
//! The crate is `wasm32-unknown-unknown`-compatible: no filesystem, process,
//! thread, or clock use.
//!
//! # Features
//!
//! - `serde` — `Serialize`/`Deserialize` for [`FormatStyle`] and
//!   [`LineEnding`], spelled like their `fatou.toml` counterparts.
//! - `schema` — additionally derives `schemars::JsonSchema`, so an embedder
//!   (e.g. a dprint plugin) can generate a config schema.

pub mod formatter;

pub mod parser;
pub mod syntax;
pub mod verify;

/// The `rowan` version this crate's CST types are built on.
///
/// Use this re-export to name Rowan types when working directly with the CST.
pub use rowan;

pub use formatter::{
    FormatError, FormatOptions, FormatStyle, LineEnding, RangeFormatted, VerifiedFormatError,
    format, format_node, format_node_with_options, format_range, format_range_with_options,
    format_verified, format_verified_with_options, format_verified_with_style, format_with_options,
    format_with_style, print_document,
};
pub use verify::VerificationError;

/// Integration for Fatou's language server and browser bindings. These
/// functions may change without notice.
#[doc(hidden)]
pub mod internal {
    pub use crate::formatter::core::{format_node, format_range as format_node_range};
    pub use crate::verify::verify_format_from_parse;
}
