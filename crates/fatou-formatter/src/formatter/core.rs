//! Formatter entry points.
//!
//! Walking-skeleton stage: [`format()`] parses to the lossless CST, lowers it to
//! the layout IR via [`rules::lower`](crate::formatter::rules::lower), and prints
//! it. Constructs with a rule are reshaped to Fatou's deterministic style;
//! everything else is lowered transparently, so it stays byte-identical and the
//! whole pass remains idempotent while rules land incrementally.
//! [`print_document`] exercises the IR/printer foundation directly.

use std::ops::Range;

use rowan::{NodeOrToken, TextRange, TextSize};

use crate::formatter::ir::Ir;
use crate::formatter::printer::{print, print_at};
use crate::formatter::rules::{base_indent_level, lower, lower_body_range};
use crate::formatter::style::{FormatStyle, apply_line_ending};
#[cfg(test)]
use crate::parser::parse;
use crate::parser::{ParseOptions, parse_with_options};
use crate::syntax::{SyntaxKind, SyntaxNode};
use crate::verify::{VerificationError, verification_baseline, verify_against};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormatError {
    /// A construct the formatter cannot yet lay out. Unused while `format` is a
    /// lossless passthrough; reserved for when rules can reject input.
    Unsupported(String),
    /// A range formatting selection with invalid byte offsets.
    InvalidRange { range: Range<usize> },
}

impl std::fmt::Display for FormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FormatError::Unsupported(what) => write!(f, "unsupported construct: {what}"),
            FormatError::InvalidRange { range } => write!(
                f,
                "formatting selection {}..{} must use ordered UTF-8 byte boundaries within the source",
                range.start, range.end
            ),
        }
    }
}

impl std::error::Error for FormatError {}

/// An error from an explicitly verified formatting operation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VerifiedFormatError {
    Formatting(FormatError),
    Verification(VerificationError),
}

impl std::fmt::Display for VerifiedFormatError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Formatting(error) => error.fmt(f),
            Self::Verification(error) => write!(f, "safe formatting verification failed: {error}"),
        }
    }
}

impl std::error::Error for VerifiedFormatError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Formatting(error) => Some(error),
            Self::Verification(error) => Some(error),
        }
    }
}

impl From<FormatError> for VerifiedFormatError {
    fn from(error: FormatError) -> Self {
        Self::Formatting(error)
    }
}

impl From<VerificationError> for VerifiedFormatError {
    fn from(error: VerificationError) -> Self {
        Self::Verification(error)
    }
}

/// Fully resolved formatting and parsing options. Edition selection belongs to
/// the host; the formatter never reads project files.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FormatOptions {
    pub style: FormatStyle,
    pub parse_options: ParseOptions,
}

impl FormatOptions {
    /// Set the formatting style.
    pub const fn with_style(mut self, style: FormatStyle) -> Self {
        self.style = style;
        self
    }

    /// Set the parsing options, including the syntax edition.
    pub const fn with_parse_options(mut self, parse_options: ParseOptions) -> Self {
        self.parse_options = parse_options;
        self
    }
}

/// Format `input` with the default style.
pub fn format(input: &str) -> Result<String, FormatError> {
    format_with_style(input, FormatStyle::default())
}

/// Format `input` with the default style, refusing a result that cannot be
/// proved to preserve the parsed program and its comments.
pub fn format_verified(input: &str) -> Result<String, VerifiedFormatError> {
    format_verified_with_style(input, FormatStyle::default())
}

/// Format `input` with the given style: parse to the lossless CST, lower it to
/// the layout IR, and print (see the module docs).
pub fn format_with_style(input: &str, style: FormatStyle) -> Result<String, FormatError> {
    format_with_options(
        input,
        FormatOptions {
            style,
            ..FormatOptions::default()
        },
    )
}

/// Format `input` with `style`, then verify the result against the already
/// parsed input before returning it.
pub fn format_verified_with_style(
    input: &str,
    style: FormatStyle,
) -> Result<String, VerifiedFormatError> {
    format_verified_with_options(
        input,
        FormatOptions {
            style,
            ..FormatOptions::default()
        },
    )
}

/// Format an already-parsed CST `root` with the given style. The language
/// server's warm path: it reuses the salsa-cached parse instead of re-parsing
/// the buffer (see `lsp::format::format_edits_via_db`).
pub fn format_node(
    root: &crate::syntax::SyntaxNode,
    style: FormatStyle,
) -> Result<String, FormatError> {
    let doc = lower(root);
    let eol = style
        .line_ending
        .resolve_detected(node_source_is_crlf(root));
    Ok(apply_line_ending(&print(&doc, style), eol))
}

