//! Recursive-descent parsing for Julia's `… end` block forms: `if/elseif/else`,
//! `function`, `begin`, `quote`, `while`, `for`, `let`, `try/catch/else/finally`,
//! `struct`/`mutable struct`, and `module`/`baremodule`. Each keyword opens a
//! node, parses its clauses/header and a statement block, and closes on `end`.
//!
//! The `do` block (`f(x) do y … end`) is the one form not opened by a leading
//! keyword: it is postfix on a call, so [`parse_do_block`] wraps an
//! already-parsed expression and is driven from the postfix chain in `expr`.
//!
//! Two more leading-keyword families live here even though they have no `end`:
//! the simple statement forms parsed by [`parse_keyword_stmt`] — control flow
//! (`return`/`break`/`continue`), declarations (`const`/`global`/`local`), and
//! module directives (`import`/`using`/`export`).

use crate::parser::context::ParserCtx;
use crate::parser::core::stmt_is_doc_string;
use crate::parser::diagnostics::{DiagnosticKind, ParseDiagnostic, push_diagnostic};
use crate::parser::events::{Event, ExprParse, finish, push_range};
use crate::parser::expr::{
    is_var_identifier_start, parse_block_stmt, parse_break_value, parse_expr, parse_for_specs,
    parse_kw_stmt_operand, parse_name_signature_expr, parse_paren, parse_prefix_interpolation,
    parse_quote_sym, parse_signature_expr, parse_type_spec_expr, push_var_macro_name,
};
use crate::parser::lexer::TokKind;
use crate::syntax::SyntaxKind;

/// Keywords that terminate a statement block.
const IF_TERMINATORS: &[TokKind] = &[TokKind::EndKw, TokKind::ElseifKw, TokKind::ElseKw];
const END_ONLY: &[TokKind] = &[TokKind::EndKw];
const TRY_TERMINATORS: &[TokKind] = &[
    TokKind::EndKw,
    TokKind::CatchKw,
    TokKind::ElseKw,
    TokKind::FinallyKw,
];

pub(crate) fn parse_if_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::IF_EXPR), Event::Tok(start)];

    let mut i = parse_condition(ctx, &mut events, start + 1, diagnostics);
    i = run_block(ctx, &mut events, i, IF_TERMINATORS, diagnostics);

    loop {
        match ctx.token(i).map(|t| t.kind) {
            Some(TokKind::ElseifKw) => {
                events.push(Event::Start(SyntaxKind::ELSEIF_CLAUSE));
                events.push(Event::Tok(i));
                let cond_end = parse_condition(ctx, &mut events, i + 1, diagnostics);
                i = run_block(ctx, &mut events, cond_end, IF_TERMINATORS, diagnostics);
                events.push(Event::Finish);
            }
            Some(TokKind::ElseKw) => {
                // `else if` on one line is a common mistake; JuliaSyntax recovers
                // it as an `elseif` clause (consuming both keywords) and splices a
                // zero-width `(error-t)` into the missing else position. A newline
                // between them (`else\nif`) keeps the genuine else-block-with-`if`.
                let after_else = ctx.skip_ws(i + 1);
                if ctx.token(after_else).map(|t| t.kind) == Some(TokKind::IfKw) {
                    let kw = &ctx.tokens()[start];
                    push_diagnostic(
                        diagnostics,
                        DiagnosticKind::ElseIf,
                        "`else if` should be `elseif`",
                        kw.start,
                        kw.end,
                    );
                    events.push(Event::Start(SyntaxKind::ELSEIF_CLAUSE));
                    events.push(Event::Tok(i));
                    push_range(&mut events, i + 1, after_else);
                    events.push(Event::Tok(after_else));
                    let cond_end = parse_condition(ctx, &mut events, after_else + 1, diagnostics);
                    i = run_block(ctx, &mut events, cond_end, IF_TERMINATORS, diagnostics);
                    events.push(Event::Finish);
                    continue;
                }
                events.push(Event::Start(SyntaxKind::ELSE_CLAUSE));
                events.push(Event::Tok(i));
                i = run_block(ctx, &mut events, i + 1, END_ONLY, diagnostics);
                events.push(Event::Finish);
                break;
            }
            _ => break,
        }
    }

    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

pub(crate) fn parse_function_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    parse_function_like(tokens, start, SyntaxKind::FUNCTION_DEF, diagnostics)
}

/// A `macro` definition: `macro name(args) body end`. Structurally identical to
/// a `function` definition (a call-shaped signature plus a body block), so it
/// shares [`parse_function_like`]; only the wrapper node kind differs.
pub(crate) fn parse_macro_def(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    parse_function_like(tokens, start, SyntaxKind::MACRO_DEF, diagnostics)
}

fn parse_function_like(
    tokens: &ParserCtx<'_>,
    start: usize,
    node_kind: SyntaxKind,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(node_kind), Event::Tok(start)];

    // Signature, e.g. `g(x)` (a call) or `g(x)::T`. A `::` return type stays a
    // bare annotation and a trailing `where` binds the whole signature (rather
    // than the return type), so parse it with `no_decl_where`. A newline between
    // the keyword and the signature is insignificant (`function\n f() end` ⇒
    // `(function (call f) (block))`), and so is a comment (`function # c\n f()
    // end`) — the signature is never empty, so nothing here can end it. Skip all
    // trivia.
    let sig_start = ctx.skip_trivia(start + 1);
    let mut i = if let Some(sig) = parse_signature_expr(
        tokens,
        sig_start,
        node_kind == SyntaxKind::FUNCTION_DEF,
        diagnostics,
    ) {
        push_range(&mut events, start + 1, sig.start);
        events.push(Event::Start(SyntaxKind::SIGNATURE));
        let mut sig_events = sig.events;
        // An anonymous `function (args) … end` signature is a tuple of arguments,
        // not a parenthesized value: Julia models `function (x) end` as
        // `(function (tuple-p x) …)`. A lone `(x)` parses as `PAREN_EXPR`
        // (multi-element / `;` forms already become `TUPLE_EXPR`); relabel it so
        // the single-arg case joins them — unless the parenthesized expression is
        // "eventually a call" (`function (x*y) end`, `function (f()::S) end`),
        // which names a method and keeps its parens stripped. Macros take a call
        // signature, so the shared path's macro form is left alone.
        if node_kind == SyntaxKind::FUNCTION_DEF {
            match sig_events.first() {
                Some(Event::Start(SyntaxKind::PAREN_EXPR))
                    if !signature_eventually_call(&sig_events, tokens) =>
                {
                    sig_events[0] = Event::Start(SyntaxKind::TUPLE_EXPR);
                }
                // A `;`-bearing signature (`function (x; y) end`) parses as a
                // `PAREN_BLOCK` in value position, but in a signature the parens
                // are a parameter list, not a block — relabel to the tuple it
                // already shares its `ARG`/`PARAMETERS` shape with.
                Some(Event::Start(SyntaxKind::PAREN_BLOCK)) => {
                    sig_events[0] = Event::Start(SyntaxKind::TUPLE_EXPR);
                }
                _ => {}
            }
        }
        events.extend(sig_events);
        events.push(Event::Finish);
        sig.end
    } else {
        start + 1
    };

    i = run_block(ctx, &mut events, i, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

pub(crate) fn parse_begin_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    parse_block_only(tokens, start, SyntaxKind::BEGIN_EXPR, diagnostics)
}

pub(crate) fn parse_quote_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    parse_block_only(tokens, start, SyntaxKind::QUOTE_EXPR, diagnostics)
}

/// `typegroup … end` — Julia 1.14's grouped (mutually recursive) type
/// definition. Its body is a plain docstring-aware statement block, like
/// `begin`/`quote`; the caller has already checked the contextual keyword (see
/// `opens_typegroup` in `expr.rs`).
pub(crate) fn parse_typegroup_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    if tokens.options.syntax_edition >= crate::parser::SyntaxEdition::Julia114 {
        return parse_block_only(tokens, start, SyntaxKind::TYPEGROUP_DEF, diagnostics);
    }
    let keyword = &tokens[start];
    push_diagnostic(
        diagnostics,
        DiagnosticKind::UnsupportedTypegroup,
        "`typegroup` blocks require Julia syntax edition 1.14",
        keyword.start,
        keyword.end,
    );
    let mut block = parse_block_only(tokens, start, SyntaxKind::TYPEGROUP_DEF, diagnostics)?;
    block.events.insert(0, Event::Start(SyntaxKind::ERROR));
    block.events.push(Event::Finish);
    Some(block)
}

