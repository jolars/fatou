//! A live text buffer that carries its own line-start table.
//!
//! The language server resolves LSP positions against a document many times per
//! keystroke: once to splice the `didChange` in, then once more in every read
//! handler that answers against the buffer. Scanning the text for its line
//! starts each of those times is linear in the *buffer*, not in the edit, and
//! on a large file that scan costs several times the incremental reparse it
//! precedes (`benches/line_index.rs`).
//!
//! [`TextBuffer`] is the fix: the table lives beside the text and is patched
//! across each edit, so a keystroke costs one memmove plus one add per line
//! after the edit site, and every reader shares the result.

use std::ops::{Deref, Range};
use std::sync::{Arc, OnceLock};

use super::line_index::{LineIndex, LineStarts};

/// Text plus the line-start table that indexes it, kept in step.
///
/// The text is an immutable `Arc<str>`, so handing it to the salsa layer or a
/// read job is a refcount bump, never a copy; an edit rebuilds the string once
/// and that rebuild is the one linear cost a keystroke pays for text.
///
/// Derefs to `str`, so anything that just wants the text — `parse`, the
/// formatter, the linter — takes it unchanged.
#[derive(Debug, Clone, Default, Eq)]
pub struct TextBuffer {
    text: Arc<str>,
    line_starts: OnceLock<Arc<LineStarts>>,
}

/// Two buffers are equal when their text is. Deriving this would also walk the
/// line tables, which the type's whole invariant says are a function of the
/// text — so that comparison could only ever agree, at a cost linear in the
/// number of lines. Shared allocations are equal without reading a byte: the
/// `ptr_eq` is written out because that is a property this design relies on,
/// not one to inherit from `Arc`'s own `PartialEq`, whose identical
/// short-circuit is an unspecified `std` optimization.
impl PartialEq for TextBuffer {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.text, &other.text) || self.text == other.text
    }
}

impl TextBuffer {
    /// Take ownership of `text`, scanning it once for its line starts.
    pub fn new(text: impl Into<Arc<str>>) -> Self {
        let text = text.into();
        let line_starts = OnceLock::from(Arc::new(LineStarts::new(&text)));
        Self { text, line_starts }
    }

    /// Track source text that may never need LSP positions.
    pub(crate) fn with_lazy_line_starts(text: Arc<str>) -> Self {
        Self {
            text,
            line_starts: OnceLock::new(),
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The text as a shared handle: an O(1) clone, for the salsa boundary and
    /// anything else that stores the document rather than borrowing it.
    pub fn text_arc(&self) -> Arc<str> {
        Arc::clone(&self.text)
    }

    pub(crate) fn shared_text(&self) -> &Arc<str> {
        &self.text
    }

    /// Reuse an editor's table when it opens text already tracked from disk.
    pub(crate) fn reuse_line_starts(&self, same_text: &Self) {
        debug_assert!(self == same_text);
        if self.line_starts.get().is_none()
            && let Some(starts) = same_text.line_starts.get()
        {
            let _ = self.line_starts.set(Arc::clone(starts));
        }
    }

    /// The maintained table, for a caller building its own [`LineIndex`].
    pub fn line_starts(&self) -> &LineStarts {
        self.line_starts
            .get_or_init(|| Arc::new(LineStarts::new(&self.text)))
    }

    /// An index over this buffer, reusing the maintained line table.
    pub fn line_index(&self) -> LineIndex<'_> {
        LineIndex::with_starts(&self.text, self.line_starts())
    }

    /// Replace the bytes in `range` with `insert`, patching the line table
    /// rather than rebuilding it. The immutable text is rebuilt around the
    /// splice — the deliberate linear pass per edit that buys the O(1) sharing
    /// everywhere else. It costs two copies of the buffer, not one, because
    /// `Arc<str>` cannot adopt the `String`'s allocation; halving that means
    /// storing `Arc<String>` and splicing through `Arc::make_mut`, which is
    /// only worth it if this row ever stops being dwarfed by the reparse
    /// (`benches/salsa_keystroke.rs`).
    ///
    /// Panics on a reversed range, one that is out of bounds, or one off a char
    /// boundary, as [`String::replace_range`] does.
    pub fn replace_range(&mut self, range: Range<usize>, insert: &str) {
        // Slice the removed region up front, which is what reproduces
        // `String::replace_range`'s panics *and* what keeps a bad range from
        // leaving a patched table over unpatched text. The length arithmetic
        // below cannot stand in for it: a reversed range has length zero, so
        // the splice would silently duplicate `end..start`, and an
        // out-of-bounds one underflows into a bogus capacity.
        let removed = self.text[range.clone()].len();
        self.line_starts();
        let starts = self.line_starts.get_mut().unwrap();
        Arc::make_mut(starts).patch(range.clone(), insert);
        let old = &self.text;
        let mut new = String::with_capacity(old.len() - removed + insert.len());
        new.push_str(&old[..range.start]);
        new.push_str(insert);
        new.push_str(&old[range.end..]);
        self.text = Arc::from(new);
        self.debug_assert_in_step();
    }

    /// Replace the whole buffer, rescanning. This is the `didChange`-without-a-
    /// range case and the `didOpen` case; there is no edit to patch with.
    ///
    /// A `String` caller pays a copy here that it did not when the buffer owned
    /// one, since `Arc<str>` cannot adopt a `String`'s allocation. Accepted:
    /// both callers already rescan the whole text on the same line, and neither
    /// is on the keystroke path.
    pub fn set_text(&mut self, text: impl Into<Arc<str>>) {
        self.text = text.into();
        self.line_starts = OnceLock::from(Arc::new(LineStarts::new(&self.text)));
    }

    pub fn into_string(self) -> String {
        self.text.to_string()
    }

    /// The invariant the type exists to uphold: the table is always exactly
    /// what a rescan would produce. Debug-only — it is linear in the buffer,
    /// which is the cost [`replace_range`](Self::replace_range) avoids.
    fn debug_assert_in_step(&self) {
        debug_assert!(
            *self.line_starts() == LineStarts::new(&self.text),
            "line table drifted from the buffer"
        );
    }
}

impl Deref for TextBuffer {
    type Target = str;

