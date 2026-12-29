/// The classification of a [`ParseDiagnostic`]. The projector
/// (`src/parser/sexpr.rs`) keys off the recovery kinds to reconstruct
/// JuliaSyntax's `(error-t)`/`(error)` error shapes without dedicated CST nodes;
/// the remaining kinds document the recovery taxonomy and feed the side-channel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DiagnosticKind {
    // --- zero-width markers: no CST node; the projector splices `(error-t)` at a
    // recorded byte point (or count, for the multiplicity cases) ---
    /// A block form truncated before its `end` (`if c\n x`). Anchored at the
    /// opening keyword.
    MissingEnd,
    /// A `try` with no `catch`/`finally` handler. Anchored at the `try` keyword.
    MissingTryHandler,
    /// A string literal glued to another term (`"a"x`, `2"b"`). Anchored at the
    /// left operand's end.
    StringJuxtapose,
    /// A comma after a bare `break`/`continue`. Anchored at the keyword's end;
    /// JuliaSyntax places a zero-width `(error-t)` after the keyword expression
    /// and leaves the comma to the enclosing tuple or argument list.
    UnexpectedComma,
    /// In edition 1.13, a delimiter that closes an enclosing expression but
    /// does not terminate a bare `break` or `continue`. Anchored at the keyword's
    /// end, with a zero-width recovery marker inside the keyword expression.
    UnexpectedLoopExitDelimiter,
    /// A recovery run after a labeled `break`/`continue` reaches EOF. Anchored
    /// at EOF; JuliaSyntax appends a zero-width `(error-t)` inside the run.
    PrematureEndOfInput,
    /// Disallowed whitespace before a field-access dot (`x .y`). Anchored at the
    /// dot's end.
    DotWhitespace,
    /// Brackets or braces after a field-access dot (`f.[x]`, `f.{x}`).
    InvalidFieldAccess,
    /// An operator glued to the right of `..`, anchored at the end of `..`.
    DotDotOperator,
    /// Disallowed whitespace after `:` before a quoted symbol (`: foo`). Anchored
    /// at the `:`'s end.
    QuoteColonWhitespace,
    /// A quote-paren `:(…)` whose body can't start an expression — a closing
    /// block keyword (`:(end)`, `:(else)`, `:(catch)`) — so the quoted form is a
    /// zero-width `(error-t)` and the keyword spills to the trailing-junk driver
    /// (`:(end)` ⇒ `(quote-: (error-t)) (error-t end ✘)`). Anchored at the `(`'s
    /// end; the `(` stays a loose token child of the `QUOTE_SYM`.
    EmptyQuoteParen,
    /// A numeric/flag suffix glued after a string-macro close (`var"x"2`).
    /// Anchored at the literal's start.
    StringSuffixSpace,
    /// A string/command/`var"…"` literal with no closing delimiter. Anchored at
    /// the literal's start.
    UnterminatedLiteral,
    /// A comprehension/generator `for` glued to the preceding element
    /// (`[(x)for x in xs]`). Anchored at the `for`'s start.
    GluedFor,
    /// Disallowed whitespace before a postfix/broadcast opener (`f (a)`, `f. (x)`).
    /// Anchored at the opener's start.
    OpenerWhitespace,
    /// Disallowed whitespace before the call-form `(` of a unary-prefix operator
    /// (`+ (a,b)` → `(call + (error) a b)`). Distinct from `OpenerWhitespace`: a
    /// valid unary operator callee projects a zero-width `(error)`, not the
    /// `(error-t)` of an identifier callee. Anchored at the opener's start.
    PrefixOpenerWhitespace,
    /// An argument list with no closing delimiter (`f(a`). Anchored at the opener's
    /// start.
    UnterminatedArgList,
    /// Disallowed whitespace around a ternary `?` (`a?b`). Anchored at the `?`'s
    /// end; pushed once per missing side.
    TernaryQWhitespace,
    /// Disallowed/absent whitespace around a ternary `:` (`a ? b: c`, `a ? b c`).
    /// Anchored at the true-branch's end; pushed once per missing side.
    TernaryColonWhitespace,
    /// `else if` written on one line (`if a … else if b … end`) — JuliaSyntax
    /// recovers it as an `elseif` clause, splicing a zero-width `(error-t)` into
    /// the (missing) else position. Anchored at the opening `if` keyword.
    ElseIf,
    /// A space and `;;` separator mixed in one array (`[a b ;; c]`,
    /// `[a ;; b c]`) — JuliaSyntax establishes a row-/column-major order from the
    /// first space/`;;` separator and flags a later conflicting one, splicing a
    /// zero-width `(error-t)` after the element preceding it. Anchored at that
    /// element's end byte.
    ArraySeparatorMismatch,
    /// A misplaced `end` keyword as a non-leading space-separated array element
    /// (`a[1 end]`, `[1 2 end]`, `a[:(end)]`) — `end` is only a valid index marker
    /// as the sole/leading element, so JuliaSyntax stops the array, splices a
    /// zero-width `(error-t)` after the last real element, and bumps the `end` plus
    /// the remaining closers up as a trailing-junk run (`a[1 end]` ⇒
    /// `(typed_hcat a 1 (error-t)) (error-t end ✘)`). Anchored at the last parsed
    /// element's end byte.
    MatrixKeywordRecovery,

    // --- zero-width point driving a *wrapping* `(error …)` reconstruction: the
    // CST topology is faithful; the projector wraps the whole node from the
    // recorded diagnostic ---
    /// A `const` whose declaration is not a plain `=` assignment (`const x`,
    /// `const x += 1`, `const global x`) — JuliaSyntax wraps the `const` in
    /// `(error …)`. Anchored at the `const` keyword start.
    ConstNotAssignment,
    /// An invalid `function`/`macro` signature: either a bare name with a body or
    /// a singleton parenthesized macro call/interpolation. JuliaSyntax
    /// error-wraps the signature. Anchored at the `SIGNATURE` node's start.
    InvalidFunctionSignature,
    /// A `break`/`continue` label that is not a name (`break 1`) — JuliaSyntax
    /// wraps the operand in a recovery error (`(break (error-t 1))`). Anchored at
    /// the offending token.
    InvalidBreakLabel,
    /// A `catch` variable that is not a plain identifier (`catch e+3`,
    /// `catch e.f`, `catch f(e)`) — JuliaSyntax wraps the variable expression in
    /// `(error …)` (`(catch (error (call-i e + 3)) …)`). A bare identifier,
    /// `$`-interpolation, or `var"…"` non-standard identifier is left alone.
    /// Anchored at the catch-variable node's start.
    CatchVarNotIdentifier,
    /// An `export` item parenthesized around something other than a single symbol
    /// (`export (x::T)`, `export (x, y)`, `export ()`, `export ((x))`) —
    /// JuliaSyntax error-wraps the parenthesized expression (`(export (error
    /// (::-i x T)))`). A paren around a single identifier, operator, `var"…"`, or
    /// `$`-interpolation (`export (x)`, `export (+)`, `export ($a)`) is the valid
    /// unwrapped form and is left alone. Anchored at the parenthesized node's
    /// start.
    InvalidExportItem,
    /// A macro name that is a non-identifier bracketed expression (`@[x]`,
    /// `@{x}`) — JuliaSyntax parses the expression and error-wraps it as the macro
    /// name (`@[x] y z` ⇒ `(macrocall (error (vect x)) y z)`). Anchored at the
    /// bracketed expression's start.
    InvalidMacroName,
    /// A broadcast call `.(…)` applied to a macro name (`@M.(x)`) — invalid, since
    /// a macro cannot be broadcast. JuliaSyntax re-heads it as a macrocall wrapping
    /// the dotcall with a zero-width marker (`@M.(x)` ⇒
    /// `(macrocall (dotcall @M (error-t) x))`). Anchored at the broadcast `(` opener.
    MacroDotBroadcast,
    /// A misplaced macro sigil in a qualified macro name: the `@` sits on a
    /// non-final component with a trailing `.ident` continuation (`A.@B.x`).
    /// JuliaSyntax relocates the sigil to the final component and splices a
    /// zero-width marker (`A.@B.x` ⇒ `(macrocall (. (. A (quote B)) (error-t)
    /// (quote @x)))`). Anchored at the `@` sigil.
    MacroSigilTrailing,
    /// A leading-`@` qualified macro name whose dotted path is structurally
    /// invalid: the final component is a `$`-interpolation (`@A.$x` ⇒
    /// `(macrocall (. A (inert (error x))))`) or the path carries a second `@`
    /// sigil (`@A.B.@x` ⇒ `(macrocall (. (. A (quote B)) (quote (error-t) @x)))`).
    /// JuliaSyntax relocates the sigil to the final component, turning the
    /// excess sigil/interpolation into zero-width `(error-t)`/`(error …)`.
    /// Anchored at the leading `@` sigil.
    MacroSigilLeading,

    // --- byte-bearing recovery: the run is wrapped in a real `ERROR` node and the
    // projector renders it as `(error-t …)` (the diagnostic falls inside the node) ---
    /// A stray closing delimiter swallowing the rest of the line (`) x`).
    StrayCloser,
    /// Junk after the first statement on a separator-less line (`x y`).
    TrailingJunk,
    /// A clause after a recovery `:` in `import`/`using` (`import A, B: y`).
    ImportRecoveryColon,

    // --- byte-bearing `ERROR` nodes rendered as the plain `(error …)` (default);
    // kinds recorded for the side-channel only ---
    /// An `else` clause before any `catch` (`try x else y end`).
    ElseWithoutCatch,
    /// A binary-only operator used in prefix position (`/x`, `.*x`) —
    /// JuliaSyntax error-wraps the operator and applies it as a prefix call.
    InvalidPrefixOperator,
    /// The removed dotted transpose operator (`f.'`). JuliaSyntax retains its
    /// postfix topology but error-wraps the transpose operator.
    InvalidPostfixOperator,
    /// A syntactic operator with no value meaning used where an atom is expected
    /// (`=`, `+=`, `:=`, `&&`, `||`, `->`, `.`, `...`, `?`) — JuliaSyntax emits
    /// `(error op)`.
    LoneOperator,
    /// An `as` rename invalid in this position (`using A as B`).
    InvalidAsAlias,
    /// A quoted symbol used as a whole import path or an imported name
    /// (`using :A`, `using A: :b`). JuliaSyntax keeps the quote inside the
    /// `importpath` but error-wraps it. Dotted quoted components (`using A.:b`)
    /// remain valid. Anchored at the quote colon.
    InvalidQuotedImportName,
    /// A bracket, brace, or bare tuple begins with a comma. JuliaSyntax
    /// retains a zero-width `(error)` element before the separator. Anchored
    /// at the comma.
    EmptyListSlot,
    MissingOperand,
    MissingWhereBound,
    MissingStruct,
    MissingCondition,
    UnclosedParen,
    UnclosedComprehension,
    MissingTernaryTrue,
    MissingTernaryFalse,
    MissingTernaryColon,
    /// A `$(…)` string interpolation whose parens hold a multi-value form — a
    /// block (`$(x;y)`), tuple (`$(x,y)`), generator (`$(x for …)`), or the empty
    /// `$()` — rather than a single expression. JuliaSyntax renders the operand as
    /// `(error …)`; the projector reconstructs that shape from the CST topology.
    InvalidInterpolation,
    /// A reserved keyword used as the name in a `struct`/`module`/`function`/
    /// `macro` signature (`struct try end`, `function begin() end`) — JuliaSyntax
    /// error-wraps the keyword as the name (`(error try)`). Anchored at the
    /// keyword. The CST holds a real `ERROR` node around the keyword.
    InvalidNameKeyword,
    /// A middle/closing block keyword (`end`, `else`, `elseif`, `catch`,
    /// `finally`) appearing where a statement is expected (`@doc x\nend`,
    /// `end y z`) — JuliaSyntax wraps the keyword alone in `(error <kw>)` and
    /// bumps the rest of the line as a separate trailing-junk run. Anchored at
    /// the keyword token; the CST holds a real `ERROR` node around it.
    StrayKeyword,
    /// A range colon glued directly to a single `<` or `>` (`a :< b`, `a:>b`) —
    /// JuliaSyntax lexes the pair as one invalid operator at the colon
    /// precedence tier and heads the infix call with both tokens error-wrapped
    /// (`a :< b` ⇒ `(call-i a (error : <) b)`). Recorded as a zero-width point at
    /// the colon; the two operator tokens stay loose children of the
    /// `BINARY_EXPR`.
    InvalidGluedOperator,
    /// An incomplete ternary whose missing `:`/false-branch is terminated by a
    /// closing block keyword (`end`/`elseif`/`else`/`catch`/`finally`) — `x ? true
    /// end`, `x ? true : elseif …`. JuliaSyntax re-heads the recovered node from
    /// `?` to `if`, splicing one zero-width `(error-t)` per missing piece (no
    /// colon ⇒ two markers `(if x true (error-t) (error-t))`; colon present but
    /// false missing ⇒ one `(if x true (error-t))`). Recorded as a zero-width
    /// point at the `?`'s end, pushed once per trailing marker; the projector
    /// keys head and marker count off the multiplicity.
    IncompleteTernaryIf,
    /// A decimal floating-point literal whose value exceeds its `Float64` or
    /// `Float32` range. Julia rejects the literal and projects it as
    /// `(ErrorNumericOverflow)`. Anchored to the complete `LITERAL`, including
    /// a folded leading sign.
    NumericOverflow,
    /// Syntax unavailable in the selected edition. Anchored to the operator.
    UnsupportedEdition,
    /// A recovered `typegroup` block in edition 1.13. Anchored to its keyword.
    UnsupportedTypegroup,
}