/// A keyword form whose body is a bare statement block: `begin … end` and
/// `quote … end`. The keyword opens `node_kind`, a block runs to `end`.
fn parse_block_only(
    tokens: &ParserCtx<'_>,
    start: usize,
    node_kind: SyntaxKind,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(node_kind), Event::Tok(start)];

    let mut i = run_doc_block(ctx, &mut events, start + 1, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

pub(crate) fn parse_while_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::WHILE_EXPR), Event::Tok(start)];

    let mut i = parse_condition(ctx, &mut events, start + 1, diagnostics);
    i = run_block(ctx, &mut events, i, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

pub(crate) fn parse_for_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::FOR_EXPR), Event::Tok(start)];

    let mut i = parse_header(
        ctx,
        &mut events,
        start + 1,
        SyntaxKind::FOR_BINDING,
        true,
        diagnostics,
    );
    i = run_block(ctx, &mut events, i, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

pub(crate) fn parse_let_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::LET_EXPR), Event::Tok(start)];

    let mut i = parse_header(
        ctx,
        &mut events,
        start + 1,
        SyntaxKind::LET_BINDINGS,
        true,
        diagnostics,
    );
    i = run_block(ctx, &mut events, i, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

pub(crate) fn parse_try_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::TRY_EXPR), Event::Tok(start)];

    let mut i = run_block(ctx, &mut events, start + 1, TRY_TERMINATORS, diagnostics);

    // A `try` requires a `catch` or `finally`; with neither, JuliaSyntax splices
    // a truncation marker for the missing handler (`try x end` ⇒ `(try (block x)
    // (error-t))`). `else` does not satisfy the requirement.
    let mut saw_handler = false;
    let mut saw_catch = false;
    loop {
        match ctx.token(i).map(|t| t.kind) {
            Some(TokKind::CatchKw) => {
                saw_handler = true;
                saw_catch = true;
                events.push(Event::Start(SyntaxKind::CATCH_CLAUSE));
                events.push(Event::Tok(i));
                // Optional exception variable on the `catch` line (`catch e`).
                let var_start = ctx.skip_ws_and_block_comments(i + 1);
                push_range(&mut events, i + 1, var_start);
                let mut j = var_start;
                if !header_ends(ctx, var_start)
                    && let Some(var) = parse_expr(tokens, var_start, 0, diagnostics)
                {
                    events.extend(var.events);
                    j = var.end;
                }
                i = run_block(ctx, &mut events, j, TRY_TERMINATORS, diagnostics);
                events.push(Event::Finish);
            }
            Some(TokKind::ElseKw) => {
                events.push(Event::Start(SyntaxKind::ELSE_CLAUSE));
                events.push(Event::Tok(i));
                if saw_catch {
                    i = run_block(ctx, &mut events, i + 1, TRY_TERMINATORS, diagnostics);
                } else {
                    // `else` before any `catch` is invalid; JuliaSyntax wraps the
                    // else block in an `(error …)` node (`try x else y end` ⇒
                    // `(try (block x) (else (error (block y))) (error-t))`).
                    let kw = &ctx.tokens()[i];
                    push_diagnostic(
                        diagnostics,
                        DiagnosticKind::ElseWithoutCatch,
                        "`else` without `catch`",
                        kw.start,
                        kw.end,
                    );
                    events.push(Event::Start(SyntaxKind::ERROR));
                    i = run_block(ctx, &mut events, i + 1, TRY_TERMINATORS, diagnostics);
                    events.push(Event::Finish);
                }
                events.push(Event::Finish);
            }
            Some(TokKind::FinallyKw) => {
                saw_handler = true;
                events.push(Event::Start(SyntaxKind::FINALLY_CLAUSE));
                events.push(Event::Tok(i));
                i = run_block(ctx, &mut events, i + 1, TRY_TERMINATORS, diagnostics);
                events.push(Event::Finish);
                // Julia accepts `catch` after `finally` (either clause order);
                // any other clause keyword here is an error, so stop and let
                // `expect_end` recover.
                if ctx.token(i).map(|t| t.kind) != Some(TokKind::CatchKw) {
                    break;
                }
            }
            _ => break,
        }
    }

    if !saw_handler {
        let kw = &ctx.tokens()[start];
        push_diagnostic(
            diagnostics,
            DiagnosticKind::MissingTryHandler,
            "expected `catch` or `finally`",
            kw.start,
            kw.end,
        );
    }

    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// `struct Name … end` and `mutable struct Name … end`. Dispatched on either the