    fn deref(&self) -> &str {
        &self.text
    }
}

/// Compare against plain text, so the language server's "does the db's tracked
/// input still match the live buffer" check reads exactly as it did when a
/// document was a `String`. Only the text is compared: the table is a function
/// of it, and [`TextBuffer`] is the thing keeping that true.
impl PartialEq<str> for TextBuffer {
    fn eq(&self, other: &str) -> bool {
        &*self.text == other
    }
}

impl PartialEq<TextBuffer> for str {
    fn eq(&self, other: &TextBuffer) -> bool {
        self == &*other.text
    }
}

impl From<String> for TextBuffer {
    fn from(text: String) -> Self {
        Self::new(text)
    }
}

impl From<&str> for TextBuffer {
    fn from(text: &str) -> Self {
        Self::new(text)
    }
}

impl From<Arc<str>> for TextBuffer {
    fn from(text: Arc<str>) -> Self {
        Self::new(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_buffer_has_one_line() {
        let buffer = TextBuffer::default();
        assert_eq!(buffer.line_index().line_count(), 1);
        assert_eq!(&*buffer, "");
    }

    #[test]
    fn edits_keep_the_table_in_step() {
        let mut buffer = TextBuffer::from("ab\ncd\nef");
        buffer.replace_range(2..2, "\nxy");
        assert_eq!(&*buffer, "ab\nxy\ncd\nef");
        assert_eq!(buffer.line_starts(), &LineStarts::new(&buffer));
        // A deletion spanning the newlines it introduced.
        buffer.replace_range(2..9, "");
        assert_eq!(&*buffer, "abef");
        assert_eq!(buffer.line_starts(), &LineStarts::new(&buffer));
        assert_eq!(buffer.line_index().line_count(), 1);
    }

    #[test]
    fn set_text_rescans() {
        let mut buffer = TextBuffer::from("one line");
        buffer.set_text("two\nlines".to_string());
        assert_eq!(buffer.line_index().line_count(), 2);
        assert_eq!(buffer.line_starts(), &LineStarts::new(&buffer));
    }

    #[test]
    fn text_arc_shares_until_an_edit_and_then_snapshots() {
        let mut buffer = TextBuffer::from("ab\ncd");
        let before = buffer.text_arc();
        assert!(Arc::ptr_eq(&before, &buffer.text_arc()));
        assert!(Arc::ptr_eq(&before, &buffer.clone().text_arc()));

        buffer.replace_range(2..2, "\nxy");
        assert!(
            !Arc::ptr_eq(&before, &buffer.text_arc()),
            "an edit must not mutate a shared allocation"
        );
        assert_eq!(&*before, "ab\ncd");
        assert_eq!(buffer.text(), "ab\nxy\ncd");
    }

    /// A malformed range must panic where [`String::replace_range`] would.
    /// Rebuilding the text around the splice can no longer rely on the string
    /// machinery to reject one, and the arithmetic that replaced it accepts
    /// both of the shapes below: a reversed range measures zero and would
    /// duplicate the region it names, an out-of-bounds one underflows.
    #[test]
    #[should_panic(expected = "byte range starts at 4 but ends at 2")]
    #[expect(
        clippy::reversed_empty_ranges,
        reason = "the malformed range is the subject of the test"
    )]
    fn a_reversed_edit_range_panics() {
        TextBuffer::from("abcdefgh").replace_range(4..2, "Z");
    }

    #[test]
    #[should_panic(expected = "out of bounds")]
    fn an_out_of_bounds_edit_range_panics() {
        TextBuffer::from("abcdefgh").replace_range(0..99, "Z");
    }

    #[test]
    #[should_panic(expected = "not a char boundary")]
    fn an_edit_range_off_a_char_boundary_panics() {
        TextBuffer::from("\u{1F600}x").replace_range(1..2, "Z");
    }
}
