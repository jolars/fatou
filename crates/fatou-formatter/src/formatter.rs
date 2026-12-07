//! The formatter: consumes the CST and produces formatted text via a
//! Wadler/Prettier-style document IR ([`ir`]) printed by a single best-fit
//! layout engine ([`printer`]) that makes all line-break decisions.
//!
//! The style is Fatou's own deterministic layout (Tenet 1: rule-based, no
//! persistent line breaks); there is no external reference formatter. The
//! per-construct [`rules`] lower the CST into IR; a transparent fallback keeps
//! unhandled constructs byte-identical while coverage grows (see `rules` and
//! `core`). Hand-authored fixtures (`tests/formatter.rs`) gate the output.

pub(crate) mod core;
mod ir;
mod printer;
pub(crate) mod rules;
mod style;

pub use core::{
    FormatError, FormatOptions, RangeFormatted, VerifiedFormatError, format, format_range,
    format_range_with_options, format_verified, format_verified_with_options,
    format_verified_with_style, format_with_options, format_with_style,
};
pub use style::{FormatStyle, LineEnding};