/// `struct` or the (contextual) `mutable` keyword.
pub(crate) fn parse_struct_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::STRUCT_DEF)];

    // Optional leading `mutable`.
    let mut i = start;
    if ctx.token(i).map(|t| t.kind) == Some(TokKind::MutableKw) {
        events.push(Event::Tok(i));
        let next = ctx.skip_ws(i + 1);
        push_range(&mut events, i + 1, next);
        i = next;
    }

    // The `struct` keyword.
    if ctx.token(i).map(|t| t.kind) == Some(TokKind::StructKw) {
        events.push(Event::Tok(i));
        i += 1;
    } else {
        let kw = &ctx.tokens()[start];
        push_diagnostic(
            diagnostics,
            DiagnosticKind::MissingStruct,
            "expected `struct`",
            kw.start,
            kw.end,
        );
    }

    i = parse_signature(ctx, &mut events, i, diagnostics);
    i = run_block(ctx, &mut events, i, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// Skip (and emit) trivia and `;` separators up to `i`'s next significant token.
/// Inside `abstract`/`primitive type … end` a trailing `;` before `end` is an
/// insignificant separator (`abstract type A ; end` ≡ `abstract type A end`).
fn skip_trivia_and_semis(ctx: &ParserCtx<'_>, events: &mut Vec<Event>, mut i: usize) -> usize {
    loop {
        let next = ctx.skip_trivia(i);
        push_range(events, i, next);
        i = next;
        if ctx.token(i).map(|t| t.kind) == Some(TokKind::Semicolon) {
            events.push(Event::Tok(i));
            i += 1;
        } else {
            return i;
        }
    }
}

/// `abstract type Name end` — a contextual-keyword declaration. `abstract` and
/// `type` are ordinary identifiers elsewhere; here they are bare leaf tokens and
/// the type expression (`A`, `A <: B`, `A{T}`, …) is parsed into a `SIGNATURE`.
/// JuliaSyntax models this as `(abstract <spec>)`, so there is no body block.
pub(crate) fn parse_abstract_type(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::ABSTRACT_DEF), Event::Tok(start)];

    // The contextual `type` keyword (guaranteed adjacent by the caller's gate).
    let type_idx = ctx.skip_trivia(start + 1);
    push_range(&mut events, start + 1, type_idx);
    events.push(Event::Tok(type_idx));

    // The type spec is a real expression (`<:`, `curly`, `where`, …). It has no
    // block body, so trivia (including newlines) up to `end` is insignificant.
    let spec_start = ctx.skip_trivia(type_idx + 1);
    push_range(&mut events, type_idx + 1, spec_start);
    let mut i = spec_start;
    if ctx.token(spec_start).map(|t| t.kind) != Some(TokKind::EndKw)
        && let Some(expr) = parse_name_signature_expr(tokens, spec_start, 0, diagnostics)
    {
        events.push(Event::Start(SyntaxKind::SIGNATURE));
        events.extend(expr.events);
        events.push(Event::Finish);
        i = expr.end;
    }
    let before_end = skip_trivia_and_semis(ctx, &mut events, i);
    i = expect_end(ctx, &mut events, before_end, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// `primitive type Name Bits end` — like [`parse_abstract_type`], but a size
/// expression follows the type spec on the same line. JuliaSyntax models this as
/// `(primitive <spec> <bits>)`; the spec goes in a `SIGNATURE`, the size is a
/// sibling expression node.
pub(crate) fn parse_primitive_type(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::PRIMITIVE_DEF), Event::Tok(start)];

    // The contextual `type` keyword (guaranteed adjacent by the caller's gate).
    let type_idx = ctx.skip_trivia(start + 1);
    push_range(&mut events, start + 1, type_idx);
    events.push(Event::Tok(type_idx));

    // The type spec, parsed as an expression and wrapped in a `SIGNATURE`. The
    // size is *not* swallowed because a juxtaposed name and number (`A 32`,
    // `B 8`) is not a valid expression continuation, so the spec parse stops.
    let spec_start = ctx.skip_trivia(type_idx + 1);
    push_range(&mut events, type_idx + 1, spec_start);
    let mut i = spec_start;
    if ctx.token(spec_start).map(|t| t.kind) != Some(TokKind::EndKw)
        && let Some(expr) = parse_type_spec_expr(tokens, spec_start, diagnostics)
    {
        events.push(Event::Start(SyntaxKind::SIGNATURE));
        events.extend(expr.events);
        events.push(Event::Finish);
        i = expr.end;
    }

    // The bit size: the next expression (possibly on a following line).
    let size_start = ctx.skip_trivia(i);
    push_range(&mut events, i, size_start);
    i = size_start;
    if ctx.token(size_start).map(|t| t.kind) != Some(TokKind::EndKw)
        && let Some(size) = parse_expr(tokens, size_start, 0, diagnostics)
    {
        events.extend(size.events);
        i = size.end;
    }

    let before_end = skip_trivia_and_semis(ctx, &mut events, i);
    i = expect_end(ctx, &mut events, before_end, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// `module Name … end` and `baremodule Name … end`.
pub(crate) fn parse_module_expr(
    tokens: &ParserCtx<'_>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(SyntaxKind::MODULE_DEF), Event::Tok(start)];

    // A module name can follow the keyword on a later line.
    let name_start = ctx.skip_trivia(start + 1);
    push_range(&mut events, start + 1, name_start);
    let mut i = parse_signature(ctx, &mut events, name_start, diagnostics);
    i = run_module_block(ctx, &mut events, i, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, start, diagnostics);
    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// Boundaries retained by a keyword operand while its other expression flags
/// reset to statement scope. `return` inherits all of these; declarations only
/// inherit the enclosing generator boundary.
#[derive(Clone, Copy, Default)]
pub(crate) struct KwOperandContext {
    pub for_ends: bool,
    pub end_marker: bool,
    pub begin_marker: bool,
    pub colon_ends: bool,
}

/// The shape of a simple keyword statement's body after its keyword.
pub(crate) enum KwStmt {
    /// An optional leading expression parsed at statement level, so a top-level
    /// bare comma folds into a tuple (`return x, y` ⇒ `(return (tuple x y))`,
    /// `const x, y = 1, 2` ⇒ `(const (= (tuple x y) (tuple 1 2)))`,
    /// `global a, b = 1, 2` ⇒ `(global (= (tuple a b) (tuple 1 2)))`). Any
    /// remaining same-line tokens are carried through verbatim.
    ///
    /// `optional_value` marks a keyword that may stand alone (`return`), so a
    /// stray closing delimiter in operand position ends it instead of forcing an
    /// inner `(error)`. `context.for_ends` marks comprehension/generator position
    /// (inside `(…)`/`[…]`/`{…}`), where a same-line `for` opens the generator's
    /// iteration clause rather than belonging to the keyword statement
    /// (`[const x = 1 for i in 1:1]` ⇒
    /// `(comprehension (generator (const (= x 1)) (= i (call-i 1 : 1))))`).
    /// `return` also preserves index markers and an enclosing ternary's colon.
    ExprTuple {
        optional_value: bool,
        context: KwOperandContext,
    },
    /// An optional block label, as `break`/`continue` take one in Julia 1.14
    /// (`break outer` ⇒ `(break outer)`). `takes_value` additionally admits a
    /// value after the label, which only `break` accepts (`break outer i * 2` ⇒
    /// `(break outer (call-i i * 2))`). `colon_ends` marks a context where a `:`
    /// is the ternary separator rather than a range colon, so it closes the
    /// keyword instead of starting a label or value (`c ? continue : (x; break)`).
    Label { takes_value: bool, colon_ends: bool },
}

/// Parse a simple keyword-led statement that is not a `… end` block form. The
/// keyword at `start` opens `node_kind`; `body` selects its operand form.
/// Declarations continue across newlines before their required operand.
/// Losslessness holds: every token is parsed into a subtree or carried through
/// verbatim.
pub(crate) fn parse_keyword_stmt(
    tokens: &ParserCtx<'_>,
    start: usize,
    node_kind: SyntaxKind,
    body: KwStmt,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(node_kind), Event::Tok(start)];

    let mut i = start + 1;
    let (optional_value, context) = match body {
        KwStmt::ExprTuple {
            optional_value,
            context,
        } => (optional_value, context),
        KwStmt::Label {
            takes_value,
            colon_ends,
        } => {
            if ctx.options.syntax_edition == crate::parser::SyntaxEdition::Julia113 {
                let next = ctx.skip_ws_and_block_comments(i);
                let end = match ctx.token(next).map(|token| token.kind) {
                    None
                    | Some(
                        TokKind::Newline
                        | TokKind::Comment
                        | TokKind::Semicolon
                        | TokKind::RParen
                        | TokKind::Colon
                        | TokKind::EndKw,
                    ) => i,
                    Some(_) if label_ends(ctx, next, colon_ends) => {
                        // Julia 1.13 rejects this delimiter here. It still
                        // belongs to the enclosing expression or block.
                        let keyword = &ctx.tokens()[start];
                        push_diagnostic(
                            diagnostics,
                            DiagnosticKind::UnexpectedLoopExitDelimiter,
                            &format!("unexpected token after `{}`", keyword.text),
                            keyword.end,
                            keyword.end,
                        );
                        i
                    }
                    Some(_) => {
                        recover_keyword_junk(ctx, &mut events, i, start, colon_ends, diagnostics)
                    }
                };
                events.push(Event::Finish);
                if end != i {
                    events.insert(0, Event::Start(SyntaxKind::ERROR));
                    events.push(Event::Finish);
                }
                return Some(ExprParse { start, end, events });
            }
            if ctx.options.syntax_edition >= crate::parser::SyntaxEdition::Julia114 {
                i = parse_break_label(ctx, &mut events, i, takes_value, colon_ends, diagnostics);
            }
            events.push(Event::Finish);
            i = recover_keyword_junk(ctx, &mut events, i, start, colon_ends, diagnostics);
            return Some(ExprParse {
                start,
                end: i,
                events,
            });
        }
    };
    // Everything below is `KwStmt::ExprTuple`, the only other body shape.
    // In comprehension position the `for` (and the whitespace before it, which
    // the generator's own layout owns) is left for the bracket parser.
    let operand_ends = |i: usize| {
        (header_ends(ctx, i)
            && !(context.end_marker && ctx.token(i).is_some_and(|t| t.kind == TokKind::EndKw)))
            || (context.colon_ends && ctx.token(i).is_some_and(|t| t.kind == TokKind::Colon))
    };
    let stmt_ends = |i: usize| {
        header_ends(ctx, i)
            || (context.colon_ends
                && ctx
                    .token(ctx.skip_ws_and_block_comments(i))
                    .is_some_and(|t| t.kind == TokKind::Colon))
            || (context.for_ends
                && ctx
                    .token(ctx.skip_ws(i))
                    .is_some_and(|t| t.kind == TokKind::ForKw))
    };
    // Declarations require an operand, so newlines and comments before it do
    // not end the statement. `return` may stand alone and keeps its newline.
    let operand_start = if optional_value {
        ctx.skip_ws_and_block_comments(i)
    } else {
        ctx.skip_trivia(i)
    };
    // A keyword whose value is optional (`return`) ends right after the
    // keyword when its operand position is a stray closing delimiter
    // (`return)`, `return ]`), a list separator, or the enclosing ternary's colon. The empty form
    // `(return)` leaves the delimiter and its trivia to the caller, matching
    // `break)`. Value-required keywords (`const`/`global`/`local`)
    // instead need an inner `(error)` synthesis and so do not take this path.
    if optional_value
        && ctx.token(operand_start).is_some_and(|t| {
            is_close_delimiter_tok(t.kind)
                || t.kind == TokKind::Comma
                || (context.colon_ends && t.kind == TokKind::Colon)
        })
    {
        events.push(Event::Finish);
        return Some(ExprParse {
            start,
            end: i,
            events,
        });
    }
    push_range(&mut events, i, operand_start);
    i = operand_start;

    // `stmt_ends` deliberately does not gate the *operand*: a `for` directly in
    // operand position is the keyword's operand, not a generator clause
    // (`[return for i in 1:1]` ⇒ `(vect (return (for …)))`).
    if !operand_ends(i)
        && let Some(expr) = parse_kw_stmt_operand(tokens, i, context, diagnostics)
    {
        events.extend(expr.events);
        i = expr.end;
    }

    // Carry any remaining same-line tokens through verbatim, but build real
    // nodes for the name forms the projector models: an `INTERPOLATION` for an
    // interpolated name (`export $a, $(a*b)`) and a `MACRO_NAME` for a macro
    // name (`export @a`), so the projector reads them as `($ …)`/`@a` rather
    // than a loose `$`/`@` + operand.
    while !stmt_ends(i) {
        match ctx.token(i).map(|t| t.kind) {
            Some(TokKind::Dollar) => {
                let interp = parse_prefix_interpolation(ctx, i, diagnostics);
                events.extend(interp.events);
                i = interp.end;
            }
            Some(TokKind::At) => {
                i = push_macro_name(ctx, &mut events, i, diagnostics);
            }
            _ => {
                events.push(Event::Tok(i));
                i += 1;
            }
        }
    }

    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// Parse the optional label (and, for `break`, the optional value) that follows
/// a `break`/`continue` keyword, appending the events. `i` is the index just past
/// the keyword; returns the index after whatever was consumed.
///
/// Julia 1.14 labels a block with `@label name begin … end` and jumps out of it
/// with `break name` — or `break name value`, which also supplies the block's
/// value. The label must be a name: an identifier, an interpolation, or a
/// `var"…"` non-standard identifier; anything else is error-wrapped
/// (`break 1` ⇒ `(break (error-t 1))`). A `continue` takes no value, so anything
/// after its label is recovered after the completed keyword node.
fn parse_break_label(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    i: usize,
    takes_value: bool,
    colon_ends: bool,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    // Where the label (or the value after it) would start, the keyword may
    // instead already be complete. Besides the ordinary header terminators that
    // is a `,`, which belongs to an enclosing tuple or argument list
    // (`break outer, y` ⇒ `(tuple (break outer) y)`), and — only where a `:` is
    // the ternary separator rather than a range colon — the `:` itself, so
    // `allow_ws ? continue : (result = false; break)` keeps its else-branch.
    let ends = |at| label_ends(ctx, at, colon_ends);
    let label_start = ctx.skip_ws_and_block_comments(i);
    if ends(label_start) {
        if ctx.token(label_start).map(|t| t.kind) == Some(TokKind::Comma) {
            let keyword = &ctx.tokens()[i - 1];
            push_diagnostic(
                diagnostics,
                DiagnosticKind::UnexpectedComma,
                &format!("unexpected comma after `{}`", keyword.text),
                keyword.end,
                keyword.end,
            );
        }
        // A bare `break`/`continue`. The trivia belongs to the enclosing block
        // or list, so leave the index where it was.
        return i;
    }
    push_range(events, i, label_start);

    let mut i = match ctx.token(label_start).map(|t| t.kind) {
        Some(TokKind::Ident) => {
            events.push(Event::Start(SyntaxKind::NAME));
            events.push(Event::Tok(label_start));
            events.push(Event::Finish);
            label_start + 1
        }
        Some(TokKind::Dollar) => {
            let interp = parse_prefix_interpolation(ctx, label_start, diagnostics);
            events.extend(interp.events);
            interp.end
        }
        Some(TokKind::StringPrefix) if is_var_identifier_start(ctx, label_start) => {
            match push_var_macro_name(ctx, events, label_start, diagnostics) {
                Some(end) => end,
                None => label_start,
            }
        }
        _ => {
            // Not a name. JuliaSyntax parses the operand anyway and wraps it in a
            // recovery error, keeping the keyword's own node intact
            // (`break 1` ⇒ `(break (error-t 1))`).
            let Some(expr) = parse_expr(ctx.tokens(), label_start, 0, diagnostics) else {
                return i;
            };
            let tok = &ctx.tokens()[label_start];
            push_diagnostic(
                diagnostics,
                DiagnosticKind::InvalidBreakLabel,
                "expected identifier for break label",
                tok.start,
                tok.end,
            );
            events.push(Event::Start(SyntaxKind::ERROR));
            events.extend(expr.events);
            events.push(Event::Finish);
            return expr.end;
        }
    };

    if !takes_value {
        return i;
    }
    let value_start = ctx.skip_ws_and_block_comments(i);
    if ends(value_start) {
        return i;
    }
    // A supplied value owns its bare tuple (`break lbl x, y`), while a comma
    // directly after the label belongs outside the keyword (`break lbl, y`).
    let Some(expr) = parse_break_value(ctx.tokens(), value_start, colon_ends, diagnostics) else {
        return i;
    };
    push_range(events, i, value_start);
    events.extend(expr.events);
    i = expr.end;
    i
}

fn label_ends(ctx: &ParserCtx<'_>, at: usize, colon_ends: bool) -> bool {
    header_ends(ctx, at)
        || ctx
            .token(at)
            .is_some_and(|t| t.kind == TokKind::Comma || (colon_ends && t.kind == TokKind::Colon))
}

/// The keyword owns this recovery so a malformed line does not truncate its
/// enclosing statement block.
fn recover_keyword_junk(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    i: usize,
    keyword: usize,
    colon_ends: bool,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let ends = |at| label_ends(ctx, at, colon_ends);
    let first = ctx.skip_ws_and_block_comments(i);
    if ends(first) {
        return i;
    }

    push_range(events, i, first);
    events.push(Event::Start(SyntaxKind::ERROR));
    let mut end = first + 1;
    loop {
        // Leave separator trivia for the enclosing expression, which uses it
        // to check ternary spacing. At EOF it belongs to the truncated run.
        let next = ctx.skip_ws_and_comments(end);
        if ctx.token(next).is_none() {
            end = next;
            break;
        }
        if ends(next) {
            break;
        }
        end = next + 1;
    }
    push_range(events, first, end);
    push_diagnostic(
        diagnostics,
        DiagnosticKind::TrailingJunk,
        &format!("unexpected token after `{}`", ctx.tokens()[keyword].text),
        ctx.tokens()[first].start,
        ctx.tokens()[first].end,
    );
    if ctx.token(end).is_none() {
        let eof = ctx.tokens()[end - 1].end;
        push_diagnostic(
            diagnostics,
            DiagnosticKind::PrematureEndOfInput,
            "premature end of input",
            eof,
            eof,
        );
    }
    events.push(Event::Finish);
    end
}

/// Parse an `export`/`public` name-list statement. The keyword at `start` opens
/// `node_kind`, followed by a comma-separated list of exported names. A name is a
/// bare identifier, an operator used as a name (`export +, ==`, `export ⊕`), an
/// interpolated name (`export $a, $(a*b)`), or a macro name (`export @a`,
/// `export @var"#"`). A newline directly after the keyword or after a comma
/// continues the list onto the next line (`export a, \n b`); a newline after a
/// complete name ends the statement (`export a \n b` is two statements). Every
/// token is either parsed into a name subtree or carried through verbatim, so
/// losslessness holds.
pub(crate) fn parse_name_list_stmt(
    tokens: &ParserCtx<'_>,
    start: usize,
    node_kind: SyntaxKind,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(node_kind), Event::Tok(start)];

    // `public` is a names-only compatibility shim: after a complete name it
    // continues only across a comma, ending the statement at any other following
    // token (`public x = 1` ⇒ `(public x) (error-t = 1)`, `public a b` ⇒
    // `(public a) (error-t b)`). `export` instead re-enters the operator parser
    // (`export x = 1` ⇒ `(= (export x) 1)`), so it keeps carrying every same-line
    // token; the leftover that a stopped `public` leaves behind is recovered by
    // the toplevel trailing-junk driver.
    let is_public = node_kind == SyntaxKind::PUBLIC_STMT;

    // A newline (or comment) directly after the keyword continues onto the next
    // line (`export\n # re-exports\n Any`), so skip all trivia, not just newlines.
    let mut i = ctx.skip_trivia(start + 1);
    push_range(&mut events, start + 1, i);

    while !header_ends(ctx, i) {
        let mut consumed_name = false;
        match ctx.token(i).map(|t| t.kind) {
            // An interpolated name (`export $a, $(a*b)`) → `($ …)`.
            Some(TokKind::Dollar) => {
                let interp = parse_prefix_interpolation(ctx, i, diagnostics);
                events.extend(interp.events);
                i = interp.end;
                consumed_name = true;
            }
            // A `var"…"` non-standard identifier (`export var"complicated name"`)
            // → `(var …)`. Without this it falls through to the verbatim arm,
            // where the projector's name filter drops it entirely.
            Some(TokKind::StringPrefix) if is_var_identifier_start(ctx, i) => {
                match push_var_macro_name(ctx, &mut events, i, diagnostics) {
                    Some(end) => i = end,
                    None => i += 1,
                }
                consumed_name = true;
            }
            // A macro name (`export @a`, `export @var"#"`) → `@a`.
            Some(TokKind::At) => {
                i = push_macro_name(ctx, &mut events, i, diagnostics);
                consumed_name = true;
            }
            // A parenthesized `export` item (`export (x)`, `export (x::T)`) is
            // parsed as a real node so the projector can unwrap a single-symbol
            // paren or error-wrap any other parenthesized expression. `public`
            // has no paren form (`public (x)` is a call), so this is export-only.
            Some(TokKind::LParen) if !is_public => {
                if let Some(item) = parse_paren(ctx, i, false, false, diagnostics) {
                    events.extend(item.events);
                    i = item.end;
                    consumed_name = true;
                } else {
                    events.push(Event::Tok(i));
                    i += 1;
                    consumed_name = true;
                }
            }
            // A comma separates names and allows the list to continue onto the
            // next line: a newline or comment right after the comma is skipped
            // (`export Core,\n # key types\n Any`), matching the sibling
            // comma-continuation lists (bare tuple, `let`, `import`).
            Some(TokKind::Comma) => {
                events.push(Event::Tok(i));
                let next = ctx.skip_trivia(i + 1);
                push_range(&mut events, i + 1, next);
                i = next;
            }
            // A bare identifier, an operator name, or any other same-line token
            // (parens around an interpolation, intervening whitespace) carried
            // through verbatim.
            _ => {
                let is_ws = ctx.token(i).is_some_and(|t| t.kind.is_trivia());
                events.push(Event::Tok(i));
                i += 1;
                consumed_name = !is_ws;
            }
        }
        // `public` stops once a complete name is not followed by a comma.
        if is_public && consumed_name {
            let sep = ctx.skip_ws(i);
            if !matches!(ctx.token(sep).map(|t| t.kind), Some(TokKind::Comma)) {
                break;
            }
        }
    }

    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// Parse an `import`/`using` directive into a real path tree. The keyword at
/// `start` opens `node_kind`; what follows is a comma-separated list of clauses,
/// optionally split by a top-level `:` into a base path and a list of imported
/// names (`import A: x, y`). Each clause is an [`IMPORT_PATH`](SyntaxKind) —
/// leading relative dots plus dot-separated name components — optionally wrapped
/// in an [`IMPORT_ALIAS`](SyntaxKind) for an `as` rename. The `:`/`,` separators
/// are kept as tokens so the projector can group base-vs-names. Anything the path
/// grammar doesn't recognize (operator names, `@macro`/`$interp` paths) is carried
/// through verbatim to preserve losslessness; those remain divergences for now.
pub(crate) fn parse_import_stmt(
    tokens: &ParserCtx<'_>,
    start: usize,
    node_kind: SyntaxKind,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<ExprParse> {
    let ctx = tokens;
    let mut events = vec![Event::Start(node_kind), Event::Tok(start)];

    // An `as` rename is valid in an `import` base path (`import A as B`) and in
    // any name list after the top-level `:` (`using A: x as y`), but invalid in a
    // `using` base path (`using A as B` ⇒ `(error (as …))`) and in an `import`
    // base path when a `: names` list follows (`import A as B: x` ⇒ `(error (as
    // …))`). A `using` base alias that *also* has a following `:` stacks both
    // invalidities (`using A as B: x` ⇒ `(error (error (as …)))`). So each
    // alias's error-wrap depth = (in a `using` base) + (a valid `:` follows).
    let is_using = node_kind == SyntaxKind::USING_STMT;

    // A top-level `:` is the base/names split only when it is the *first*
    // separator (directly after the base path). After a comma, any `:` is
    // recovery. Probe the base clause's following separator to learn which.
    let valid_colon = {
        let (mut probe, mut probe_diags) = (Vec::new(), Vec::new());
        let base_end = parse_import_clause(ctx, &mut probe, start + 1, 0, &mut probe_diags);
        let sep = ctx.skip_ws(base_end);
        ctx.token(sep).map(|t| t.kind) == Some(TokKind::Colon)
    };

    let base_wraps = usize::from(is_using) + usize::from(valid_colon);
    let mut i = parse_import_clause(ctx, &mut events, start + 1, base_wraps, diagnostics);

    // Comma-separated further clauses, plus an optional single `:` that switches
    // from the base path to the list of imported names. Both separators feed the
    // same clause parser; the projector reads the `:` to group base vs. names.
    let mut valid_colon_consumed = false;
    let mut first_sep = true;
    loop {
        let sep = ctx.skip_ws_and_block_comments(i);
        match ctx.token(sep).map(|t| t.kind) {
            // Only horizontal whitespace may precede an import colon.
            Some(kind @ (TokKind::Comma | TokKind::Colon))
                if kind == TokKind::Comma || ctx.skip_ws(i) == sep =>
            {
                push_range(&mut events, i, sep);
                events.push(Event::Tok(sep));
                let is_valid_colon = kind == TokKind::Colon && first_sep && valid_colon;
                first_sep = false;
                if is_valid_colon {
                    valid_colon_consumed = true;
                    i = parse_import_clause(ctx, &mut events, sep + 1, 0, diagnostics);
                } else if kind == TokKind::Colon {
                    // A `:` that is not the base/names split is recovery: the
                    // clause after it is wrapped in an `ERROR` node (projected
                    // `(error-t …)` via the recorded diagnostic) and grouping stops.
                    events.push(Event::Start(SyntaxKind::ERROR));
                    i = parse_import_clause(ctx, &mut events, sep + 1, 0, diagnostics);
                    events.push(Event::Finish);
                    if i > sep + 1 {
                        let last = &ctx.tokens()[i - 1];
                        push_diagnostic(
                            diagnostics,
                            DiagnosticKind::ImportRecoveryColon,
                            "recovery `:` in import",
                            last.start,
                            last.end,
                        );
                    }
                    break;
                } else {
                    let wraps = usize::from(is_using && !valid_colon_consumed);
                    i = parse_import_clause(ctx, &mut events, sep + 1, wraps, diagnostics);
                }
            }
            _ => break,
        }
    }

    // Carry any remaining same-line tokens through verbatim (unrecognized path
    // forms), keeping losslessness.
    while !header_ends(ctx, i) {
        events.push(Event::Tok(i));
        i += 1;
    }

    events.push(Event::Finish);
    Some(ExprParse {
        start,
        end: i,
        events,
    })
}

/// Parse one import clause: an [`IMPORT_PATH`](SyntaxKind), optionally followed by
/// `as <name>` (wrapping the path in an [`IMPORT_ALIAS`](SyntaxKind)). Emits the
/// leading whitespace before the path, then the path subtree. Returns the index
/// after the clause (unchanged if no path is recognized, so the caller's verbatim
/// passthrough takes over).
fn parse_import_clause(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    after_sep: usize,
    error_wraps: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    // A separator (`import` keyword, `,`, or the base/names `:`) suppresses the
    // statement-terminating newline, so the next clause may begin on a later line
    // (`import A:\n b,\n c`). Skip newlines and comments — not just horizontal
    // whitespace — to reach the path. A newline *before* the next separator still
    // terminates. The caller skips horizontal whitespace before separators
    // and block comments before commas.
    let path_start = ctx.skip_trivia(after_sep);

    let mut path_events = Vec::new();
    let path_end = parse_import_path(ctx, &mut path_events, path_start, diagnostics);
    if path_end == path_start {
        // Nothing recognized as a path; leave it (and its leading whitespace) to
        // the caller's verbatim passthrough.
        return after_sep;
    }
    // Commit the leading whitespace only now that a path was recognized, so the
    // failure path above doesn't double-emit it.
    push_range(events, after_sep, path_start);

    // `as <name>` rename — `as` is a contextual identifier.
    let as_idx = ctx.skip_ws(path_end);
    if is_as_kw(ctx, as_idx) {
        let alias_start = ctx.skip_ws(as_idx + 1);
        let mut alias_events = Vec::new();
        let alias_end = match ctx.token(alias_start).map(|t| t.kind) {
            Some(TokKind::Ident) => {
                alias_events.push(Event::Tok(alias_start));
                Some(alias_start + 1)
            }
            Some(TokKind::At)
                if ctx.token(alias_start + 1).map(|t| t.kind) == Some(TokKind::Ident) =>
            {
                Some(push_macro_name(
                    ctx,
                    &mut alias_events,
                    alias_start,
                    diagnostics,
                ))
            }
            _ => None,
        };
        if let Some(alias_end) = alias_end {
            // An invalid alias is wrapped in `(error …)` so the projector emits
            // `(error (as …))`; a `using` base alias that also precedes a valid
            // `:` stacks two wraps (`(error (error (as …)))`).
            for _ in 0..error_wraps {
                events.push(Event::Start(SyntaxKind::ERROR));
            }
            events.push(Event::Start(SyntaxKind::IMPORT_ALIAS));
            events.extend(path_events);
            push_range(events, path_end, as_idx);
            events.push(Event::Tok(as_idx)); // `as`
            push_range(events, as_idx + 1, alias_start);
            events.extend(alias_events);
            events.push(Event::Finish);
            for _ in 0..error_wraps {
                events.push(Event::Finish);
            }
            if error_wraps > 0 {
                let as_token = &ctx.tokens()[as_idx];
                push_diagnostic(
                    diagnostics,
                    DiagnosticKind::InvalidAsAlias,
                    "invalid `as` alias",
                    as_token.start,
                    as_token.end,
                );
            }
            return alias_end;
        }
    }

    events.extend(path_events);
    path_end
}

/// Emit a [`MACRO_NAME`](SyntaxKind) node for a macro name used as a directive
/// name (`export @a`, `import A.@x`): the `@` sigil at `at_idx` plus an adjacent
/// identifier. Returns the index just past the name. Unlike a macro *call*, no
/// arguments and no dotted chain are consumed — in these positions Julia treats a
/// trailing `.mac` as a separate (erroring) component, and the import-path loop
/// handles further dotted components itself.
fn push_macro_name(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    at_idx: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    events.push(Event::Start(SyntaxKind::MACRO_NAME));
    events.push(Event::Tok(at_idx)); // `@`
    let mut i = at_idx + 1;
    if let Some(end) = push_var_macro_name(ctx, events, i, diagnostics) {
        // A `var"…"` non-standard identifier name (`export @var"#"`).
        i = end;
    } else if ctx.token(i).map(|t| t.kind) == Some(TokKind::Ident) {
        events.push(Event::Tok(i));
        i += 1;
    }
    events.push(Event::Finish);
    i
}

/// Parse a single dotted import path into an [`IMPORT_PATH`](SyntaxKind) node:
/// leading relative dots (`.`/`..`/`...`) followed by dot-separated identifier
/// components (`A.B.C`). Returns the index after the path; equal to `start` when
/// no path is recognized.
fn parse_import_path(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let mut i = start;
    let mut body = Vec::new();

    // Leading relative dots: `.`/`..`/`...`, optionally separated by whitespace
    // (`import . .A` ⇒ two leading dots). The separating whitespace is carried
    // into the path verbatim so the projector (which counts dots) stays faithful.
    loop {
        let dot = ctx.skip_ws(i);
        if matches!(
            ctx.token(dot).map(|t| t.kind),
            Some(TokKind::Dot | TokKind::DotDot | TokKind::DotDotDot)
        ) {
            push_range(&mut body, i, dot);
            body.push(Event::Tok(dot));
            i = dot + 1;
        } else {
            break;
        }
    }

    // First name component: an identifier, or a bare operator symbol when the
    // clause's whole path is an operator (`import A: +`, `import .⋆`, `import ⋆`).
    match ctx.token(i).map(|t| t.kind) {
        Some(TokKind::Ident) => {
            body.push(Event::Tok(i));
            i += 1;
        }
        Some(TokKind::Dollar) => {
            // An interpolated path root (`import $A`): a real `INTERPOLATION`
            // node the projector reads as `($ A)`.
            let interp = parse_prefix_interpolation(ctx, i, diagnostics);
            body.extend(interp.events);
            i = interp.end;
        }
        Some(TokKind::At) => {
            // A macro-name path root (`import @x`, `import .@x`): a `MACRO_NAME`
            // node the projector reads as `@x`.
            i = push_macro_name(ctx, &mut body, i, diagnostics);
        }
        Some(TokKind::StringPrefix) if is_var_identifier_start(ctx, i) => {
            // A `var"…"` non-standard identifier as the path name
            // (`import A: var"a b"`): a `NONSTANDARD_IDENTIFIER` the projector
            // reads as `(var a b)`.
            match push_var_macro_name(ctx, &mut body, i, diagnostics) {
                Some(end) => i = end,
                None => return start,
            }
        }
        Some(TokKind::Colon)
            if parse_quote_sym(ctx, i, &mut Vec::new(), false, false, false, false).is_some() =>
        {
            // A quoted symbol may occupy a whole clause (`using :A`) or a name
            // after the base/list separator (`using A: :b`). JuliaSyntax keeps
            // it in the path but rejects the quoted name; this also prevents the
            // quote colon from being mistaken for an import-list separator.
            i = push_invalid_quoted_import_name(ctx, &mut body, i, diagnostics)
                .expect("guarded quoted import name");
        }
        Some(k) if is_op_name(k) || is_unicode_op_name(k) || is_dotted_op_name(k) => {
            // A leading operator name. A fused dotted operator (`import .==`,
            // `import .⋆`) carries a relative-import `.` the projector splits out.
            body.push(Event::Tok(i));
            i += 1;
        }
        Some(TokKind::LParen) if paren_operator_name(ctx, i).is_some() => {
            // A parenthesized operator name (`using A: (..)`, `import A: (+)`).
            // The parens are how `..` is named at all — bare, its dots read as a
            // relative path (`using A: ..` is `(importpath . . (error (error)))`)
            // — and JuliaSyntax projects them away: `(importpath ..)`. Wrap the
            // operator in an `OPERATOR_ATOM` so the projector renders the name
            // whole rather than counting its dots as relative-import dots.
            let (op, rparen) = paren_operator_name(ctx, i).expect("guarded above");
            body.push(Event::Tok(i)); // `(`
            push_range(&mut body, i + 1, op);
            body.push(Event::Start(SyntaxKind::OPERATOR_ATOM));
            body.push(Event::Tok(op));
            body.push(Event::Finish);
            push_range(&mut body, op + 1, rparen);
            body.push(Event::Tok(rparen)); // `)`
            i = rparen + 1;
        }
        Some(TokKind::LParen) if paren_quoted_import_name(ctx, i).is_some() => {
            // Parentheses around a quoted import name are punctuation in the
            // oracle shape (`using (:A)` has the same path as `using :A`).
            let (colon, rparen) =
                paren_quoted_import_name(ctx, i).expect("guarded by `paren_quoted_import_name`");
            body.push(Event::Tok(i)); // `(`
            push_range(&mut body, i + 1, colon);
            let end = push_invalid_quoted_import_name(ctx, &mut body, colon, diagnostics)
                .expect("guarded quoted import name");
            push_range(&mut body, end, rparen);
            body.push(Event::Tok(rparen)); // `)`
            i = rparen + 1;
        }
        // A parenthesized path name (`import (x)`, `import ..($(x))`). The parens
        // are punctuation JuliaSyntax drops, so the component projects as if bare.
        // Falls through to the no-name path when the parens hold anything else.
        Some(TokKind::LParen) if paren_path_name(ctx, i).is_some() => {
            i = push_paren_path_name(ctx, &mut body, i, diagnostics);
        }
        _ => {
            // No name: a bare relative path (`import .`) keeps just the dots;
            // nothing at all means no path here.
            if body.is_empty() {
                return start;
            }
            events.push(Event::Start(SyntaxKind::IMPORT_PATH));
            events.extend(body);
            events.push(Event::Finish);
            return i;
        }
    }

    // Further `.component` parts, kept tight (no internal whitespace). A
    // component is an identifier (`A.B`), a fused dotted operator (`A.==`, lexed
    // as one `.==` token whose leading dot is the separator), or a quoted
    // operator symbol (`A.:+` → `.` `:` `+` → `(quote-: +)`).
    loop {
        match (
            ctx.token(i).map(|t| t.kind),
            ctx.token(i + 1).map(|t| t.kind),
        ) {
            (Some(TokKind::Dot), Some(TokKind::Ident)) => {
                body.push(Event::Tok(i)); // separating `.`
                body.push(Event::Tok(i + 1)); // name
                i += 2;
            }
            (Some(TokKind::Dot), Some(TokKind::Dollar)) => {
                // An interpolated component (`import A.$b`, `@eval import
                // Base.$(op)`): an `INTERPOLATION` node the projector reads as
                // `($ b)`, exactly like an interpolated path root.
                let interp = parse_prefix_interpolation(ctx, i + 1, diagnostics);
                body.push(Event::Tok(i)); // separating `.`
                body.extend(interp.events);
                i = interp.end;
            }
            (Some(TokKind::Dot), Some(TokKind::At)) => {
                // A macro-name component (`import A.@x` → `(importpath A @x)`).
                body.push(Event::Tok(i)); // separating `.`
                i = push_macro_name(ctx, &mut body, i + 1, diagnostics);
            }
            (Some(TokKind::Dot), Some(TokKind::Colon)) => {
                // A quoted symbol component (`A.:+` → `(quote-: +)`, `A.:(+)` →
                // `(quote-: +)`). The `:` and everything after it is a `QUOTE_SYM`.
                // A field-access RHS, not a value position, so a closing block
                // keyword after the `:` stays quoted.
                let Some(quote) =
                    parse_quote_sym(ctx, i + 1, diagnostics, false, false, false, false)
                else {
                    break;
                };
                body.push(Event::Tok(i)); // separating `.`
                body.extend(quote.events);
                i = quote.end;
            }
            (Some(TokKind::Dot), Some(TokKind::LParen))
                if ctx.token(i + 2).map(|t| t.kind) == Some(TokKind::Colon) =>
            {
                // A parenthesized quoted symbol (`A.(:+)` → `(quote-: +)`). The
                // parens wrap a `QUOTE_SYM`; both project away to the bare quote.
                let Some(quote) =
                    parse_quote_sym(ctx, i + 2, diagnostics, false, false, false, false)
                else {
                    break;
                };
                let rparen = quote.end;
                if ctx.token(rparen).map(|t| t.kind) != Some(TokKind::RParen) {
                    break;
                }
                body.push(Event::Tok(i)); // separating `.`
                body.push(Event::Start(SyntaxKind::PAREN_EXPR));
                body.push(Event::Tok(i + 1)); // `(`
                body.extend(quote.events);
                body.push(Event::Tok(rparen)); // `)`
                finish(&mut body, SyntaxKind::PAREN_EXPR);
                i = rparen + 1;
            }
            (Some(TokKind::Dot), Some(TokKind::LParen))
                if paren_path_name(ctx, i + 1).is_some() =>
            {
                // A parenthesized component (`import a.(b)`, `import a.($(b))`),
                // the paren-wrapped twin of the plain `.name` arm above.
                body.push(Event::Tok(i)); // separating `.`
                i = push_paren_path_name(ctx, &mut body, i + 1, diagnostics);
            }
            (Some(TokKind::DotDotDot), _) => {
                // A `..` range-operator component (`import A...` → `(importpath A
                // ..)`): the `...` is the separator dot fused with the `..` name.
                body.push(Event::Tok(i));
                i += 1;
            }
            (Some(k), _) if is_dotted_op_name(k) || is_unicode_op_name(k) => {
                // A fused dotted operator component: the separator dot fused to an
                // operator name. ASCII (`import A.==` → `(importpath A ==)`) and
                // single-codepoint unicode (`import A.⋆.f` → `(importpath A ⋆ f)`)
                // both arrive as one token whose leading `.` the projector strips.
                body.push(Event::Tok(i));
                i += 1;
            }
            _ => break,
        }
    }

    events.push(Event::Start(SyntaxKind::IMPORT_PATH));
    events.extend(body);
    events.push(Event::Finish);
    i
}

/// Parse and error-wrap a quoted symbol used as an import-path name.
fn push_invalid_quoted_import_name(
    ctx: &ParserCtx<'_>,
    body: &mut Vec<Event>,
    colon: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<usize> {
    let quote = parse_quote_sym(ctx, colon, diagnostics, false, false, false, false)?;
    body.push(Event::Start(SyntaxKind::ERROR));
    body.extend(quote.events);
    body.push(Event::Finish);

    let token = &ctx.tokens()[colon];
    push_diagnostic(
        diagnostics,
        DiagnosticKind::InvalidQuotedImportName,
        "quoted symbol is not a valid import name",
        token.start,
        token.end,
    );
    Some(quote.end)
}

/// Find a parenthesized quoted symbol used as one import-path name.
fn paren_quoted_import_name(ctx: &ParserCtx<'_>, lparen: usize) -> Option<(usize, usize)> {
    let colon = ctx.skip_ws(lparen + 1);
    if ctx.token(colon)?.kind != TokKind::Colon {
        return None;
    }
    let quote = parse_quote_sym(ctx, colon, &mut Vec::new(), false, false, false, false)?;
    let rparen = ctx.skip_ws(quote.end);
    (ctx.token(rparen)?.kind == TokKind::RParen).then_some((colon, rparen))
}

/// A `(op)` group at `lparen_idx` naming a single operator, as an import clause
/// spells one that cannot stand bare (`using A: (..)`, `import .Base: (:)`).
/// Returns the operator's
/// token index and the closing paren's. Only a lone *undotted* operator qualifies
/// — anything else in the parens is an expression, not a name, and a broadcast
/// operator is not importable at all (`import A: (.==)` is an error in Julia).
fn paren_operator_name(ctx: &ParserCtx<'_>, lparen_idx: usize) -> Option<(usize, usize)> {
    let op = ctx.skip_ws(lparen_idx + 1);
    let kind = ctx.token(op)?.kind;
    if !(is_op_name(kind)
        || is_unicode_op_name(kind)
        || matches!(kind, TokKind::DotDot | TokKind::Colon))
    {
        return None;
    }
    let rparen = ctx.skip_ws(op + 1);
    (ctx.token(rparen)?.kind == TokKind::RParen).then_some((op, rparen))
}

/// A `(name)` group at `lparen_idx` wrapping a single import-path *name* — an
/// identifier (`import (x)`) or an interpolation (`import ..($(x))`, `import
/// a.($(b))`). Returns the closing paren's index. JuliaSyntax drops the parens
/// entirely (`import a.(b)` ⇒ `(importpath a b)`), so they are punctuation here.
/// Operator names go through [`paren_operator_name`] instead, which the caller
/// tries first.
fn paren_path_name(ctx: &ParserCtx<'_>, lparen_idx: usize) -> Option<usize> {
    let name = ctx.skip_ws(lparen_idx + 1);
    let end = match ctx.token(name)?.kind {
        TokKind::Ident => name + 1,
        // Measure the interpolation with a throwaway diagnostics sink; the real
        // parse in `push_paren_path_name` records them once.
        TokKind::Dollar => parse_prefix_interpolation(ctx, name, &mut Vec::new()).end,
        _ => return None,
    };
    let rparen = ctx.skip_ws(end);
    (ctx.token(rparen)?.kind == TokKind::RParen).then_some(rparen)
}

/// Emit the `(name)` group [`paren_path_name`] accepted, delimiters and all, and
/// return the index just past the closing paren. Only call after that guard.
fn push_paren_path_name(
    ctx: &ParserCtx<'_>,
    body: &mut Vec<Event>,
    lparen_idx: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let rparen = paren_path_name(ctx, lparen_idx).expect("guarded by `paren_path_name`");
    let name = ctx.skip_ws(lparen_idx + 1);
    body.push(Event::Tok(lparen_idx)); // `(`
    push_range(body, lparen_idx + 1, name);
    let end = if ctx.token(name).map(|t| t.kind) == Some(TokKind::Dollar) {
        let interp = parse_prefix_interpolation(ctx, name, diagnostics);
        body.extend(interp.events);
        interp.end
    } else {
        body.push(Event::Tok(name));
        name + 1
    };
    push_range(body, end, rparen);
    body.push(Event::Tok(rparen)); // `)`
    rparen + 1
}

/// An undotted operator symbol usable as a bare import-path name (`import A: +`,
/// `import A.:+`, `import A: +, ==`). Excludes the `:` list separator, the
/// relative-dot tokens, and assignment forms (`=`, `+=`).
pub(super) fn is_op_name(kind: TokKind) -> bool {
    use TokKind::*;
    matches!(
        kind,
        Plus | Minus
            | Star
            | Slash
            | Backslash
            | SlashSlash
            | Caret
            | Percent
            | PlusPercent
            | MinusPercent
            | StarPercent
            | PlusPlus
            | EqEq
            | NotEq
            | EqEqEq
            | NotEqEq
            | Lt
            | Le
            | Gt
            | Ge
            | AndAnd
            | OrOr
            | Subtype
            | Supertype
            | Arrow
            | LongArrow
            | LeftRightArrow
            | LeftLongArrow
            | FatArrow
            | Shl
            | Shr
            | UShr
            | PipeGt
            | PipeLt
            | Bang
            | Amp
            | Pipe
            | Tilde
    )
}

/// Mirror of JuliaSyntax's `was_eventually_call`, over a parsed node's event
/// slice: peel `where`/`parens`/infix-`::` off the front (following the first
/// child) and report whether a call is reached. Used to decide whether a
/// parenthesized `function` signature is an anonymous argument tuple
/// (`function (x) end` → `(tuple-p x)`) or a named-function signature in parens
/// (`function (x*y) end` → `(call-i x * y)`, parens stripped). `events` must be
/// the balanced event slice of a single node (`events[0]` its `Start`).
fn signature_eventually_call(events: &[Event], tokens: &ParserCtx<'_>) -> bool {
    use SyntaxKind::*;
    match events.first() {
        Some(Event::Start(CALL_EXPR)) => true,
        Some(Event::Start(TYPE_ANNOTATION | WHERE_EXPR | PAREN_EXPR)) => {
            first_child_slice(events).is_some_and(|child| signature_eventually_call(child, tokens))
        }
        // A `BINARY_EXPR` is a call iff its operator is an ordinary infix-call
        // operator (`*`, `=>`, `<`, …); the short-circuit/type/arrow/field/dotted
        // operators model as their own heads, not `call` (mirrors the `CallI`
        // arms of the projector's `infix_head`).
        Some(Event::Start(BINARY_EXPR)) => {
            direct_child_operator(events, tokens).is_some_and(is_call_infix_operator)
        }
        _ => false,
    }
}

/// The balanced event slice of `events`' first child node (`events[0]` is the
/// parent `Start`), skipping any leading delimiter/trivia tokens. `None` if the
/// node has no child node.
fn first_child_slice(events: &[Event]) -> Option<&[Event]> {
    let mut depth = 0i32;
    let mut start = None;
    for (i, ev) in events.iter().enumerate() {
        match ev {
            Event::Start(_) => {
                depth += 1;
                if depth == 2 {
                    start = Some(i);
                    break;
                }
            }
            Event::Finish => depth -= 1,
            Event::Tok(_) => {}
        }
    }
    let start = start?;
    let mut depth = 0i32;
    for (i, ev) in events[start..].iter().enumerate() {
        match ev {
            Event::Start(_) => depth += 1,
            Event::Finish => {
                depth -= 1;
                if depth == 0 {
                    return Some(&events[start..=start + i]);
                }
            }
            Event::Tok(_) => {}
        }
    }
    None
}

/// The kind of a binary node's operator: its first significant direct-child
/// token (depth 1), skipping trivia. Operands are deeper child nodes.
fn direct_child_operator(events: &[Event], tokens: &ParserCtx<'_>) -> Option<TokKind> {
    let mut depth = 0i32;
    for ev in events {
        match ev {
            Event::Start(_) => depth += 1,
            Event::Finish => depth -= 1,
            Event::Tok(i) => {
                let kind = tokens[*i].kind;
                if depth == 1 && !kind.is_trivia() {
                    return Some(kind);
                }
            }
        }
    }
    None
}

/// Whether `kind` is an ordinary infix-call operator — one JuliaSyntax models as
/// `K"call"` (and the projector's `infix_head` maps to `CallI`). Excludes the
/// short-circuit (`&&`/`||`), type (`<:`/`>:`), `-->`, field-access `.`, and all
/// dotted/broadcast operators, which carry their own heads.
fn is_call_infix_operator(kind: TokKind) -> bool {
    use TokKind::*;
    matches!(
        kind,
        Plus | Minus
            | Star
            | Slash
            | Backslash
            | SlashSlash
            | Caret
            | Percent
            | PlusPercent
            | MinusPercent
            | StarPercent
            | PlusPlus
            | Colon
            | DotDot
            | FatArrow
            | PipeGt
            | PipeLt
            | LeftRightArrow
            | Shl
            | Shr
            | UShr
            | Amp
            | Pipe
            | EqEq
            | NotEq
            | Lt
            | Le
            | Gt
            | Ge
            | Tilde
    )
}

/// A fused dotted (broadcast) operator token (`.+`, `.==`). In an import path
/// these encode a separator dot fused to an operator name, so the projector
/// strips the leading dot (`import A.==` → `(importpath A ==)`).
fn is_dotted_op_name(kind: TokKind) -> bool {
    use TokKind::*;
    matches!(
        kind,
        DotPlus
            | DotMinus
            | DotStar
            | DotPlusPercent
            | DotMinusPercent
            | DotStarPercent
            | DotSlash
            | DotSlashSlash
            | DotCaret
            | DotPercent
            | DotEqEq
            | DotNotEq
            | DotEqEqEq
            | DotNotEqEq
            | DotLt
            | DotLe
            | DotGt
            | DotGe
            | DotShl
            | DotShr
            | DotUShr
            | DotAndAnd
            | DotOrOr
            | DotTilde
            | DotFatArrow
            | DotLongArrow
            | DotPipeGt
    )
}

/// A single-codepoint Unicode operator usable as an import-path name component
/// (`import ⋆`, `import A.⋆.f`). Each lexes as its own token (no leading-dot
/// fusion), so the import path threads it through verbatim like an identifier.
fn is_unicode_op_name(kind: TokKind) -> bool {
    use TokKind::*;
    matches!(
        kind,
        UniArrow
            | UniComparison
            | UniColon
            | UniPlus
            | UniTimes
            | UniPower
            | UniAssign
            | UniRadical
    )
}

/// Whether the token at `i` is the contextual `as` keyword (a plain identifier
/// whose text is `as`).
fn is_as_kw(ctx: &ParserCtx<'_>, i: usize) -> bool {
    matches!(ctx.token(i), Some(t) if t.kind == TokKind::Ident && t.text == "as")
}

/// Wrap an already-parsed call expression `lhs` in a `DO_EXPR` for the postfix
/// `do` block form (`f(x) do y … end`). `do_idx` is the `do` keyword's token
/// index (the caller has verified it sits on `lhs`'s line). The optional
/// parameters on the `do` line reuse the generic header passthrough, and the
/// body is a plain statement block closed by `end`.
pub(crate) fn parse_do_block(
    ctx: &ParserCtx<'_>,
    lhs: ExprParse,
    do_idx: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> ExprParse {
    let mut events = vec![Event::Start(SyntaxKind::DO_EXPR)];
    events.extend(lhs.events);
    // Whitespace between the call and `do`, then the `do` keyword itself.
    push_range(&mut events, lhs.end, do_idx);
    events.push(Event::Tok(do_idx));

    let mut i = parse_do_params(ctx, &mut events, do_idx + 1, diagnostics);
    i = run_block(ctx, &mut events, i, END_ONLY, diagnostics);
    i = expect_end(ctx, &mut events, i, do_idx, diagnostics);
    events.push(Event::Finish);
    ExprParse {
        start: lhs.start,
        end: i,
        events,
    }
}

/// Parse the optional argument tuple on a `do` line into a `DO_PARAMS` node.
/// JuliaSyntax parses these as a comma-separated list (`parse_comma_separated`),
/// so the list ends at the first non-comma token — anything after the last arg
/// (`f(x) do y body end` ⇒ args `y`, block `body`) falls through to the block.
/// An empty arg line (`do\n …` / `do; …`) emits no node so the projector heads a
/// bare `(tuple)`. Returns the index after the params.
fn parse_do_params(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    after_kw: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let start = ctx.skip_ws_and_block_comments(after_kw);
    push_range(events, after_kw, start);

    if header_ends(ctx, start) {
        return start;
    }

    events.push(Event::Start(SyntaxKind::DO_PARAMS));
    let mut i = match parse_expr(ctx.tokens(), start, 0, diagnostics) {
        Some(expr) => {
            events.extend(expr.events);
            expr.end
        }
        None => start,
    };
    // Continue the list only across commas; the first non-comma ends the args.
    loop {
        let next = ctx.skip_ws_and_block_comments(i);
        if ctx.token(next).map(|t| t.kind) != Some(TokKind::Comma) {
            break;
        }
        push_range(events, i, next + 1);
        let arg_start = ctx.skip_ws_and_block_comments(next + 1);
        push_range(events, next + 1, arg_start);
        match parse_expr(ctx.tokens(), arg_start, 0, diagnostics) {
            Some(expr) => {
                events.extend(expr.events);
                i = expr.end;
            }
            None => {
                i = arg_start;
                break;
            }
        }
    }
    events.push(Event::Finish);
    i
}

/// Parse a `CONDITION` node (the test of an `if`/`elseif`). The condition lives
/// on the keyword's line, so a newline ends it. Emits the trivia between the
/// keyword and the condition first. Returns the index after the condition.
fn parse_condition(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    after_kw: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let cond_start = ctx.skip_ws_and_block_comments(after_kw);
    push_range(events, after_kw, cond_start);
    match parse_expr(ctx.tokens(), cond_start, 0, diagnostics) {
        Some(cond) => {
            events.push(Event::Start(SyntaxKind::CONDITION));
            events.extend(cond.events);
            events.push(Event::Finish);
            cond.end
        }
        None => {
            // Anchor at the opening keyword (`if`/`elseif`/`while`), mirroring
            // `MissingEnd`, so the projector can reconstruct the zero-width
            // `(error)` JuliaSyntax emits in the empty condition slot via
            // `diag_count_from(keyword_start(node), …)`.
            let kw = &ctx.tokens()[after_kw - 1];
            push_diagnostic(
                diagnostics,
                DiagnosticKind::MissingCondition,
                "expected a condition",
                kw.start,
                kw.end,
            );
            cond_start
        }
    }
}

/// Parse a `struct`/`module` signature: a single type/name expression wrapped in
/// a `SIGNATURE` node. Unlike [`parse_header`], it stops right after that
/// expression rather than gobbling the rest of the line, so same-line body
/// statements (`struct A const a end`, `module A x end`) fall through to the
/// block. An empty signature (the keyword's line ends immediately) emits no node.
/// Returns the index after the signature.
fn parse_signature(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    after_kw: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let sig_start = ctx.skip_ws_and_block_comments(after_kw);
    push_range(events, after_kw, sig_start);

    if header_ends(ctx, sig_start) {
        return sig_start;
    }

    events.push(Event::Start(SyntaxKind::SIGNATURE));
    let i = if let Some(expr) = parse_name_signature_expr(ctx.tokens(), sig_start, 0, diagnostics) {
        events.extend(expr.events);
        expr.end
    } else if ctx.token(sig_start).map(|t| t.kind) == Some(TokKind::Dollar) {
        // An interpolated name (`module $A end`): a real `INTERPOLATION` node.
        let interp = parse_prefix_interpolation(ctx, sig_start, diagnostics);
        events.extend(interp.events);
        interp.end
    } else {
        sig_start
    };
    events.push(Event::Finish);
    i
}

/// Parse the header that sits on a block keyword's line, wrapping it in
/// `node_kind`. When `run_expr` is set, an expression is parsed first (so
/// `for i = 1:10` yields an assignment); any remaining tokens on the line are
/// then carried through verbatim. This keeps losslessness without committing to
/// dedicated `in`/`∈`/`<:` operators yet (those land with the operators and
/// parametric-type work; see `TODO.md`). An empty header emits no node. Returns
/// the index after the header.
fn parse_header(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    after_kw: usize,
    node_kind: SyntaxKind,
    run_expr: bool,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let header_start = ctx.skip_ws_and_block_comments(after_kw);
    push_range(events, after_kw, header_start);

    if header_ends(ctx, header_start) {
        return header_start;
    }

    events.push(Event::Start(node_kind));
    // A `for`-loop binding is a comma-separated list of `var in/∈/= iter` specs.
    // Parse it with the shared spec parser so the binding stops at the end of the
    // last iterable: a same-line body (`for i in xs y end`) then falls through to
    // the loop block rather than being swallowed into the binding. The `in`/`∈`
    // separator stays a loose token (the projector splits the spec on it).
    if node_kind == SyntaxKind::FOR_BINDING {
        let i = parse_for_specs(ctx, header_start, events, false, diagnostics);
        events.push(Event::Finish);
        return i;
    }
    // A `let` binding list is a comma-separated series of bindings, each of
    // which is its own expression (`x`, `x = 1`, `(a, b) = f()`, …). Parse each
    // as a full expression so the CST carries a proper node per binding (an
    // `ASSIGNMENT_EXPR`, a bare name, a destructuring tuple) rather than flat
    // `IDENT = expr` tokens for every binding after the first. The `,`
    // separators stay loose tokens (the projector iterates the binding nodes).
    let mut i = header_start;
    loop {
        let binding = run_expr.then(|| parse_expr(ctx.tokens(), i, 0, diagnostics));
        if let Some(Some(expr)) = binding {
            events.extend(expr.events);
            i = expr.end;
        } else if ctx.token(i).map(|t| t.kind) == Some(TokKind::Dollar) {
            // An interpolated name: build a real `INTERPOLATION` node so the
            // projector reads it as `($ A)` rather than a loose name.
            let interp = parse_prefix_interpolation(ctx, i, diagnostics);
            events.extend(interp.events);
            i = interp.end;
        }
        // A `,` (possibly preceded by horizontal whitespace or a block comment)
        // separates the next binding. Absent a comma, the binding list ends.
        let sep = ctx.skip_ws_and_block_comments(i);
        if ctx.token(sep).map(|t| t.kind) != Some(TokKind::Comma) {
            break;
        }
        push_range(events, i, sep + 1);
        i = sep + 1;
        // A trailing comma suppresses the statement-terminating newline, so the
        // next binding may begin on a later line (`let x = 1,\n y = 2 … end`).
        // Cross intervening trivia to reach it; if only a header terminator
        // follows, stop (the loop's next `parse_expr` would find nothing).
        let next = ctx.skip_trivia(i);
        if next > i && !header_ends(ctx, next) {
            push_range(events, i, next);
            i = next;
        }
    }
    events.push(Event::Finish);
    i
}

/// Whether `kind` is a closing bracket token (`)`, `]`, `}`). Used to detect a
/// stray closer where a keyword's optional value would otherwise begin.
fn is_close_delimiter_tok(kind: TokKind) -> bool {
    matches!(kind, TokKind::RParen | TokKind::RBracket | TokKind::RBrace)
}

/// Whether the keyword-line header ends at `i`: at a newline, a `;`, a line
/// comment (which runs to the end of the line, so the header is empty either
/// way — and stopping here keeps `let # c` from opening a zero-width
/// `LET_BINDINGS` that `let` alone would not; a `#= … =#` block comment can be
/// followed by a real binding, so it is not a terminator — the header parse
/// crosses it as trivia via `skip_ws_and_block_comments`), a block terminator
/// keyword (so one-liners like
/// `struct Foo end` stop correctly), a closing bracket (so a header nested in
/// brackets, e.g. a quoted `:(using Flux)`, lets the enclosing bracket close
/// rather than swallowing the closer), or end of input.
fn header_ends(ctx: &ParserCtx<'_>, i: usize) -> bool {
    match ctx.token(i).map(|t| t.kind) {
        None => true,
        Some(k) => {
            matches!(k, TokKind::Newline | TokKind::Semicolon | TokKind::Comment)
                || matches!(
                    k,
                    TokKind::EndKw
                        | TokKind::ElseifKw
                        | TokKind::ElseKw
                        | TokKind::CatchKw
                        | TokKind::FinallyKw
                )
                || is_close_delimiter_tok(k)
        }
    }
}

/// Parse a `BLOCK` of statements starting at `start`, stopping (without
/// consuming) at the first `terminators` keyword or end of input. Appends the
/// block's events. Returns the index of the terminator (or EOF).
fn run_block(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    start: usize,
    terminators: &[TokKind],
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    run_block_inner(ctx, events, start, terminators, false, false, diagnostics)
}

/// Like [`run_block`], but a *docstring* block — `begin`/`quote`, whose bodies
/// Julia parses with `parse_docstring` (`begin\n"doc" f\nend` ⇒
/// `(block (doc (string "doc") f))`). A `function`/`let`/`for`/`struct` body does
/// not take one, so it keeps the plain [`run_block`].
fn run_doc_block(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    start: usize,
    terminators: &[TokKind],
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    run_block_inner(ctx, events, start, terminators, false, true, diagnostics)
}

/// Like [`run_block`], but a module body where the contextual keyword `public`
/// opens a `PUBLIC_STMT` (parsed via [`parse_stmt`] rather than [`parse_expr`]).
fn run_module_block(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    start: usize,
    terminators: &[TokKind],
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    run_block_inner(ctx, events, start, terminators, true, true, diagnostics)
}

/// Block bodies reset expression context, including bracket `begin`/`end`
/// markers. Select the actual body driver rather than treating the fragment
/// as top-level Julia, where `public` and semicolons have different meanings.
pub(super) fn run_block_fragment(
    tokens: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    owner: SyntaxKind,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> Option<usize> {
    let ctx = tokens;
    // Any escaping clause keyword invalidates an interior fragment, even when
    // that keyword would be recovered as junk by another kind of owner.
    let terminators = &[
        TokKind::EndKw,
        TokKind::ElseifKw,
        TokKind::ElseKw,
        TokKind::CatchKw,
        TokKind::FinallyKw,
    ];
    let end = match owner {
        SyntaxKind::MODULE_DEF => run_module_block(ctx, events, 0, terminators, diagnostics),
        SyntaxKind::BEGIN_EXPR | SyntaxKind::QUOTE_EXPR | SyntaxKind::TYPEGROUP_DEF => {
            run_doc_block(ctx, events, 0, terminators, diagnostics)
        }
        SyntaxKind::IF_EXPR | SyntaxKind::ELSEIF_CLAUSE => {
            run_block(ctx, events, 0, terminators, diagnostics)
        }
        SyntaxKind::TRY_EXPR => run_block(ctx, events, 0, terminators, diagnostics),
        SyntaxKind::FUNCTION_DEF
        | SyntaxKind::MACRO_DEF
        | SyntaxKind::WHILE_EXPR
        | SyntaxKind::FOR_EXPR
        | SyntaxKind::LET_EXPR
        | SyntaxKind::STRUCT_DEF
        | SyntaxKind::DO_EXPR
        | SyntaxKind::ELSE_CLAUSE
        | SyntaxKind::CATCH_CLAUSE
        | SyntaxKind::FINALLY_CLAUSE => run_block(ctx, events, 0, terminators, diagnostics),
        _ => return None,
    };
    Some(end)
}

fn run_block_inner(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    start: usize,
    terminators: &[TokKind],
    public_context: bool,
    // Whether a docstring may attach to the *next* statement on the same line
    // (`begin\n"doc" f\nend`). Only `begin`/`quote` and module bodies take one;
    // elsewhere the glued statement is trailing junk, as it is for any other pair.
    doc_container: bool,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let tokens = ctx.tokens();
    events.push(Event::Start(SyntaxKind::BLOCK));
    let mut i = start;
    let mut parsed_any = false;
    // Whether the statement just parsed is a doc-eligible string, so a statement
    // glued to it is its documentation target rather than junk.
    let mut pending_doc = false;

    loop {
        // Trivia and `;` statement separators belong to the block. A newline or
        // `;` marks a statement boundary; a following statement with neither
        // between it and the previous one is glued trailing junk, not a new
        // statement.
        let mut saw_separator = false;
        while let Some(k) = tokens.get(i).map(|t| t.kind) {
            if k.is_trivia() || k == TokKind::Semicolon {
                if matches!(k, TokKind::Newline | TokKind::Semicolon) {
                    saw_separator = true;
                }
                events.push(Event::Tok(i));
                i += 1;
            } else {
                break;
            }
        }
        match tokens.get(i).map(|t| t.kind) {
            None => break,
            Some(k) if terminators.contains(&k) => break,
            // A foreign bracket closer belongs to the enclosing expression.
            // Leave it there so `expect_end` diagnoses only the missing `end`.
            Some(k) if is_close_delimiter_tok(k) => break,
            // A statement glued to the previous one with no `;`/newline between
            // is trailing junk: JuliaSyntax (`parse_Nary`) ends the block here and
            // leaves the remainder for the closing recovery (`expect_end`), which
            // bumps it as flat error tokens up to the closing keyword
            // (`begin x y end` ⇒ `(block x (error-t y))`).
            Some(_) if parsed_any && !saw_separator && !(doc_container && pending_doc) => break,
            Some(_) => {
                let parsed = parse_block_stmt(tokens, i, public_context, diagnostics);
                if let Some(stmt) = parsed {
                    pending_doc = stmt_is_doc_string(&stmt.events, tokens);
                    events.extend(stmt.events);
                    i = stmt.end;
                    parsed_any = true;
                } else {
                    events.push(Event::Tok(i));
                    i += 1;
                }
            }
        }
    }

    events.push(Event::Finish);
    i
}

/// Close a block form: recover any trailing junk, then consume the `end`.
///
/// This mirrors JuliaSyntax's `bump_closing_token`. There are three cases:
///
/// - The `end` is right here — consume it.
/// - A non-closer token is glued before the `end` (the block stopped at
///   separator-less junk) — bump the run as flat error tokens up to the closing
///   keyword (a byte-bearing `ERROR` node the projector renders `(error-t …)`),
///   then consume the `end` if one follows. JuliaSyntax emits *only* this marker,
///   so no missing-`end` marker is added when the run reaches EOF.
/// - Neither — the form was truncated before its `end` (EOF or a foreign closer
///   like `)`); record a zero-width `MissingEnd` diagnostic at the opening keyword
///   (no node, per the rust-analyzer model), which the projector replays as the
///   truncation `(error-t)` (`if c\n x` ⇒ `(if c (block x) (error-t))`).
fn expect_end(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    i: usize,
    open_start: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let mut i = i;
    match ctx.token(i).map(|t| t.kind) {
        Some(TokKind::EndKw) => {
            events.push(Event::Tok(i));
            i + 1
        }
        Some(k) if !is_block_junk_stopper(k) => {
            i = collect_block_junk(ctx, events, i, diagnostics);
            if ctx.token(i).map(|t| t.kind) == Some(TokKind::EndKw) {
                events.push(Event::Tok(i));
                i + 1
            } else {
                i
            }
        }
        _ => {
            let kw = &ctx.tokens()[open_start];
            push_diagnostic(
                diagnostics,
                DiagnosticKind::MissingEnd,
                "expected `end`",
                kw.start,
                kw.end,
            );
            i
        }
    }
}

/// Tokens that halt a trailing-junk recovery run: the closing keywords of every
/// block form (`end`, `else`, `elseif`, `catch`, `finally`) and the bracket
/// closers — JuliaSyntax's `is_closing_token` minus `,`/`;` (which a run
/// swallows). EOF also halts the run (the `while let` bound in
/// [`collect_block_junk`]).
fn is_block_junk_stopper(kind: TokKind) -> bool {
    matches!(
        kind,
        TokKind::EndKw
            | TokKind::ElseKw
            | TokKind::ElseifKw
            | TokKind::CatchKw
            | TokKind::FinallyKw
            | TokKind::RParen
            | TokKind::RBracket
            | TokKind::RBrace
    )
}

/// Bump a trailing-junk run — every token up to (but not including) the next
/// block/bracket closer — into one `ERROR` node, flagged with a `TrailingJunk`
/// diagnostic so the projector renders it `(error-t …)`. The caller guarantees
/// the first token is not a stopper, so the node is never zero-width.
fn collect_block_junk(
    ctx: &ParserCtx<'_>,
    events: &mut Vec<Event>,
    mut i: usize,
    diagnostics: &mut Vec<ParseDiagnostic>,
) -> usize {
    let tokens = ctx.tokens();
    let first = i;
    events.push(Event::Start(SyntaxKind::ERROR));
    while let Some(k) = tokens.get(i).map(|t| t.kind) {
        if is_block_junk_stopper(k) {
            break;
        }
        events.push(Event::Tok(i));
        i += 1;
    }
    events.push(Event::Finish);
    push_diagnostic(
        diagnostics,
        DiagnosticKind::TrailingJunk,
        "trailing tokens after statement",
        tokens[first].start,
        tokens[first].end,
    );
    i
}
