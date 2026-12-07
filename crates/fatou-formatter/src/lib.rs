//! Deterministic, rule-based formatter for the Julia language.
//!
//! This crate is the formatting engine of the [fatou](https://fatou.dev) CLI,
//! extracted so embedders (such as a dprint Wasm plugin) can use it without
//! the CLI's filesystem and process machinery. It formats a source string or
//! a range within it. Batch file walking, caching, and config discovery stay
//! host-side.
//!
//! # Main entry points
//!
//! - [`format()`] / [`format_with_style`] — format a source string.
//! - [`format_verified()`] / [`format_verified_with_style`] — format and prove
//!   that the result preserves the parsed program and comments.
//! - [`format_range`] / [`format_range_with_options`] — format a selection
//!   given as a UTF-8 byte range in the source.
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

mod formatter;
mod verification;

use fatou_parser::{parser, syntax};

/// Check whether formatted source preserves the program and comments.
pub mod verify {
    pub use crate::verification::{
        VerificationError, ast_shape, ast_shape_with_options, verify_format,
        verify_format_with_options,
    };
}

pub use formatter::{
    FormatError, FormatOptions, FormatStyle, LineEnding, RangeFormatted, VerifiedFormatError,
    format, format_range, format_range_with_options, format_verified, format_verified_with_options,
    format_verified_with_style, format_with_options, format_with_style,
};
pub use verify::VerificationError;

/// Integration for Fatou's language server and browser bindings. These
/// functions may change without notice.
#[doc(hidden)]
pub mod internal {
    pub use crate::formatter::core::{format_node, format_node_range};
    pub use crate::verification::verify_format_from_parse;
}