/// Whether `root`'s source begins with a CRLF line ending. The CST-side twin of
/// [`source_is_crlf`](crate::formatter::style), for the callers that hold the
/// source as a tree ([`format_node`], [`format_range`]) rather than a `&str`.
/// Only [`LineEnding::Auto`](crate::formatter::LineEnding) consults it.
fn node_source_is_crlf(root: &SyntaxNode) -> bool {
    // Find the char immediately preceding the first `\n` and report whether it
    // is `\r`. We scan chunks rather than indexing by byte offset: the byte
    // before a `\n` can land inside a multibyte char (e.g. a box-drawing `─`),
    // and rowan's `char_at`/`slice` panic on a non-char-boundary offset.
    let mut prev: Option<char> = None;
    let mut is_crlf = false;
    let _ = root.text().try_for_each_chunk(|chunk: &str| {
        if let Some(idx) = chunk.find('\n') {
            let before = chunk[..idx].chars().next_back().or(prev);
            is_crlf = before == Some('\r');
            return Err(());
        }
        if let Some(last) = chunk.chars().next_back() {
            prev = Some(last);
        }
        Ok::<(), ()>(())
    });
    is_crlf
}

/// Render an arbitrary IR document. Exposed so the (forthcoming) per-construct
/// rules can be unit tested directly against the layout engine.
pub fn print_document(doc: &Ir, style: FormatStyle) -> String {
    print(doc, style)
}

/// The result of [`format_range`]: replace `range` of the source with `text`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RangeFormatted {
    /// The half-open UTF-8 byte range to replace in the original source. It
    /// spans whole statements and may include adjacent lines to align trailing
    /// comments. It starts after the first line's leading whitespace.
    pub range: Range<usize>,
    /// The formatted replacement, without a trailing newline.
    pub text: String,
}

/// Format the statements of `root` that overlap `range`. The selection uses
/// half-open UTF-8 byte offsets in the original source. An empty selection
/// acts as a cursor and may select a statement at its edge.
///
/// Apply the returned [`RangeFormatted::range`], which may extend beyond the
/// selection. `Ok(None)` indicates a valid selection the formatter skips, such
/// as a cursor on a blank line. The returned replacement may match the source.
///
/// # Errors
///
/// Returns [`FormatError::InvalidRange`] if the selection is reversed, extends
/// outside `root`, or has an endpoint inside a UTF-8 code point.
pub fn format_range(
    root: &crate::syntax::SyntaxNode,
    range: Range<usize>,
    style: FormatStyle,
) -> Result<Option<RangeFormatted>, FormatError> {
    let bounds = root.text_range();
    if range.start > range.end
        || range.start < usize::from(bounds.start())
        || range.end > usize::from(bounds.end())
    {
        return Err(FormatError::InvalidRange { range });
    }
    let start = TextSize::new(range.start as u32);
    let end = TextSize::new(range.end as u32);
    let is_char_boundary = |offset| match root.covering_element(TextRange::empty(offset)) {
        NodeOrToken::Token(token) => token
            .text()
            .is_char_boundary(usize::from(offset - token.text_range().start())),
        NodeOrToken::Node(_) => true, // Between tokens or in an empty tree.
    };
    if !is_char_boundary(start) || !is_char_boundary(end) {
        return Err(FormatError::InvalidRange { range });
    }

    let selection = TextRange::new(start, end);
    let container = statement_container(root, selection);
    let Some((ir, span)) = lower_body_range(&container, selection) else {
        return Ok(None);
    };
    let indent = base_indent_level(&container) * style.indent_width as usize;
    let mut text = print_at(&ir, style, indent);
    while text.ends_with('\n') {
        text.pop();
    }
    // The printer emits `\n`-only breaks; convert them to the source's ending so
    // a range edit never splices LF into a CRLF buffer.
    let eol = style
        .line_ending
        .resolve_detected(node_source_is_crlf(root));
    let text = apply_line_ending(&text, eol);
    Ok(Some(RangeFormatted {
        range: usize::from(span.start())..usize::from(span.end()),
        text,
    }))
}

/// The deepest statement container — a `ROOT` or `BLOCK` — covering `range`,
/// falling back to `root` (which need not be a `ROOT` in tests).
fn statement_container(root: &SyntaxNode, range: TextRange) -> SyntaxNode {
    let is_container = |kind: SyntaxKind| matches!(kind, SyntaxKind::ROOT | SyntaxKind::BLOCK);
    let found = match root.covering_element(range) {
        NodeOrToken::Node(node) => node.ancestors().find(|n| is_container(n.kind())),
        NodeOrToken::Token(token) => token.parent_ancestors().find(|n| is_container(n.kind())),
    };
    found.unwrap_or_else(|| root.clone())
}

/// Format using an explicitly selected syntax edition.
pub fn format_with_options(input: &str, options: FormatOptions) -> Result<String, FormatError> {
    format_node_with_options(
        &parse_with_options(input, options.parse_options).cst,
        options,
    )
}

