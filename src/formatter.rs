//! CLI bridge over the [`fatou_formatter`] engine.
//!
//! The formatting engine lives in the `fatou-formatter` crate; this module
//! re-exports it and hosts the CLI-side batch check API ([`check`]), which
//! owns the file walking, parallelism, and diffing that do not belong in the
//! published engine.

pub mod check;

pub use fatou_formatter::{
    FormatError, FormatOptions, FormatStyle, LineEnding, VerifiedFormatError,
    format_verified_with_options, format_verified_with_style, format_with_options,
    format_with_style,
};

pub use check::{ChangedFile, CheckError, CheckResult, check_paths, check_paths_verified};
