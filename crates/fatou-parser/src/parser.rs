//! The parse pipeline: `lex → parse_expr (Pratt) + structural (recursive
//! descent) → events → build_tree → rowan CST`.
//!
//! Losslessness is the core invariant: `reconstruct(text) == text` for all
//! inputs. Incremental reparse splicing lives in
//! [`reparse`] (a single edit) and [`reparse_edits`] (a chain of them); both
//! require the edits to produce the requested text exactly. When validation
//! fails or no strategy applies, they return `None` and callers can fall back
//! to a full parse.

mod context;
mod core;
mod cursor;
mod diagnostics;
mod edit;
mod events;
mod expr;
mod lexer;
mod options;
mod recovery;
mod reparse;
mod sexpr;
mod structural;
mod tree_builder;
mod unescape;
mod unicode_ident;
mod unicode_ops;

pub use core::{ParseDiagnostic, ParseOutput, parse, parse_with_options, reconstruct};
pub use options::{InvalidSyntaxEdition, ParseOptions, SyntaxEdition};
// Semver-loose: exposed for the fatou CLI's completion and semantic layers,
// not a stable part of this crate's API.
pub use lexer::{KEYWORDS, is_ident_continue, is_ident_start};
pub use reparse::{
    Edit, ReparseBase, ReparseTier, Reparsed, apply_edits, diff_edit, reparse, reparse_edits,
    reparse_edits_with_options, reparse_with_options, try_apply_edits,
};
// Test support, not API: the in-crate Tenet-4 assert and the
// `tests/incremental_reparse.rs` oracle harness share this one definition so
// they can never diverge, which is the only reason it is `pub` at all.
#[doc(hidden)]
pub use reparse::fingerprint;
pub use sexpr::{
    normalize_sexpr, sexpr_tokens, to_juliasyntax_sexpr, to_juliasyntax_sexpr_with_options,
};
// The `lex` bench's entry point. Gated on `bench` so tokenizing on its own —
// which no consumer has a reason to do — never becomes part of the API.
#[cfg(feature = "bench")]
pub fn token_count(input: &str) -> usize {
    lexer::lex(input).len()
}
// A lossless CST hands out a literal's *source*; a consumer reading it as data
// (the `include` path resolver) needs the value it denotes.
pub use unescape::{StringDecodeError, string_value};

/// Whether `text` is exactly one symbolic operator token in Julia's comparison
/// precedence tier. Kept crate-private so typed AST wrappers can share the
/// parser's generated Unicode classification without exposing lexer internals.
pub(crate) fn is_comparison_operator_text(text: &str) -> bool {
    let tokens = lexer::lex(text);
    tokens.len() == 1 && expr::token_is_comparison_op(tokens[0].kind)
}