/// Format and verify using the same syntax edition for input and output.
pub fn format_verified_with_options(
    input: &str,
    options: FormatOptions,
) -> Result<String, VerifiedFormatError> {
    let parsed = parse_with_options(input, options.parse_options);
    let baseline = verification_baseline(&parsed, options.parse_options)?;
    let formatted = format_node_with_options(&parsed.cst, options)?;
    verify_against(&baseline, &formatted)?;
    Ok(formatted)
}

/// Format a tree parsed with `options.parse_options`. Existing layout rules
/// operate on that edition's CST; space-form macro arguments stay together.
pub fn format_node_with_options(
    root: &crate::syntax::SyntaxNode,
    options: FormatOptions,
) -> Result<String, FormatError> {
    format_node(root, options.style)
}

/// Range-format a tree parsed with `options.parse_options`.
/// See [`format_range`] for selection and replacement semantics.
pub fn format_range_with_options(
    root: &crate::syntax::SyntaxNode,
    range: Range<usize>,
    options: FormatOptions,
) -> Result<Option<RangeFormatted>, FormatError> {
    format_range(root, range, options.style)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_operator_spacing() {
        // Spaced operators get exactly one space on each side; the tight `^`
        // keeps its operands packed. The `function` body reflows to the canonical
        // body indent (4 spaces) regardless of the source's indentation.
        for (input, expected) in [
            ("x=1\n", "x = 1\n"),
            ("y= a+b\n", "y = a + b\n"),
            (
                "function g(x)\n    x ^ 2\nend\n",
                "function g(x)\n    x^2\nend\n",
            ),
            ("# comment\ny = a + b\n", "# comment\ny = a + b\n"),
        ] {
            assert_eq!(format(input).unwrap(), expected);
        }
    }

    #[test]
    fn format_is_idempotent() {
        for input in ["x=1\n", "z = a*b + c\n", "if a\n    b\nelse\n    c\nend\n"] {
            let once = format(input).unwrap();
            assert_eq!(format(&once).unwrap(), once, "not idempotent for {input:?}");
        }
    }

    #[test]
    fn verified_format_uses_the_formatter_canonicalizations() {
        assert_eq!(format_verified("x=.5\n").unwrap(), "x = 0.5\n");
    }

    #[test]
    fn verified_format_fails_closed_before_formatting_invalid_input() {
        assert!(matches!(
            format_verified("function f("),
            Err(VerifiedFormatError::Verification(
                VerificationError::InputSyntax { .. }
            ))
        ));
    }

    #[test]
    fn verified_format_rejects_overflowing_decimal_literals() {
        assert!(matches!(
            format_verified("x=1e400\n"),
            Err(VerifiedFormatError::Verification(
                VerificationError::InputSyntax { .. }
            ))
        ));
    }

    #[test]
    fn line_ending_auto_mirrors_source() {
        use crate::formatter::LineEnding;
        let style = FormatStyle {
            line_ending: LineEnding::Auto,
            ..FormatStyle::default()
        };
        // A CRLF source keeps CRLF; an LF source keeps LF.
        assert_eq!(
            format_with_style("x=1\r\ny=2\r\n", style).unwrap(),
            "x = 1\r\ny = 2\r\n",
        );
        assert_eq!(
            format_with_style("x=1\ny=2\n", style).unwrap(),
            "x = 1\ny = 2\n",
        );
    }

    #[test]
    fn line_ending_explicit_overrides_source() {
        use crate::formatter::LineEnding;
        let to_crlf = FormatStyle {
            line_ending: LineEnding::Crlf,
            ..FormatStyle::default()
        };
        assert_eq!(
            format_with_style("x=1\ny=2\n", to_crlf).unwrap(),
            "x = 1\r\ny = 2\r\n",
        );
        let to_lf = FormatStyle {
            line_ending: LineEnding::Lf,
            ..FormatStyle::default()
        };
        assert_eq!(
            format_with_style("x=1\r\ny=2\r\n", to_lf).unwrap(),
            "x = 1\ny = 2\n",
        );
        assert_eq!(
            format_verified_with_style("#= first\nsecond =#\nx=.5\n", to_crlf).unwrap(),
            "#= first\r\nsecond =#\r\nx = 0.5\r\n",
        );
        assert_eq!(
            format_verified_with_style("#= first\r\nsecond =#\r\nx=.5\r\n", to_lf).unwrap(),
            "#= first\nsecond =#\nx = 0.5\n",
        );
    }

    #[test]
    fn range_formatting_widens_to_a_trailing_comment_run() {
        let source = "a=1 # first\nlong_name=2 # second\nz=3\n";
        let parsed = parse(source);
        let cursor = source.find("long_name").unwrap();
        let formatted = format_range(&parsed.cst, cursor..cursor, FormatStyle::default())
            .unwrap()
            .expect("range should format");

        let second_newline = source
            .match_indices('\n')
            .nth(1)
            .map(|(offset, _)| offset)
            .unwrap();
        assert_eq!(formatted.range, 0..second_newline);
        assert_eq!(
            formatted.text,
            "a = 1         # first\nlong_name = 2 # second"
        );
    }
}