/// How many ordered diagnostic streams a [`parse`](crate::parser::parse)
/// emits: the drive-loop/`parse_stmt` stream, then one per post-build flag
/// pass. See [`DiagnosticKind::stream`].
pub(super) const DIAGNOSTIC_STREAMS: usize = 7;

impl DiagnosticKind {
    /// Which of [`parse`](crate::parser::parse)'s ordered diagnostic streams
    /// pushes this kind: `0` for the drive loop and `parse_stmt`, then one per
    /// post-build flag pass in the order `core::parse` runs them. A parse's
    /// diagnostics vector is those streams concatenated in this order.
    ///
    /// The incremental reparse splices diagnostics stream by stream
    /// (`crate::parser::reparse`), so a kind filed under the wrong stream
    /// silently mis-orders the spliced vector. The match is deliberately
    /// exhaustive: adding a variant must be a compile error here, not a bug the
    /// oracle happens to catch.
    pub(super) fn stream(self) -> usize {
        use DiagnosticKind::*;
        match self {
            // The five post-build flag passes, in `core::parse` order.
            ConstNotAssignment => 1,
            InvalidFunctionSignature => 2,
            CatchVarNotIdentifier => 3,
            InvalidExportItem => 4,
            NumericOverflow => 5,
            UnsupportedEdition => 6,

            // Everything else is pushed as the drive loop walks the token
            // stream, so it is already in document order.
            MissingEnd
            | UnsupportedTypegroup
            | MissingTryHandler
            | StringJuxtapose
            | UnexpectedComma
            | UnexpectedLoopExitDelimiter
            | PrematureEndOfInput
            | DotWhitespace
            | InvalidFieldAccess
            | DotDotOperator
            | QuoteColonWhitespace
            | EmptyQuoteParen
            | StringSuffixSpace
            | UnterminatedLiteral
            | GluedFor
            | OpenerWhitespace
            | PrefixOpenerWhitespace
            | UnterminatedArgList
            | TernaryQWhitespace
            | TernaryColonWhitespace
            | ElseIf
            | ArraySeparatorMismatch
            | MatrixKeywordRecovery
            | InvalidBreakLabel
            | InvalidMacroName
            | MacroDotBroadcast
            | MacroSigilTrailing
            | MacroSigilLeading
            | StrayCloser
            | TrailingJunk
            | ImportRecoveryColon
            | ElseWithoutCatch
            | InvalidPrefixOperator
            | InvalidPostfixOperator
            | LoneOperator
            | InvalidAsAlias
            | InvalidQuotedImportName
            | EmptyListSlot
            | MissingOperand
            | MissingWhereBound
            | MissingStruct
            | MissingCondition
            | UnclosedParen
            | UnclosedComprehension
            | MissingTernaryTrue
            | MissingTernaryFalse
            | MissingTernaryColon
            | InvalidInterpolation
            | InvalidNameKeyword
            | StrayKeyword
            | InvalidGluedOperator
            | IncompleteTernaryIf => 0,
        }
    }
}

/// A parse-time message anchored to a half-open UTF-8 byte range in the source.
/// Recovery categories are internal to the parser.
///
/// ```compile_fail
/// use fatou_parser::parser::parse;
///
/// let parsed = parse("if true\n");
/// let _ = parsed.diagnostics[0].kind;
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseDiagnostic {
    pub(super) kind: DiagnosticKind,
    /// The human-readable diagnostic message.
    pub message: String,
    /// The inclusive start byte offset.
    pub start: usize,
    /// The exclusive end byte offset.
    pub end: usize,
}

pub(super) fn push_diagnostic(
    diagnostics: &mut Vec<ParseDiagnostic>,
    kind: DiagnosticKind,
    message: &str,
    start: usize,
    end: usize,
) {
    diagnostics.push(ParseDiagnostic {
        kind,
        message: message.to_string(),
        start,
        end,
    });
}
