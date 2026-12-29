//! The CST walk that populates a [`SemanticModel`].
//!
//! Two phases per scope, mirroring Julia's hoisting rule (any assignment in a
//! scope makes the name local to the *whole* scope, regardless of textual
//! position): `declare` shallowly scans a scope's extent — stopping at nested
//! scope boundaries — and introduces bindings; `walk` then records reads and
//! writes, descending into nested scopes, each of which runs its own declare
//! phase first. Reads therefore always resolve against fully populated
//! enclosing scopes, which makes forward closure captures come out right.

use std::collections::HashSet;

use rowan::TextRange;
use smol_str::SmolStr;

use crate::ast::{
    AstNode, AstToken, DocAttachment, DocAttachmentKind, Expr, HasArgList, MacroCall, Name, body_of,
};
use crate::parser::{is_ident_continue, is_ident_start};
use crate::syntax::{SyntaxKind, SyntaxNode, SyntaxToken};

use super::binding::{Binding, BindingId, BindingKind};
use super::control::{ControlBody, ControlMacro, control_macro};
use super::import::{
    ExportEntry, ImportItem, LoadKind, ModuleLoad, ModulePath, QualifiedRead, Visibility,
};
use super::scope::{Scope, ScopeId, ScopeKind};
use super::signature::{
    annotation_parts, has_call_core, infix_def_operator, peel_signature, type_name_of,
};
use super::{Access, IdentRef, SemanticDoc, SemanticModel};

pub(crate) fn build(root: &SyntaxNode) -> SemanticModel {
    let mut builder = Builder {
        model: SemanticModel::default(),
        global_decls: Vec::new(),
        pending_macros: Vec::new(),
        testsets: HashSet::new(),
    };
    let file = builder.push_scope(ScopeKind::File, None, root.text_range());
    builder.declare_in(root, file);
    builder.walk_children(root, file);
    builder
        .model
        .idents
        .sort_by_key(|ident| (ident.range.start(), ident.range.end()));
    builder
        .model
        .module_loads
        .sort_by_key(|load| load.range.start());
    builder.model
}

/// Nodes that open a scope of their own (or are opaque, like quotes): the
/// declare phase does not look inside them, and the walk phase gives each a
/// dedicated handler as coverage grows.
fn creates_scope(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::FUNCTION_DEF
            | SyntaxKind::MACRO_DEF
            | SyntaxKind::ARROW_EXPR
            | SyntaxKind::DO_EXPR
            | SyntaxKind::LET_EXPR
            | SyntaxKind::FOR_EXPR
            | SyntaxKind::WHILE_EXPR
            | SyntaxKind::TRY_EXPR
            | SyntaxKind::COMPREHENSION
            | SyntaxKind::BRACES_COMPREHENSION
            | SyntaxKind::TYPED_COMPREHENSION
            | SyntaxKind::GENERATOR
            | SyntaxKind::STRUCT_DEF
            | SyntaxKind::ABSTRACT_DEF
            | SyntaxKind::PRIMITIVE_DEF
            | SyntaxKind::MODULE_DEF
            | SyntaxKind::QUOTE_EXPR
            | SyntaxKind::QUOTE_SYM
    )
}

/// If `stmt` (a `struct` body statement) is a field declaration, return the
/// field's `NAME` pattern and the extra nodes to walk as reads (the field type
/// and any default value). Recognizes the plain `x`, annotated `x::T`,
/// defaulted `x = v` / `x::T = v` (as written inside `@kwdef`), and
/// `const`-wrapped field forms. Returns `None` for anything else — notably inner
/// constructors, whose left-hand side is a `CALL_EXPR`/`WHERE_EXPR`, not a bare
/// name — so they keep declaring and walking as ordinary definitions.
fn struct_field_form(stmt: &SyntaxNode) -> Option<(SyntaxNode, Vec<SyntaxNode>)> {
    match stmt.kind() {
        SyntaxKind::NAME => Some((stmt.clone(), Vec::new())),
        SyntaxKind::TYPE_ANNOTATION => match annotation_parts(stmt) {
            (Some(pattern), types) if pattern.kind() == SyntaxKind::NAME => Some((pattern, types)),
            _ => None,
        },
        SyntaxKind::ASSIGNMENT_EXPR => {
            let mut children = stmt.children();
            let lhs = children.next()?;
            let defaults: Vec<SyntaxNode> = children.collect();
            let (pattern, mut extras) = match lhs.kind() {
                SyntaxKind::NAME => (Some(lhs.clone()), Vec::new()),
                SyntaxKind::TYPE_ANNOTATION => annotation_parts(&lhs),
                _ => (None, Vec::new()),
            };
            match pattern {
                Some(pattern) if pattern.kind() == SyntaxKind::NAME => {
                    extras.extend(defaults);
                    Some((pattern, extras))
                }
                _ => None,
            }
        }
        SyntaxKind::CONST_STMT => stmt
            .children()
            .next()
            .and_then(|inner| struct_field_form(&inner)),
        _ => None,
    }
}

/// A `name = value` argument directly under a `MACRO_CALL` is a keyword
/// argument (`@warn msg key=val`, `@test x rtol=eps(T)`), not an assignment that
/// binds `key` in the surrounding scope.
fn is_macro_kwarg(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::ASSIGNMENT_EXPR
        && assign_op(node) == AssignOp::Plain
        && node
            .children()
            .next()
            .is_some_and(|lhs| lhs.kind() == SyntaxKind::NAME)
}

/// Parenthesized statement blocks reuse the argument-list CST shape. Their
/// `KEYWORD_ARG`s are assignments, including those after the first semicolon.
fn is_block_assignment(node: &SyntaxNode) -> bool {
    node.parent().is_some_and(|parent| {
        parent.kind() == SyntaxKind::PAREN_BLOCK
            || (parent.kind() == SyntaxKind::PARAMETERS
                && parent
                    .parent()
                    .is_some_and(|outer| outer.kind() == SyntaxKind::PAREN_BLOCK))
    })
}

/// Split the forms for which Test provides a static scope contract. The
/// headers execute outside a begin/call payload's implicit `let` scope.
fn testset_arguments(call: &MacroCall) -> Option<(Vec<Expr>, Expr)> {
    let mut args: Vec<_> = if let Some(list) = call.arg_list() {
        list.args().filter_map(|arg| arg.expr()).collect()
    } else {
        call.syntax().children().filter_map(Expr::cast).collect()
    };
    let body = args.pop()?;
    matches!(
        body,
        Expr::BeginExpr(_) | Expr::CallExpr(_) | Expr::ForExpr(_) | Expr::LetExpr(_)
    )
    .then_some((args, body))
}

fn is_augmented_assign(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::PLUS_EQ
            | SyntaxKind::MINUS_EQ
            | SyntaxKind::STAR_EQ
            | SyntaxKind::SLASH_EQ
            | SyntaxKind::BACKSLASH_EQ
            | SyntaxKind::SLASH_SLASH_EQ
            | SyntaxKind::CARET_EQ
            | SyntaxKind::PERCENT_EQ
            | SyntaxKind::PLUS_PERCENT_EQ
            | SyntaxKind::MINUS_PERCENT_EQ
            | SyntaxKind::STAR_PERCENT_EQ
            | SyntaxKind::PIPE_EQ
            | SyntaxKind::DOLLAR_EQ
            | SyntaxKind::AMP_EQ
            | SyntaxKind::SHL_EQ
            | SyntaxKind::SHR_EQ
            | SyntaxKind::USHR_EQ
            | SyntaxKind::DIV_EQ
            | SyntaxKind::XOR_EQ
    )
}

/// Broadcast assignment (`.=`, `.+=`, ...) mutates elements in place: the
/// target is an ordinary read, never a binding.
fn is_broadcast_assign(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::DOT_EQ
            | SyntaxKind::DOT_PLUS_EQ
            | SyntaxKind::DOT_MINUS_EQ
            | SyntaxKind::DOT_STAR_EQ
            | SyntaxKind::DOT_PLUS_PERCENT_EQ
            | SyntaxKind::DOT_MINUS_PERCENT_EQ
            | SyntaxKind::DOT_STAR_PERCENT_EQ
            | SyntaxKind::DOT_SLASH_EQ
            | SyntaxKind::DOT_BACKSLASH_EQ
            | SyntaxKind::DOT_SLASH_SLASH_EQ
            | SyntaxKind::DOT_CARET_EQ
            | SyntaxKind::DOT_PERCENT_EQ
            | SyntaxKind::DOT_SHL_EQ
            | SyntaxKind::DOT_SHR_EQ
            | SyntaxKind::DOT_USHR_EQ
            | SyntaxKind::DOT_DIV_EQ
            | SyntaxKind::DOT_XOR_EQ
    )
}

/// The assignment operator of an `ASSIGNMENT_EXPR`, classified.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum AssignOp {
    Plain,
    Augmented,
    Broadcast,
}

pub(super) fn assign_op(node: &SyntaxNode) -> AssignOp {
    for element in node.children_with_tokens() {
        if let Some(token) = element.into_token() {
            let kind = token.kind();
            if is_augmented_assign(kind) {
                return AssignOp::Augmented;
            }
            if is_broadcast_assign(kind) {
                return AssignOp::Broadcast;
            }
            if matches!(
                kind,
                SyntaxKind::EQ | SyntaxKind::UNICODE_ASSIGN_OP | SyntaxKind::COLON_EQ
            ) {
                return AssignOp::Plain;
            }
        }
    }
    AssignOp::Plain
}

/// `a.b` field access: a `BINARY_EXPR` whose operator is a plain `.`. Only
/// the leftmost operand is a variable read; the field name is data.
fn is_field_access(node: &SyntaxNode) -> bool {
    node.kind() == SyntaxKind::BINARY_EXPR
        && node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .any(|t| t.kind() == SyntaxKind::DOT)
}

/// The identifier token of a `NAME` node, via the shared [`Name::ident`] typed
/// accessor.
pub(super) fn name_ident(node: &SyntaxNode) -> Option<SyntaxToken> {
    Name::cast(node.clone())?
        .ident()
        .map(|ident| ident.syntax().clone())
}

/// The first binding name inside a declaration target. Julia attaches one
/// docstring on `const a, b = ...` to `a`, not to every name in the pattern.
fn first_name_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    if node.kind() == SyntaxKind::NAME {
        return name_ident(node);
    }
    node.children().find_map(|child| first_name_token(&child))
}

/// The byte offset ending the identifier that begins at `start` in `text`.
/// The caller guarantees `text[start..]` opens with an identifier-start char.
fn ident_end(text: &str, start: usize) -> usize {
    text[start..]
        .char_indices()
        .find(|&(off, c)| off != 0 && !is_ident_continue(c))
        .map_or(text.len(), |(off, _)| start + off)
}

/// The token naming a function/macro definition's signature `core`: the `NAME`
/// callee of a `CALL_EXPR`, or — for an operator-named definition like
/// `+(x, y)`, whose callee is a leading operator token — that operator token.
/// A bare `NAME` core (`function f end`) names itself.
fn signature_name_token(core: &SyntaxNode) -> Option<SyntaxToken> {
    match core.kind() {
        SyntaxKind::CALL_EXPR => match core.children().next() {
            Some(name) if name.kind() == SyntaxKind::NAME => name_ident(&name),
            Some(arg_list) if arg_list.kind() == SyntaxKind::ARG_LIST => core
                .children_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| {
                    !matches!(
                        t.kind(),
                        SyntaxKind::WHITESPACE
                            | SyntaxKind::NEWLINE
                            | SyntaxKind::COMMENT
                            | SyntaxKind::BLOCK_COMMENT
                    )
                }),
            // Parenthesized operator target: `(==)(a, b) = ...`. The operator
            // is a direct token inside the paren or wrapped in an
            // `OPERATOR_ATOM` (mirrors `paren_operator` in `ast::nodes`).
            Some(paren) if paren.kind() == SyntaxKind::PAREN_EXPR => paren
                .descendants_with_tokens()
                .filter_map(|e| e.into_token())
                .find(|t| t.kind().is_operator()),
            _ => None,
        },
        SyntaxKind::NAME => name_ident(core),
        _ => None,
    }
}

/// One `using`/`import` clause (an `IMPORT_PATH`, or the path inside an
/// `IMPORT_ALIAS`), extracted from the raw token stream the parser leaves in
/// the tree. Mirrors the sexpr projector's reading of the same shape. Shared
/// (via [`collect_import_clauses`]) with the harvester, which reads the same
/// clauses to record a module's `using`/`import` surface.
pub(crate) struct ImportClause {
    leading_dots: u32,
    components: Vec<(SmolStr, TextRange)>,
    alias: Option<(SmolStr, TextRange)>,
    range: TextRange,
    /// The clause ends in an interpolation (`import $A`, `import A.$B`), so
    /// the name it binds is unknowable.
    unbindable: bool,
    interpolated: bool,
}

impl ImportClause {
    /// The name this clause binds (the alias, else the last component), or
    /// `None` when interpolation makes it unknowable.
    pub(crate) fn binding_name(&self) -> Option<(&SmolStr, TextRange)> {
        if let Some((name, range)) = &self.alias {
            return Some((name, *range));
        }
        if self.unbindable {
            return None;
        }
        self.components.last().map(|(name, range)| (name, *range))
    }

    /// The range of the clause's first component — the name Julia's loader
    /// resolves in the environment. `None` when interpolation left the clause
    /// with no leading component (`using $M`).
    pub(crate) fn root_range(&self) -> Option<TextRange> {
        self.components.first().map(|(_, range)| *range)
    }

    pub(crate) fn path(&self) -> ModulePath {
        ModulePath {
            leading_dots: self.leading_dots,
            interpolated: self.interpolated,
            components: self
                .components
                .iter()
                .map(|(name, _)| name.clone())
                .collect(),
        }
    }

    /// The clause as an explicit import item (`using X: a as b`).
    fn as_item(&self) -> Option<ImportItem> {
        if self.unbindable || self.components.is_empty() {
            return None;
        }
        Some(ImportItem {
            name: self.components.last().unwrap().0.clone(),
            alias: self.alias.as_ref().map(|(name, _)| name.clone()),
            range: self.range,
        })
    }
}

/// Read the dot-separated components out of an `IMPORT_PATH` node's tokens:
/// leading `.`/`..`/`...` count as relative dots, `IDENT` and operator
/// tokens are components (fused dotted operators like `.==` contribute a
/// relative dot when leading), quoted operators (`A.:+`, `A.(:+)`) unwrap to
/// the quoted symbol, macro names keep their `@`, and interpolations mark
/// the clause unbindable.
fn import_path_parts(path: &SyntaxNode, clause: &mut ImportClause) {
    let mut seen_name = false;
    let component = |clause: &mut ImportClause, text: &str, range: TextRange| {
        clause.components.push((SmolStr::new(text), range));
        clause.unbindable = false;
    };
    for element in path.children_with_tokens() {
        match element {
            rowan::NodeOrToken::Token(t) => match t.kind() {
                SyntaxKind::DOT if !seen_name => clause.leading_dots += 1,
                SyntaxKind::DOT_DOT if !seen_name => clause.leading_dots += 2,
                SyntaxKind::DOT_DOT_DOT if !seen_name => clause.leading_dots += 3,
                SyntaxKind::IDENT => {
                    component(clause, t.text(), t.text_range());
                    seen_name = true;
                }
                // After a name, `...` is a separator dot fused with the `..`
                // range operator as a component (`import A...`).
                SyntaxKind::DOT_DOT_DOT => component(clause, "..", t.text_range()),
                SyntaxKind::DOT | SyntaxKind::DOT_DOT | SyntaxKind::COLON => {}
                k if k.is_operator() => {
                    // A fused dotted operator's leading dot is a relative
                    // dot before any name (`import .==`), a separator after.
                    if !seen_name && t.text().starts_with('.') {
                        clause.leading_dots += 1;
                    }
                    component(clause, t.text().trim_start_matches('.'), t.text_range());
                    seen_name = true;
                }
                _ => {}
            },
            rowan::NodeOrToken::Node(n) => match n.kind() {
                SyntaxKind::NAME => {
                    if let Some(t) = name_ident(&n) {
                        component(clause, t.text(), t.text_range());
                    }
                    seen_name = true;
                }
                // `A.:+` and `A.(:+)`: the component is the quoted symbol.
                SyntaxKind::QUOTE_SYM | SyntaxKind::PAREN_EXPR => {
                    if let Some(t) = quoted_symbol_token(&n) {
                        component(clause, t.text(), t.text_range());
                    }
                    seen_name = true;
                }
                SyntaxKind::MACRO_NAME => {
                    if let Some(t) = macro_name_ident(&n) {
                        component(clause, &format!("@{}", t.text()), n.text_range());
                    }
                    seen_name = true;
                }
                SyntaxKind::INTERPOLATION => {
                    clause.unbindable = true;
                    clause.interpolated = true;
                    seen_name = true;
                }
                _ => {}
            },
        }
    }
}

/// The symbol token inside a quoted-operator path component (`:+`, `:(+)`,
/// `:(foo)`): the first identifier or operator token after the quote colon.
fn quoted_symbol_token(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.descendants_with_tokens()
        .filter_map(|e| e.into_token())
        .find(|t| {
            t.kind() == SyntaxKind::IDENT
                || (t.kind().is_operator() && t.kind() != SyntaxKind::COLON)
        })
}

/// The final identifier token of a `MACRO_NAME` (the name after the `@`).
fn macro_name_ident(node: &SyntaxNode) -> Option<SyntaxToken> {
    node.children_with_tokens()
        .filter_map(|e| e.into_token())
        .filter(|t| t.kind() == SyntaxKind::IDENT)
        .last()
}

/// Split a `USING_STMT`/`IMPORT_STMT` into the clauses before an optional
/// colon (the comma-form paths, or the item list's single base path) and the
/// item clauses after it. ERROR-wrapped clauses (invalid `as` positions) are
/// skipped. A statement-level `$` (the parser leaves `import A.$B` partly
/// outside the path node) poisons the preceding clause.
pub(crate) fn collect_import_clauses(
    stmt: &SyntaxNode,
) -> (Vec<ImportClause>, Option<Vec<ImportClause>>) {
    let mut before: Vec<ImportClause> = Vec::new();
    let mut after: Option<Vec<ImportClause>> = None;
    for element in stmt.children_with_tokens() {
        match element {
            rowan::NodeOrToken::Token(t) => match t.kind() {
                SyntaxKind::COLON => after = Some(Vec::new()),
                SyntaxKind::DOLLAR => {
                    if let Some(clause) = after.as_mut().unwrap_or(&mut before).last_mut() {
                        clause.unbindable = true;
                        clause.interpolated = true;
                    }
                }
                _ => {}
            },
            rowan::NodeOrToken::Node(n)
                if matches!(n.kind(), SyntaxKind::IMPORT_PATH | SyntaxKind::IMPORT_ALIAS) =>
            {
                let mut clause = ImportClause {
                    leading_dots: 0,
                    components: Vec::new(),
                    alias: None,
                    range: n.text_range(),
                    unbindable: false,
                    interpolated: false,
                };
                let path = if n.kind() == SyntaxKind::IMPORT_ALIAS {
                    // `IMPORT_PATH … as alias`: the alias is the last bare
                    // identifier token (the path's own names are nested), or
                    // the direct macro-name child for `@x as @y`.
                    clause.alias = n
                        .children()
                        .find(|child| child.kind() == SyntaxKind::MACRO_NAME)
                        .and_then(|name| {
                            macro_name_ident(&name).map(|token| {
                                (
                                    SmolStr::new(format!("@{}", token.text())),
                                    name.text_range(),
                                )
                            })
                        })
                        .or_else(|| {
                            n.children_with_tokens()
                                .filter_map(|e| e.into_token())
                                .filter(|t| t.kind() == SyntaxKind::IDENT && t.text() != "as")
                                .last()
                                .map(|t| (SmolStr::new(t.text()), t.text_range()))
                        });
                    n.children().find(|c| c.kind() == SyntaxKind::IMPORT_PATH)
                } else {
                    Some(n.clone())
                };
                if let Some(path) = path {
                    import_path_parts(&path, &mut clause);
                }
                after.as_mut().unwrap_or(&mut before).push(clause);
            }
            _ => {}
        }
    }
    (before, after)
}

/// Flatten a pure dotted-name chain (`a.b.c`) into its components plus the
/// root `NAME` node; `None` when any part is not a plain name (`f(x).y`).
fn qualified_name_chain(node: &SyntaxNode) -> Option<(Vec<SmolStr>, SyntaxNode)> {
    let mut reversed: Vec<SmolStr> = Vec::new();
    let mut cursor = node.clone();
    loop {
        let mut children = cursor.children();
        let lhs = children.next()?;
        let rhs = children.next()?;
        let field = name_ident(&rhs).filter(|_| rhs.kind() == SyntaxKind::NAME)?;
        reversed.push(SmolStr::new(field.text()));
        match lhs.kind() {
            SyntaxKind::NAME => {
                reversed.push(SmolStr::new(name_ident(&lhs)?.text()));
                reversed.reverse();
                return Some((reversed, lhs));
            }
            SyntaxKind::BINARY_EXPR if is_field_access(&lhs) => cursor = lhs,
            _ => return None,
        }
    }
}

/// Where an assignment to a name lands.
enum AssignSlot {
    Existing(BindingId),
    NewIn(ScopeId, BindingKind),
}

/// Which declaration statement a name comes from.
#[derive(Clone, Copy, PartialEq, Eq)]
enum DeclKind {
    Local,
    Global,
    Const,
}

struct Builder {
    model: SemanticModel,
    /// Names declared `global` per scope (builder-transient, parallel to
    /// `model.scopes`).
    global_decls: Vec<Vec<SmolStr>>,
    /// Potential macro contracts wait until ordinary declarations have been
    /// hoisted, so later bindings can mask built-in or Test macros.
    pending_macros: Vec<(MacroCall, ScopeId)>,
    /// Keep declaration and read traversal on the same scope contract.
    testsets: HashSet<TextRange>,
}

impl Builder {
    fn push_scope(
        &mut self,
        kind: ScopeKind,
        parent: Option<ScopeId>,
        range: TextRange,
    ) -> ScopeId {
        let id = ScopeId(self.model.scopes.len() as u32);
        self.model.scopes.push(Scope {
            kind,
            parent,
            range,
            bindings: Vec::new(),
            module_name: None,
        });
        self.global_decls.push(Vec::new());
        id
    }

    fn push_binding(
        &mut self,
        name: &str,
        kind: BindingKind,
        scope: ScopeId,
        def_range: TextRange,
    ) -> BindingId {
        let id = BindingId(self.model.bindings.len() as u32);
        self.model.bindings.push(Binding {
            name: SmolStr::new(name),
            kind,
            scope,
            def_range,
            read: false,
        });
        self.model.scopes[scope.0 as usize].bindings.push(id);
        id
    }

    fn push_ident(
        &mut self,
        name: &str,
        range: TextRange,
        scope: ScopeId,
        access: Access,
        is_macro: bool,
        binding: Option<BindingId>,
    ) {
        self.model.idents.push(IdentRef {
            name: SmolStr::new(name),
            range,
            scope,
            access,
            is_macro,
            binding,
        });
    }

    fn scope(&self, id: ScopeId) -> &Scope {
        &self.model.scopes[id.0 as usize]
    }

    fn find_in_scope(&self, scope: ScopeId, name: &str) -> Option<BindingId> {
        self.scope(scope)
            .bindings
            .iter()
            .rev()
            .copied()
            .find(|&b| self.model.bindings[b.0 as usize].name == name)
    }

    /// The innermost global scope enclosing (or equal to) `scope`.
    fn innermost_global(&self, scope: ScopeId) -> ScopeId {
        let mut cursor = scope;
        loop {
            let s = self.scope(cursor);
            if s.kind.is_global() {
                return cursor;
            }
            cursor = s.parent.expect("local scope chains end at a global scope");
        }
    }

    /// Julia's assignment-target rule. A `global` declaration up the local
    /// chain routes to the innermost global scope; an existing local
    /// anywhere up the local chain (closures included) is the target;
    /// otherwise the assignment introduces a binding in its own scope —
    /// local in a local scope, global in a global one.
    fn resolve_assign(&self, name: &str, scope: ScopeId) -> AssignSlot {
        if self.scope(scope).kind.is_global() {
            return match self.find_in_scope(scope, name) {
                Some(b) => AssignSlot::Existing(b),
                None => AssignSlot::NewIn(scope, BindingKind::Global),
            };
        }
        let mut cursor = scope;
        loop {
            let s = self.scope(cursor);
            if s.kind.is_global() {
                break;
            }
            if self.global_decls[cursor.0 as usize]
                .iter()
                .any(|n| n == name)
            {
                let global = self.innermost_global(cursor);
                return match self.find_in_scope(global, name) {
                    Some(b) => AssignSlot::Existing(b),
                    None => AssignSlot::NewIn(global, BindingKind::Global),
                };
            }
            if let Some(b) = self.find_in_scope(cursor, name) {
                return AssignSlot::Existing(b);
            }
            match s.parent {
                Some(parent) => cursor = parent,
                None => break,
            }
        }
        AssignSlot::NewIn(scope, BindingKind::Local)
    }

    /// Resolve a read up the scope chain; the first global scope is checked
    /// and then terminates the search (module bodies do not see enclosing
    /// globals).
    fn resolve_read(&self, name: &str, scope: ScopeId) -> Option<BindingId> {
        self.model.resolve_name(name, scope, false)
    }

    /// Resolve a `@name` read: the macro namespace sees `macro` definitions
    /// and imported macros (whose bindings keep the `@` sigil in the name).
    fn resolve_macro_read(&self, name: &str, scope: ScopeId) -> Option<BindingId> {
        self.model.resolve_name(name, scope, true)
    }

    /// Record the macro read implied by a non-standard string/command literal.
    ///
    /// `p"..."` desugars to `@p_str` and `` p`...` `` to `@p_cmd`, where `p` is
    /// the `STRING_PREFIX` token. A plain literal has no prefix and is skipped.
    /// Only an explicitly imported or locally defined macro is recorded (so an
    /// otherwise-unused `using M: @p_str` counts as used); an unprefixed or
    /// Base string macro (`r"..."`) resolves to nothing and is left untouched,
    /// exactly as before, so no spurious macro read reaches `undefined-name`.
    fn record_string_macro_read(&mut self, node: &SyntaxNode, scope: ScopeId, suffix: &str) {
        let Some(prefix) = node.children_with_tokens().find_map(|e| {
            e.into_token()
                .filter(|t| t.kind() == SyntaxKind::STRING_PREFIX)
        }) else {
            return;
        };
        let name = format!("{}{}", prefix.text(), suffix);
        self.model
            .potential_import_reads
            .push((scope, format!("@{name}").into()));
        if let Some(b) = self.resolve_macro_read(&name, scope) {
            self.model.bindings[b.0 as usize].read = true;
            self.push_ident(
                &name,
                prefix.text_range(),
                scope,
                Access::Read,
                true,
                Some(b),
            );
        }
    }

    /// Count `$name` interpolations in a *prefixed* string or command literal
    /// as reads. A non-standard literal (`js"..."`, custom `foo"..."`) receives
    /// its body verbatim: the lexer never splits `$name` into an INTERPOLATION
    /// node, so `walk_children` cannot see the interpolated identifiers. Many
    /// such macros nonetheless interpolate at expansion time (`@js_str`, GLSL
    /// shader strings, ...), and we cannot know a given macro's semantics, so we
    /// conservatively treat every `$name` (and identifiers inside `$(...)`) in
    /// the raw body as a read. This only ever suppresses an unused-binding
    /// warning; it never introduces one. Unprefixed literals get proper
    /// INTERPOLATION nodes from the parser and are skipped here.
    fn record_raw_interpolations(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let prefixed = node
            .children_with_tokens()
            .any(|e| e.kind() == SyntaxKind::STRING_PREFIX)
            || node.prev_sibling().is_some_and(|name| {
                name.kind() == SyntaxKind::MACRO_NAME
                    && name
                        .children_with_tokens()
                        .any(|e| e.kind() == SyntaxKind::STRING_PREFIX)
            });
        if !prefixed {
            return;
        }
        for token in node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind() == SyntaxKind::STRING_CONTENT)
        {
            self.scan_raw_interpolations(&token, scope);
        }
    }

    /// Scan one raw `STRING_CONTENT` token for `$name` / `$(...)` interpolations,
    /// marking each interpolated identifier as a read. A field access `a.b`
    /// inside `$(...)` marks `a` but not `b`.
    fn scan_raw_interpolations(&mut self, token: &SyntaxToken, scope: ScopeId) {
        let text = token.text();
        let base = u32::from(token.text_range().start());
        let mut idx = 0;
        while let Some(dollar) = text[idx..].find('$') {
            let after = idx + dollar + 1;
            match text[after..].chars().next() {
                Some('(') => idx = self.scan_paren_interpolation(text, base, after, scope),
                Some(c) if is_ident_start(c) => {
                    let end = ident_end(text, after);
                    self.record_raw_read(&text[after..end], base, after, end, scope);
                    idx = end;
                }
                _ => idx = after,
            }
        }
    }

    /// Scan a `$(...)` interpolation body starting at the `(` at `open`,
    /// marking every identifier (except one directly after a `.`) as a read.
    /// Returns the byte offset just past the matching `)`, or the string end.
    fn scan_paren_interpolation(
        &mut self,
        text: &str,
        base: u32,
        open: usize,
        scope: ScopeId,
    ) -> usize {
        let mut depth = 0u32;
        let mut prev_dot = false;
        let mut pos = open;
        while let Some(c) = text[pos..].chars().next() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        return pos + 1;
                    }
                }
                _ if is_ident_start(c) => {
                    let end = ident_end(text, pos);
                    if !prev_dot {
                        self.record_raw_read(&text[pos..end], base, pos, end, scope);
                    }
                    prev_dot = false;
                    pos = end;
                    continue;
                }
                _ => {}
            }
            prev_dot = c == '.';
            pos += c.len_utf8();
        }
        pos
    }

    /// Mark `name` (spanning bytes `start..end` within a token at absolute
    /// offset `base`) as reading whatever binding it resolves to.
    fn record_raw_read(&mut self, name: &str, base: u32, start: usize, end: usize, scope: ScopeId) {
        if name == "_" {
            return;
        }
        if let Some(b) = self.resolve_read(name, scope) {
            self.model.bindings[b.0 as usize].read = true;
            let range = TextRange::new((base + start as u32).into(), (base + end as u32).into());
            self.push_ident(name, range, scope, Access::Read, false, Some(b));
        }
    }

    // --- declare phase -----------------------------------------------------

    /// Introduce the bindings assigned anywhere in `scope`'s own extent,
    /// without descending into nested scopes.
    fn declare_in(&mut self, node: &SyntaxNode, scope: ScopeId) {
        self.declare_children(node, scope);
        self.finish_macro_declarations();
    }

    fn declare_expression(&mut self, node: &SyntaxNode, scope: ScopeId) {
        self.declare_node(node, scope);
        self.finish_macro_declarations();
    }

    fn declare_children(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.children() {
            self.declare_node(&child, scope);
        }
    }

    /// Only interpolations execute in the enclosing scope. Hoist their
    /// declarations so imports are available when recognizing macro scopes.
    fn declare_quoted(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.children() {
            if child.kind() == SyntaxKind::INTERPOLATION {
                self.declare_node(&child, scope);
            } else {
                self.declare_quoted(&child, scope);
            }
        }
    }

    fn declare_node(&mut self, node: &SyntaxNode, scope: ScopeId) {
        match node.kind() {
            SyntaxKind::FUNCTION_DEF => {
                self.declare_function_name(node, scope, BindingKind::Function);
            }
            SyntaxKind::MACRO_DEF => {
                self.declare_function_name(node, scope, BindingKind::Macro);
            }
            SyntaxKind::STRUCT_DEF | SyntaxKind::ABSTRACT_DEF | SyntaxKind::PRIMITIVE_DEF => {
                self.declare_type_name(node, scope);
            }
            SyntaxKind::MODULE_DEF => self.declare_module_name(node, scope),
            SyntaxKind::LOCAL_STMT => self.declare_declaration(node, scope, DeclKind::Local),
            SyntaxKind::GLOBAL_STMT => self.declare_declaration(node, scope, DeclKind::Global),
            SyntaxKind::CONST_STMT => self.declare_declaration(node, scope, DeclKind::Const),
            SyntaxKind::IMPORT_STMT | SyntaxKind::USING_STMT => {
                self.declare_import(node, scope);
            }
            SyntaxKind::MACRO_CALL => {
                let call = MacroCall::cast(node.clone()).unwrap();
                if let Some(control) = control_macro(&call) {
                    if let ControlMacro::Block { body, .. } = control {
                        if matches!(
                            body.syntax().kind(),
                            SyntaxKind::ASSIGNMENT_EXPR | SyntaxKind::KEYWORD_ARG
                        ) {
                            // An assignment may instead be an ordinary macro's
                            // keyword argument. Wait for all masking bindings.
                            self.pending_macros.push((call, scope));
                        } else {
                            // Other bodies have the same declarations under
                            // either interpretation. Hoist them now so imports
                            // are available to subsequent macro contracts.
                            self.declare_node(body.syntax(), scope);
                        }
                    }
                } else if self.model.is_test_macro(&call, scope, "testset")
                    && testset_arguments(&call).is_some()
                {
                    self.pending_macros.push((call, scope));
                } else {
                    // Ordinary wrappers can contain `global`, `local`, or
                    // imports that govern subsequent declarations.
                    self.declare_macro_call(node, scope);
                }
            }
            SyntaxKind::QUOTE_EXPR | SyntaxKind::QUOTE_SYM => self.declare_quoted(node, scope),
            kind if creates_scope(kind) => {}
            SyntaxKind::ASSIGNMENT_EXPR => self.declare_assignment(node, scope),
            SyntaxKind::KEYWORD_ARG if is_block_assignment(node) => {
                self.declare_assignment(node, scope)
            }
            _ => self.declare_children(node, scope),
        }
    }

    fn declare_assignment(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let mut children = node.children();
        let lhs = children.next();
        if let Some(lhs) = &lhs
            && assign_op(node) == AssignOp::Plain
            && has_call_core(lhs)
        {
            // Short-form `f(x) = ...`: bind the name; the right-hand
            // side is the function body, a nested scope.
            self.declare_signature_name(lhs.clone(), scope, BindingKind::Function);
            return;
        }
        // Infix operator method definition `a OP b = body`: the
        // operator names the function, extending any same-named import;
        // the operands are parameters, not targets in this scope.
        if let Some(lhs) = &lhs
            && assign_op(node) == AssignOp::Plain
            && let Some(op) = infix_def_operator(lhs)
        {
            self.mark_import_extended(op.text(), scope);
            return;
        }
        if let Some(lhs) = lhs
            && assign_op(node) != AssignOp::Broadcast
        {
            self.declare_target(&lhs, scope);
        }
        // Nested assignments hide in the value (`a = b = 1`) and in
        // non-binding target positions (`x[i] = ...` indices).
        if let Some(lhs) = node.children().next()
            && !is_binding_target(lhs.kind())
        {
            self.declare_node(&lhs, scope);
        }
        for rest in children {
            self.declare_node(&rest, scope);
        }
    }

    /// Bind the names a `using`/`import` statement introduces: each comma
    /// clause's last path component (or its `as` alias), or the explicit
    /// items after a colon. Imported macros keep their `@` sigil, which
    /// keeps them out of value resolution (names never contain `@`).
    fn declare_import(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let (before, after) = collect_import_clauses(node);
        let clauses = match &after {
            // An ERROR-wrapped base (`using A as B: x`) poisons the statement.
            Some(items) if !before.is_empty() => items,
            Some(_) => return,
            None => &before,
        };
        for clause in clauses {
            if let Some((name, range)) = clause.binding_name()
                && self.find_in_scope(scope, name).is_none()
            {
                self.push_binding(name, BindingKind::Import, scope, range);
            }
        }
        self.record_import(node, scope, before, after);
    }

    /// Bind the name of a `function`/`macro` definition in its enclosing
    /// scope. Qualified names (`Base.foo`) are method extensions and bind
    /// nothing.
    fn declare_function_name(&mut self, node: &SyntaxNode, scope: ScopeId, kind: BindingKind) {
        let Some(sig) = node.children().find(|c| c.kind() == SyntaxKind::SIGNATURE) else {
            return;
        };
        if let Some(start) = sig.children().next() {
            self.declare_signature_name(start, scope, kind);
        }
    }

    fn declare_signature_name(&mut self, start: SyntaxNode, scope: ScopeId, kind: BindingKind) {
        let Some(core) = peel_signature(start).0 else {
            return;
        };
        let Some(token) = signature_name_token(&core) else {
            return;
        };
        // Defining `f(...)` after `import M: f` extends the imported function
        // rather than shadowing it, so the import is used. Mark it before
        // declaring the definition's own binding, or the lookup would find the
        // shadow instead of the import.
        self.mark_import_extended(token.text(), scope);
        // Operator-named definitions keep their prior handling (the operator is
        // not bound as an ordinary name); only a plain `NAME` callee binds.
        let binds_name = core.kind() == SyntaxKind::NAME
            || core
                .children()
                .next()
                .is_some_and(|c| c.kind() == SyntaxKind::NAME);
        if binds_name {
            self.declare_name(&token, scope, Some(kind));
        }
    }

    /// Find an `import`/`using` binding named `name` reachable from `scope`
    /// (stopping at the first enclosing global scope, like read resolution).
    fn find_import(&self, name: &str, scope: ScopeId) -> Option<BindingId> {
        let mut cursor = Some(scope);
        while let Some(id) = cursor {
            let found = self.scope(id).bindings.iter().rev().copied().find(|&b| {
                let binding = &self.model.bindings[b.0 as usize];
                binding.name == name && binding.kind == BindingKind::Import
            });
            if found.is_some() {
                return found;
            }
            let s = self.scope(id);
            cursor = if s.kind.is_global() { None } else { s.parent };
        }
        None
    }

    /// Mark an imported name as used when a same-named definition extends it.
    fn mark_import_extended(&mut self, name: &str, scope: ScopeId) {
        if self.scope(scope).kind.is_global() {
            self.model
                .potential_import_reads
                .push((scope, SmolStr::new(name)));
        }
        if let Some(b) = self.find_import(name, scope) {
            self.model.bindings[b.0 as usize].read = true;
        }
    }

    /// Mark the import behind a used operator token, if any. Operators
    /// referenced infix (`a == b`), prefix (`-x`), or as a value (`(==)`,
    /// `reduce(+, xs)`) name their imported definition, but the tokens are
    /// never `NAME` reads. Retain the name for imports in included siblings.
    fn mark_operator_imports(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for token in node
            .children_with_tokens()
            .filter_map(|e| e.into_token())
            .filter(|t| t.kind().is_operator())
        {
            self.model
                .potential_import_reads
                .push((scope, SmolStr::new(token.text())));
            if let Some(b) = self.find_import(token.text(), scope) {
                self.model.bindings[b.0 as usize].read = true;
            }
        }
    }

    /// Bind the name of a `struct`/`abstract type`/`primitive type` in its
    /// enclosing scope.
    fn declare_type_name(&mut self, node: &SyntaxNode, scope: ScopeId) {
        if let Some(name) = node
            .children()
            .find(|c| c.kind() == SyntaxKind::SIGNATURE)
            .and_then(|sig| sig.children().next())
            .and_then(|start| type_name_of(&start))
            && let Some(token) = name_ident(&name)
        {
            self.declare_name(&token, scope, Some(BindingKind::Type));
        }
    }

    fn declare_module_name(&mut self, node: &SyntaxNode, scope: ScopeId) {
        if let Some(name) = node
            .children()
            .find(|c| c.kind() == SyntaxKind::SIGNATURE)
            .and_then(|sig| sig.children().find(|c| c.kind() == SyntaxKind::NAME))
            && let Some(token) = name_ident(&name)
        {
            self.declare_name(&token, scope, Some(BindingKind::Module));
        }
    }

    fn finish_macro_declarations(&mut self) {
        while !self.pending_macros.is_empty() {
            let mut testsets = Vec::new();
            let mut controls = Vec::new();
            let mut declared_ordinary = false;
            for (call, scope) in std::mem::take(&mut self.pending_macros) {
                if self.model.control_macro(&call, scope).is_some() {
                    controls.push((call, scope));
                } else if self.model.is_test_macro(&call, scope, "testset")
                    && testset_arguments(&call).is_some()
                {
                    testsets.push((call, scope));
                } else {
                    self.declare_macro_call(call.syntax(), scope);
                    declared_ordinary = true;
                }
            }
            // Ordinary macro arguments can contain declarations that mask
            // known macros, so settle those before accepting contracts.
            if declared_ordinary || !self.pending_macros.is_empty() {
                self.pending_macros.extend(testsets);
                self.pending_macros.extend(controls);
                continue;
            }
            for (call, scope) in controls {
                if let Some(ControlMacro::Block { body, .. }) =
                    self.model.control_macro(&call, scope)
                {
                    match body {
                        ControlBody::Expr(_) => self.declare_node(body.syntax(), scope),
                        ControlBody::Assignment(_) => self.declare_assignment(body.syntax(), scope),
                    }
                }
            }
            for (call, scope) in testsets {
                self.testsets.insert(call.syntax().text_range());
                let (headers, _) = testset_arguments(&call).unwrap();
                for header in headers {
                    self.declare_macro_argument(header.syntax(), scope);
                }
            }
        }
    }

    /// Declare inside a macro call, but do not bind a `name = value` keyword
    /// argument's name — it is not a variable in the surrounding scope. The
    /// value is still scanned for nested definitions.
    fn declare_macro_call(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.children() {
            self.declare_macro_argument(&child, scope);
        }
    }

    fn declare_macro_argument(&mut self, node: &SyntaxNode, scope: ScopeId) {
        if is_macro_kwarg(node) {
            for value in node.children().skip(1) {
                self.declare_node(&value, scope);
            }
        } else {
            self.declare_node(node, scope);
        }
    }

    /// `local` forces a binding in the current scope; `global` routes it to
    /// the innermost global scope and records that choice for assignments.
    fn declare_declaration(&mut self, node: &SyntaxNode, scope: ScopeId, decl: DeclKind) {
        for child in node.children() {
            self.declare_decl_pattern(&child, scope, decl);
        }
    }

    fn declare_decl_pattern(&mut self, node: &SyntaxNode, scope: ScopeId, decl: DeclKind) {
        match node.kind() {
            SyntaxKind::NAME => {
                if let Some(token) = name_ident(node) {
                    self.declare_declared_name(&token, scope, decl);
                }
            }
            SyntaxKind::TUPLE_EXPR
            | SyntaxKind::BARE_TUPLE_EXPR
            | SyntaxKind::PARAMETERS
            | SyntaxKind::ARG
            | SyntaxKind::SPLAT_EXPR
            | SyntaxKind::PAREN_EXPR => {
                for child in node.children() {
                    self.declare_decl_pattern(&child, scope, decl);
                }
            }
            SyntaxKind::TYPE_ANNOTATION => {
                if let Some(pattern) = annotation_parts(node).0 {
                    self.declare_decl_pattern(&pattern, scope, decl);
                }
            }
            SyntaxKind::ASSIGNMENT_EXPR => {
                let mut children = node.children();
                if let Some(target) = children.next() {
                    self.declare_decl_pattern(&target, scope, decl);
                }
                for rest in children {
                    self.declare_node(&rest, scope);
                }
            }
            _ => self.declare_node(node, scope),
        }
    }

    fn declare_declared_name(&mut self, token: &SyntaxToken, scope: ScopeId, decl: DeclKind) {
        if token.text() == "_" {
            return;
        }
        match decl {
            DeclKind::Local | DeclKind::Const => {
                let kind = if decl == DeclKind::Const {
                    BindingKind::Const
                } else {
                    BindingKind::Local
                };
                if self.find_in_scope(scope, token.text()).is_none() {
                    self.push_binding(token.text(), kind, scope, token.text_range());
                }
            }
            DeclKind::Global => {
                self.global_decls[scope.0 as usize].push(SmolStr::new(token.text()));
                let global = self.innermost_global(scope);
                if self.find_in_scope(global, token.text()).is_none() {
                    self.push_binding(
                        token.text(),
                        BindingKind::Global,
                        global,
                        token.text_range(),
                    );
                }
            }
        }
    }

    fn declare_target(&mut self, node: &SyntaxNode, scope: ScopeId) {
        match node.kind() {
            SyntaxKind::NAME => {
                if let Some(token) = name_ident(node) {
                    self.declare_name(&token, scope, None);
                }
            }
            kind if is_target_group(kind) => {
                for child in node.children() {
                    self.declare_target(&child, scope);
                }
            }
            SyntaxKind::TYPE_ANNOTATION => {
                if let Some(first) = node.children().next() {
                    self.declare_target(&first, scope);
                }
            }
            // Index/field/call targets bind nothing.
            _ => {}
        }
    }

    /// Introduce a binding for an assigned name if the assignment rule says
    /// this is a fresh variable; otherwise the existing binding is the
    /// target and nothing changes. `kind` overrides the rule's default
    /// Local/Global classification (e.g. for function definitions).
    fn declare_name(&mut self, token: &SyntaxToken, scope: ScopeId, kind: Option<BindingKind>) {
        if token.text() == "_" {
            return;
        }
        if let AssignSlot::NewIn(target, default_kind) = self.resolve_assign(token.text(), scope) {
            self.push_binding(
                token.text(),
                kind.unwrap_or(default_kind),
                target,
                token.text_range(),
            );
        }
    }

    // --- walk phase --------------------------------------------------------

    fn walk_children(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.children() {
            self.walk_node(&child, scope);
        }
    }

    fn walk_node(&mut self, node: &SyntaxNode, scope: ScopeId) {
        if let Some(attachment) = DocAttachment::cast(node.clone()) {
            self.handle_doc_attachment(&attachment, scope);
            return;
        }
        match node.kind() {
            SyntaxKind::NAME => self.record_name_read(node, scope),
            SyntaxKind::ASSIGNMENT_EXPR => self.handle_assignment(node, scope),
            SyntaxKind::FUNCTION_DEF => self.handle_function_def(node, scope),
            SyntaxKind::MACRO_DEF => self.handle_function_def(node, scope),
            SyntaxKind::ARROW_EXPR => self.handle_arrow(node, scope),
            SyntaxKind::DO_EXPR => self.handle_do(node, scope),
            SyntaxKind::LET_EXPR => self.handle_let(node, scope),
            SyntaxKind::FOR_EXPR => self.handle_for(node, scope),
            SyntaxKind::WHILE_EXPR => self.handle_while(node, scope),
            SyntaxKind::TRY_EXPR => self.handle_try(node, scope),
            SyntaxKind::COMPREHENSION
            | SyntaxKind::BRACES_COMPREHENSION
            | SyntaxKind::TYPED_COMPREHENSION
            | SyntaxKind::GENERATOR => self.handle_comprehension(node, scope),
            SyntaxKind::STRUCT_DEF | SyntaxKind::ABSTRACT_DEF | SyntaxKind::PRIMITIVE_DEF => {
                self.handle_type_def(node, scope);
            }
            SyntaxKind::MODULE_DEF => self.handle_module(node, scope),
            SyntaxKind::IMPORT_STMT | SyntaxKind::USING_STMT => self.handle_import(node, scope),
            SyntaxKind::EXPORT_STMT | SyntaxKind::PUBLIC_STMT => {
                self.handle_name_list(node, scope);
            }
            SyntaxKind::LOCAL_STMT | SyntaxKind::GLOBAL_STMT | SyntaxKind::CONST_STMT => {
                self.handle_declaration(node, scope);
            }
            SyntaxKind::BINARY_EXPR if is_field_access(node) => {
                // A pure dotted-name chain is a qualified read (`Foo.bar`),
                // recorded whole alongside the root's ordinary read; mixed
                // chains (`f(x).y`) just walk the base as before.
                if let Some((path, root)) = qualified_name_chain(node) {
                    self.model.qualified_reads.push(QualifiedRead {
                        path,
                        range: node.text_range(),
                        scope,
                        is_macro: false,
                    });
                    self.record_name_read(&root, scope);
                } else if let Some(base) = node.children().next() {
                    self.walk_node(&base, scope);
                }
            }
            SyntaxKind::BINARY_EXPR
            | SyntaxKind::COMPARISON_EXPR
            | SyntaxKind::UNARY_EXPR
            | SyntaxKind::OPERATOR_ATOM
            | SyntaxKind::PAREN_EXPR => {
                // An imported operator used infix (`a == b`), prefix (`-x`), or
                // as a value (`(==)`, `reduce(+, xs)`) is a use, but its token
                // is never a `NAME` read.
                self.mark_operator_imports(node, scope);
                self.walk_children(node, scope);
            }
            SyntaxKind::KEYWORD_ARG if is_block_assignment(node) => {
                self.handle_assignment(node, scope)
            }
            SyntaxKind::KEYWORD_ARG => {
                // Call-site `f(x = v)`: the keyword name is not a variable.
                for child in node.children().skip(1) {
                    self.walk_node(&child, scope);
                }
            }
            SyntaxKind::STRING_LITERAL => {
                self.record_string_macro_read(node, scope, "_str");
                self.record_raw_interpolations(node, scope);
                self.walk_children(node, scope);
            }
            SyntaxKind::CMD_LITERAL => {
                self.record_string_macro_read(node, scope, "_cmd");
                self.record_raw_interpolations(node, scope);
                self.walk_children(node, scope);
            }
            SyntaxKind::INTERPOLATION => self.walk_interpolation(node, scope),
            SyntaxKind::BREAK_EXPR | SyntaxKind::CONTINUE_EXPR => {
                // The first operand is a control-flow name. Interpolation is
                // still evaluated when constructing quoted code; any value
                // after the label is an ordinary expression.
                for (index, child) in node.children().enumerate() {
                    if index != 0 || child.kind() == SyntaxKind::INTERPOLATION {
                        self.walk_node(&child, scope);
                    }
                }
            }
            SyntaxKind::MACRO_CALL => self.walk_macro_call(node, scope),
            SyntaxKind::QUOTE_EXPR | SyntaxKind::QUOTE_SYM => self.walk_quoted(node, scope),
            _ => self.walk_children(node, scope),
        }
    }

    /// Retain a documentation attachment in source order, then walk its payload
    /// and target with ordinary expression semantics.
    fn handle_doc_attachment(&mut self, attachment: &DocAttachment, scope: ScopeId) {
        let binding = self.doc_target_binding(attachment.target(), scope);
        self.push_documentation(attachment, scope, binding);
        self.walk_doc_macro_name(attachment, scope);
        self.walk_node(attachment.payload(), scope);
        self.walk_node(attachment.target(), scope);
    }

    fn push_documentation(
        &mut self,
        attachment: &DocAttachment,
        scope: ScopeId,
        binding: Option<BindingId>,
    ) {
        self.model.documentation.push(SemanticDoc {
            kind: attachment.kind(),
            payload_range: attachment.payload().text_range(),
            target_range: attachment.target().text_range(),
            scope,
            binding,
            text: attachment.text(),
        });
    }

    /// Preserve the macro-namespace read contributed by an explicit `@doc`.
    /// Adjacent docstrings have no macro name in their surface syntax.
    fn walk_doc_macro_name(&mut self, attachment: &DocAttachment, scope: ScopeId) {
        if attachment.kind() != DocAttachmentKind::Macro {
            return;
        }
        if let Some(name) = attachment
            .syntax()
            .children()
            .find(|child| child.kind() == SyntaxKind::MACRO_NAME)
        {
            self.walk_macro_name(&name, scope);
        }
    }

    /// Associate a documentation target with the local binding it denotes.
    /// The syntax remains deliberately permissive because Julia's `@doc` accepts
    /// arbitrary targets; unsupported shapes simply retain `binding: None`.
    fn doc_target_binding(&self, target: &SyntaxNode, scope: ScopeId) -> Option<BindingId> {
        let token = match target.kind() {
            SyntaxKind::NAME => name_ident(target),
            SyntaxKind::FUNCTION_DEF | SyntaxKind::MACRO_DEF => target
                .children()
                .find(|child| child.kind() == SyntaxKind::SIGNATURE)
                .and_then(|signature| signature.children().next())
                .and_then(|start| peel_signature(start).0)
                .and_then(|core| signature_name_token(&core)),
            SyntaxKind::ASSIGNMENT_EXPR => target
                .children()
                .next()
                .filter(has_call_core)
                .and_then(|start| peel_signature(start).0)
                .and_then(|core| signature_name_token(&core)),
            SyntaxKind::STRUCT_DEF | SyntaxKind::ABSTRACT_DEF | SyntaxKind::PRIMITIVE_DEF => target
                .children()
                .find(|child| child.kind() == SyntaxKind::SIGNATURE)
                .and_then(|signature| signature.children().next())
                .and_then(|start| type_name_of(&start))
                .and_then(|name| name_ident(&name)),
            SyntaxKind::MODULE_DEF => target
                .children()
                .find(|child| child.kind() == SyntaxKind::SIGNATURE)
                .and_then(|signature| {
                    signature
                        .children()
                        .find(|child| child.kind() == SyntaxKind::NAME)
                })
                .and_then(|name| name_ident(&name)),
            SyntaxKind::CONST_STMT => first_name_token(target),
            SyntaxKind::CALL_EXPR => target
                .children()
                .next()
                .filter(|callee| callee.kind() == SyntaxKind::NAME)
                .and_then(|name| name_ident(&name)),
            SyntaxKind::MACRO_CALL => {
                return target.children().find_map(|child| {
                    (child.kind() != SyntaxKind::MACRO_NAME)
                        .then(|| self.doc_target_binding(&child, scope))
                        .flatten()
                });
            }
            _ => None,
        }?;
        self.resolve_read(token.text(), scope)
    }

    fn handle_assignment(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let op = assign_op(node);
        let mut children = node.children();
        let Some(lhs) = children.next() else { return };
        if op == AssignOp::Plain && has_call_core(&lhs) {
            return self.handle_short_form(node, scope, lhs);
        }
        if op == AssignOp::Plain && infix_def_operator(&lhs).is_some() {
            return self.handle_infix_op_def(node, scope, lhs);
        }
        if op == AssignOp::Broadcast {
            self.walk_node(&lhs, scope);
        } else {
            let access = if op == AssignOp::Augmented {
                Access::ReadWrite
            } else {
                Access::Write
            };
            self.walk_target(&lhs, scope, access);
        }
        for rest in children {
            self.walk_node(&rest, scope);
        }
    }

    fn walk_target(&mut self, node: &SyntaxNode, scope: ScopeId, access: Access) {
        match node.kind() {
            SyntaxKind::NAME => {
                if let Some(token) = name_ident(node) {
                    self.write_name(&token, scope, access);
                }
            }
            kind if is_target_group(kind) => {
                for child in node.children() {
                    self.walk_target(&child, scope, access);
                }
            }
            SyntaxKind::TYPE_ANNOTATION => {
                let (pattern, types) = annotation_parts(node);
                if let Some(pattern) = pattern {
                    self.walk_target(&pattern, scope, access);
                }
                for ty in types {
                    self.walk_local_type(&ty, scope);
                }
            }
            // Index and field writes read the mutated value.
            _ => self.walk_node(node, scope),
        }
    }

    fn walk_local_type(&mut self, ty: &SyntaxNode, scope: ScopeId) {
        let first = self.model.idents.len();
        self.walk_node(ty, scope);
        // A later store can evaluate the annotation again for conversion.
        self.model.local_type_dependencies.extend(
            self.model.idents[first..]
                .iter()
                .filter(|ident| ident.access != Access::Write)
                .filter_map(|ident| ident.binding),
        );
    }

    fn write_name(&mut self, token: &SyntaxToken, scope: ScopeId, access: Access) {
        if token.text() == "_" {
            return;
        }
        let binding = match self.resolve_assign(token.text(), scope) {
            AssignSlot::Existing(b) => b,
            // The declare phase covers everything it scans; this arm picks
            // up targets in constructs it skips (nested scopes still being
            // grown handler by handler).
            AssignSlot::NewIn(target, kind) => {
                self.push_binding(token.text(), kind, target, token.text_range())
            }
        };
        if access == Access::ReadWrite {
            self.model.bindings[binding.0 as usize].read = true;
        }
        if self.model.bindings[binding.0 as usize].def_range == token.text_range() {
            return; // the definition site is not an occurrence of itself
        }
        self.push_ident(
            token.text(),
            token.text_range(),
            scope,
            access,
            false,
            Some(binding),
        );
    }

    fn record_name_read(&mut self, node: &SyntaxNode, scope: ScopeId) {
        if let Some(token) = name_ident(node) {
            self.record_token_read(&token, scope);
        }
    }

    fn record_token_read(&mut self, token: &SyntaxToken, scope: ScopeId) {
        if token.text() == "_" {
            return;
        }
        let binding = self.resolve_read(token.text(), scope);
        if let Some(b) = binding {
            self.model.bindings[b.0 as usize].read = true;
        }
        self.push_ident(
            token.text(),
            token.text_range(),
            scope,
            Access::Read,
            false,
            binding,
        );
    }

    // --- imports and exports -------------------------------------------------

    /// Record loads during declaration so macro scope recognition can use
    /// their provenance before walking reads. Matching still checks order.
    fn record_import(
        &mut self,
        node: &SyntaxNode,
        scope: ScopeId,
        before: Vec<ImportClause>,
        after: Option<Vec<ImportClause>>,
    ) {
        let kind = if node.kind() == SyntaxKind::USING_STMT {
            LoadKind::Using
        } else {
            LoadKind::Import
        };
        if let Some(items) = after {
            if let Some(base) = before.into_iter().next() {
                self.model.module_loads.push(ModuleLoad {
                    kind,
                    path: base.path(),
                    alias: base.alias.as_ref().map(|(name, _)| name.clone()),
                    items: Some(items.iter().filter_map(ImportClause::as_item).collect()),
                    range: node.text_range(),
                    root_range: base.root_range(),
                    scope,
                });
            }
        } else {
            for clause in before {
                if clause.components.is_empty() {
                    continue;
                }
                self.model.module_loads.push(ModuleLoad {
                    kind,
                    path: clause.path(),
                    alias: clause.alias.as_ref().map(|(name, _)| name.clone()),
                    items: None,
                    range: clause.range,
                    root_range: clause.root_range(),
                    scope,
                });
            }
        }
    }

    /// Import interpolations splice in values from the enclosing scope.
    fn handle_import(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.descendants().skip(1) {
            if child.kind() == SyntaxKind::INTERPOLATION {
                self.walk_node(&child, scope);
            }
        }
        // `import A.$B` leaves the interpolation as statement-level tokens.
        let mut after_dollar = false;
        for element in node.children_with_tokens() {
            if let Some(token) = element.into_token() {
                match token.kind() {
                    SyntaxKind::DOLLAR => after_dollar = true,
                    SyntaxKind::IDENT if after_dollar => {
                        self.record_token_read(&token, scope);
                        after_dollar = false;
                    }
                    SyntaxKind::WHITESPACE => {}
                    _ => after_dollar = false,
                }
            }
        }
    }

    /// Record an `export`/`public` name list: identifiers, operators, macro
    /// names (`@` retained), and parenthesized names become entries resolved
    /// against the statement's global scope (resolution marks the binding
    /// used — exported is used); interpolations are ordinary reads and
    /// unresolved names deliberately stay out of the free reads.
    fn handle_name_list(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let visibility = if node.kind() == SyntaxKind::EXPORT_STMT {
            Visibility::Exported
        } else {
            Visibility::Public
        };
        // `public` is a contextual keyword: the statement's leading token is
        // a plain IDENT to skip.
        let mut skip_keyword = node.kind() == SyntaxKind::PUBLIC_STMT;
        for element in node.children_with_tokens() {
            match element {
                rowan::NodeOrToken::Token(t) => match t.kind() {
                    SyntaxKind::IDENT if skip_keyword => skip_keyword = false,
                    SyntaxKind::IDENT => {
                        self.push_export(t.text(), t.text_range(), scope, visibility);
                    }
                    k if k.is_operator() => {
                        self.push_export(t.text(), t.text_range(), scope, visibility);
                    }
                    _ => {}
                },
                rowan::NodeOrToken::Node(n) => match n.kind() {
                    SyntaxKind::MACRO_NAME => {
                        if let Some(t) = macro_name_ident(&n) {
                            let name = format!("@{}", t.text());
                            self.push_export(&name, n.text_range(), scope, visibility);
                        }
                    }
                    // `export (x)` unwraps to the name; `export ($a)` and
                    // bare `$a` interpolations read the enclosing value.
                    SyntaxKind::PAREN_EXPR => {
                        let mut inner = n.children();
                        match (inner.next(), inner.next()) {
                            (Some(name), None) if name.kind() == SyntaxKind::NAME => {
                                if let Some(t) = name_ident(&name) {
                                    self.push_export(t.text(), t.text_range(), scope, visibility);
                                }
                            }
                            _ => self.walk_children(&n, scope),
                        }
                    }
                    SyntaxKind::INTERPOLATION => self.walk_node(&n, scope),
                    _ => {}
                },
            }
        }
    }

    fn push_export(
        &mut self,
        name: &str,
        range: TextRange,
        scope: ScopeId,
        visibility: Visibility,
    ) {
        let binding = if let Some(bare) = name.strip_prefix('@') {
            self.resolve_macro_read(bare, scope)
        } else {
            self.find_in_scope(self.innermost_global(scope), name)
        };
        if let Some(b) = binding {
            self.model.bindings[b.0 as usize].read = true;
        }
        self.model.exports.push(ExportEntry {
            name: SmolStr::new(name),
            visibility,
            range,
            scope,
            binding,
        });
    }

    // --- declarations, type definitions, and modules ------------------------

    /// Walk a `local`/`global`/`const` statement: bare names are their own
    /// definition sites (nothing to record), assignment payloads run
    /// normally — the declare phase already routed the bindings.
    fn handle_declaration(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.children() {
            match child.kind() {
                SyntaxKind::ASSIGNMENT_EXPR => self.handle_assignment(&child, scope),
                _ => self.walk_target(&child, scope, Access::Write),
            }
        }
    }

    /// `struct`/`abstract type`/`primitive type`: the name binds in the
    /// enclosing scope; curly type parameters, the supertype expression,
    /// fields, and inner constructors live in a `Struct` scope.
    fn handle_type_def(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let struct_scope = self.push_scope(ScopeKind::Struct, Some(scope), node.text_range());
        if let Some(start) = node
            .children()
            .find(|c| c.kind() == SyntaxKind::SIGNATURE)
            .and_then(|sig| sig.children().next())
        {
            self.walk_type_signature(&start, scope, struct_scope);
        }
        if let Some(body) = body_of(node) {
            // Fields bind; anything else (inner constructors, docstrings)
            // declares and walks as usual inside the struct scope. Field forms
            // cover plain, annotated, `@kwdef`-defaulted, and `const` fields —
            // never a `Local`/`Const` an inner constructor could collide with.
            for stmt in body.children() {
                let target = DocAttachment::cast(stmt.clone())
                    .map(|attachment| attachment.target().clone())
                    .unwrap_or_else(|| stmt.clone());
                if struct_field_form(&target).is_none() {
                    self.declare_node(&stmt, struct_scope);
                }
            }
            self.finish_macro_declarations();
            for stmt in body.children() {
                let attachment = DocAttachment::cast(stmt.clone());
                let target = attachment
                    .as_ref()
                    .map(|attachment| attachment.target().clone())
                    .unwrap_or_else(|| stmt.clone());
                if let Some((pattern, extras)) = struct_field_form(&target) {
                    let binding = self.bind_field(&pattern, struct_scope);
                    for extra in extras {
                        self.walk_node(&extra, struct_scope);
                    }
                    if let Some(attachment) = attachment {
                        self.walk_doc_macro_name(&attachment, struct_scope);
                        self.walk_node(attachment.payload(), struct_scope);
                        self.push_documentation(&attachment, struct_scope, binding);
                    }
                } else {
                    self.walk_node(&stmt, struct_scope);
                }
            }
        }
    }

    fn bind_field(&mut self, node: &SyntaxNode, scope: ScopeId) -> Option<BindingId> {
        if node.kind() == SyntaxKind::NAME
            && let Some(token) = name_ident(node)
            && token.text() != "_"
        {
            return Some(self.push_binding(
                token.text(),
                BindingKind::Field,
                scope,
                token.text_range(),
            ));
        }
        None
    }

    /// The signature of a type definition: `Foo`, `Foo{T<:Real}`, possibly
    /// `<: Super`. The name is a write in the enclosing scope; type
    /// parameters bind in the struct scope, where the supertype expression
    /// is then walked (it may reference them).
    fn walk_type_signature(
        &mut self,
        start: &SyntaxNode,
        enclosing: ScopeId,
        struct_scope: ScopeId,
    ) {
        match start.kind() {
            SyntaxKind::NAME => {
                if let Some(token) = name_ident(start) {
                    self.write_name(&token, enclosing, Access::Write);
                }
            }
            SyntaxKind::CURLY_EXPR => {
                let mut children = start.children();
                if let Some(name) = children.next()
                    && name.kind() == SyntaxKind::NAME
                    && let Some(token) = name_ident(&name)
                {
                    self.write_name(&token, enclosing, Access::Write);
                }
                for args in start
                    .children()
                    .filter(|c| c.kind() == SyntaxKind::ARG_LIST)
                {
                    for arg in args.children() {
                        self.bind_type_param_spec(&arg, struct_scope);
                    }
                }
            }
            SyntaxKind::BINARY_EXPR | SyntaxKind::COMPARISON_EXPR => {
                let mut children = start.children();
                if let Some(name_part) = children.next() {
                    self.walk_type_signature(&name_part, enclosing, struct_scope);
                }
                for supertype in children {
                    self.walk_node(&supertype, struct_scope);
                }
            }
            _ => self.walk_node(start, struct_scope),
        }
    }

    /// `module M ... end`: the name binds in the enclosing scope; the body
    /// is a fresh global scope that does *not* see enclosing names.
    fn handle_module(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let mut module_name = None;
        if let Some(name) = node
            .children()
            .find(|c| c.kind() == SyntaxKind::SIGNATURE)
            .and_then(|sig| sig.children().find(|c| c.kind() == SyntaxKind::NAME))
            && let Some(token) = name_ident(&name)
        {
            module_name = Some(SmolStr::new(token.text()));
            self.write_name(&token, scope, Access::Write);
        }
        let body = body_of(node);
        let range = body
            .as_ref()
            .map_or_else(|| node.text_range(), |b| b.text_range());
        let module_scope = self.push_scope(ScopeKind::Module, Some(scope), range);
        self.model.scopes[module_scope.0 as usize].module_name = module_name;
        if let Some(body) = body {
            self.declare_in(&body, module_scope);
            self.walk_children(&body, module_scope);
        }
    }

    // --- block scopes -------------------------------------------------------

    /// `let a = 1, b, c = a ... end`: one chained scope per binding, so each
    /// right-hand side sees the previous bindings and `let x = x` reads the
    /// outer `x`. The body gets a scope of its own even without bindings.
    fn handle_let(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let end = node.text_range().end();
        let mut current = scope;
        if let Some(bindings) = node
            .children()
            .find(|c| c.kind() == SyntaxKind::LET_BINDINGS)
        {
            for item in bindings.children() {
                let range = TextRange::new(item.text_range().start(), end);
                if item.kind() == SyntaxKind::ASSIGNMENT_EXPR {
                    let mut parts = item.children();
                    let target = parts.next();
                    for rhs in parts {
                        self.walk_node(&rhs, current);
                    }
                    current = self.push_scope(ScopeKind::Let, Some(current), range);
                    if let Some(target) = target {
                        self.bind_param_pattern(&target, current, BindingKind::LetVar);
                    }
                } else {
                    current = self.push_scope(ScopeKind::Let, Some(current), range);
                    self.bind_param_pattern(&item, current, BindingKind::LetVar);
                }
            }
        }
        if let Some(body) = body_of(node) {
            let body_scope = self.push_scope(ScopeKind::Let, Some(current), body.text_range());
            self.declare_in(&body, body_scope);
            self.walk_children(&body, body_scope);
        }
    }

    /// One `FOR_BINDING` clause list: each clause's iterable is walked in
    /// the scope outside its variable (so `for x in x` reads the outer `x`,
    /// and later iterables see earlier variables), then the variable binds
    /// in a fresh chained scope. Returns the innermost scope.
    fn handle_for_binding(
        &mut self,
        node: &SyntaxNode,
        outer: ScopeId,
        end: rowan::TextSize,
        kind: ScopeKind,
    ) -> ScopeId {
        let mut current = outer;
        let clauses: Vec<SyntaxNode> = node.children().collect();
        let mut i = 0;
        while i < clauses.len() {
            let target = &clauses[i];
            if let Some(iterable) = clauses.get(i + 1) {
                self.walk_node(iterable, current);
            }
            let range = TextRange::new(target.text_range().start(), end);
            current = self.push_scope(kind, Some(current), range);
            if target.kind() == SyntaxKind::OUTER_BINDING {
                if let Some(token) = target.children().next().and_then(|name| name_ident(&name)) {
                    if let Some(binding) = self.resolve_read(token.text(), current) {
                        self.push_ident(
                            token.text(),
                            token.text_range(),
                            current,
                            Access::Write,
                            false,
                            Some(binding),
                        );
                    } else {
                        self.record_token_read(&token, current);
                    }
                }
            } else {
                self.bind_param_pattern(target, current, BindingKind::ForVar);
            }
            i += 2;
        }
        current
    }

    fn handle_for(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let current = self.for_scope(node, scope);
        if let Some(body) = body_of(node) {
            self.declare_in(&body, current);
            self.walk_children(&body, current);
        }
    }

    fn for_scope(&mut self, node: &SyntaxNode, scope: ScopeId) -> ScopeId {
        let end = node.text_range().end();
        let mut current = scope;
        for child in node.children() {
            if child.kind() == SyntaxKind::FOR_BINDING {
                current = self.handle_for_binding(&child, current, end, ScopeKind::For);
            }
        }
        if current == scope {
            // Recovery: a `for` with no binding still scopes its body.
            current = self.push_scope(ScopeKind::For, Some(scope), node.text_range());
        }
        current
    }

    fn handle_while(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let while_scope = self.push_scope(ScopeKind::While, Some(scope), node.text_range());
        self.declare_in(node, while_scope);
        self.walk_children(node, while_scope);
    }

    /// `try`/`catch`/`else`/`finally`: each clause is its own soft scope —
    /// variables from the `try` block are *not* visible in `catch`. The
    /// catch variable binds in the catch scope.
    fn handle_try(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.children() {
            match child.kind() {
                SyntaxKind::BLOCK => {
                    let s = self.push_scope(ScopeKind::Try, Some(scope), child.text_range());
                    self.declare_in(&child, s);
                    self.walk_children(&child, s);
                }
                SyntaxKind::CATCH_CLAUSE => {
                    let s = self.push_scope(ScopeKind::Catch, Some(scope), child.text_range());
                    for part in child.children() {
                        match part.kind() {
                            SyntaxKind::NAME => {
                                self.bind_param_pattern(&part, s, BindingKind::CatchParam);
                            }
                            SyntaxKind::BLOCK => {
                                self.declare_in(&part, s);
                                self.walk_children(&part, s);
                            }
                            _ => self.walk_node(&part, s),
                        }
                    }
                }
                SyntaxKind::ELSE_CLAUSE | SyntaxKind::FINALLY_CLAUSE => {
                    let kind = if child.kind() == SyntaxKind::FINALLY_CLAUSE {
                        ScopeKind::Finally
                    } else {
                        ScopeKind::Try
                    };
                    let s = self.push_scope(kind, Some(scope), child.text_range());
                    self.declare_in(&child, s);
                    self.walk_children(&child, s);
                }
                _ => self.walk_node(&child, scope),
            }
        }
    }

    /// Comprehensions and generators: hard scopes for their iteration
    /// variables. A typed comprehension's element type is read in the
    /// enclosing scope; the element expression and `if` filters run in the
    /// innermost clause scope.
    fn handle_comprehension(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let end = node.text_range().end();
        let mut children = node.children().peekable();
        if node.kind() == SyntaxKind::TYPED_COMPREHENSION
            && let Some(ty) = children.next()
        {
            self.walk_node(&ty, scope);
        }
        let rest: Vec<SyntaxNode> = children.collect();
        let mut current = scope;
        for child in &rest {
            if child.kind() == SyntaxKind::FOR_BINDING {
                current = self.handle_for_binding(child, current, end, ScopeKind::Comprehension);
            }
        }
        if current == scope {
            current = self.push_scope(ScopeKind::Comprehension, Some(scope), node.text_range());
        }
        for child in &rest {
            if child.kind() != SyntaxKind::FOR_BINDING {
                self.declare_expression(child, current);
                self.walk_node(child, current);
            }
        }
    }

    // --- function-like scopes ----------------------------------------------

    /// `function`/`macro` definitions, long and bare form. The name binds in
    /// the enclosing scope (the declare phase already did); `where` type
    /// parameters, parameters, return type, and body live in a fresh
    /// function scope.
    fn handle_function_def(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let signature = node
            .children()
            .find(|c| c.kind() == SyntaxKind::SIGNATURE)
            .and_then(|sig| sig.children().next());
        let body = body_of(node);
        let fn_scope = self.push_scope(ScopeKind::Function, Some(scope), node.text_range());
        if node.kind() == SyntaxKind::MACRO_DEF {
            // Julia passes these arguments before the macro's explicit parameters.
            let range = TextRange::empty(node.text_range().start());
            for name in ["__source__", "__module__"] {
                self.push_binding(name, BindingKind::Param, fn_scope, range);
            }
        }
        if let Some(start) = signature {
            self.walk_signature(start, scope, fn_scope);
        }
        if let Some(body) = body {
            self.declare_in(&body, fn_scope);
            self.walk_children(&body, fn_scope);
        }
    }

    /// Short-form `f(x) = rhs` (possibly under `where` clauses or a return
    /// annotation): a function definition whose body is the right-hand side.
    fn handle_short_form(&mut self, node: &SyntaxNode, scope: ScopeId, lhs: SyntaxNode) {
        let fn_scope = self.push_scope(ScopeKind::Function, Some(scope), node.text_range());
        self.walk_signature(lhs, scope, fn_scope);
        for rhs in node.children().skip(1) {
            self.declare_expression(&rhs, fn_scope);
            self.walk_node(&rhs, fn_scope);
        }
    }

    /// `a OP b = body`: an infix operator method definition. The operator names
    /// the function (its import is already marked extended in the declare
    /// pass); the operands are parameters bound in a fresh function scope,
    /// where any `where` specs and the body resolve against them.
    fn handle_infix_op_def(&mut self, node: &SyntaxNode, scope: ScopeId, lhs: SyntaxNode) {
        let fn_scope = self.push_scope(ScopeKind::Function, Some(scope), node.text_range());
        let (core, wheres, _) = peel_signature(lhs);
        for spec in &wheres {
            self.bind_type_param_spec(spec, fn_scope);
        }
        if let Some(core) = core {
            for operand in core.children() {
                self.bind_param_pattern(&operand, fn_scope, BindingKind::Param);
            }
        }
        for rhs in node.children().skip(1) {
            self.declare_expression(&rhs, fn_scope);
            self.walk_node(&rhs, fn_scope);
        }
    }

    /// Bind everything a signature introduces: `where` type parameters and
    /// parameters into `fn_scope`; the function name (a write in
    /// `enclosing`); the return type as reads in `fn_scope`. Qualified
    /// callees (`Base.foo`) and callable-object signatures are handled here
    /// too.
    fn walk_signature(&mut self, start: SyntaxNode, enclosing: ScopeId, fn_scope: ScopeId) {
        let (core, wheres, return_ty) = peel_signature(start);
        for spec in &wheres {
            self.bind_type_param_spec(spec, fn_scope);
        }
        match core {
            Some(core) if core.kind() == SyntaxKind::CALL_EXPR => {
                let mut children = core.children();
                if let Some(callee) = children.next() {
                    match callee.kind() {
                        SyntaxKind::NAME => {
                            if let Some(token) = name_ident(&callee) {
                                self.write_name(&token, enclosing, Access::Write);
                            }
                        }
                        // Callable object: `function (o::T)(x)` — the object
                        // pattern is a parameter of the method.
                        SyntaxKind::PAREN_EXPR | SyntaxKind::TUPLE_EXPR => {
                            self.bind_params(&callee, fn_scope, false);
                        }
                        // Operator-named definition: `+(x::T, y::T)` — the
                        // callee is a leading operator token, so the first
                        // child node is the argument list itself. Bind its
                        // parameters in the function scope like any other, so
                        // their `::T` annotations resolve to the `where`
                        // parameters.
                        SyntaxKind::ARG_LIST => {
                            self.bind_params(&callee, fn_scope, false);
                        }
                        // `Foo{T}(x)`: a parametric constructor/method — the
                        // name part is a read in the enclosing scope, but the
                        // curly type arguments read the `where` parameters,
                        // so they walk in the function scope.
                        SyntaxKind::CURLY_EXPR => {
                            let mut parts = callee.children();
                            if let Some(name) = parts.next() {
                                self.walk_node(&name, enclosing);
                            }
                            for args in parts {
                                self.walk_node(&args, fn_scope);
                            }
                        }
                        // `Base.foo(x)`: a method extension, reads only.
                        _ => self.walk_node(&callee, enclosing),
                    }
                }
                for args in children {
                    if args.kind() == SyntaxKind::ARG_LIST {
                        self.bind_params(&args, fn_scope, false);
                    } else {
                        self.walk_node(&args, fn_scope);
                    }
                }
            }
            // Anonymous `function (x, y) ... end`.
            Some(core) if core.kind() == SyntaxKind::TUPLE_EXPR => {
                self.bind_params(&core, fn_scope, false);
            }
            // Bare `function f end`.
            Some(core) if core.kind() == SyntaxKind::NAME => {
                if let Some(token) = name_ident(&core) {
                    self.write_name(&token, enclosing, Access::Write);
                }
            }
            Some(core) => self.walk_node(&core, fn_scope),
            None => {}
        }
        if let Some(ty) = return_ty {
            self.walk_node(&ty, fn_scope);
        }
    }

    /// `x -> body`, `(x, y) -> body`: an anonymous function.
    fn handle_arrow(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let fn_scope = self.push_scope(ScopeKind::Function, Some(scope), node.text_range());
        let mut children = node.children();
        if let Some(params) = children.next() {
            if params.kind() == SyntaxKind::TUPLE_EXPR {
                self.bind_params(&params, fn_scope, false);
            } else {
                self.bind_param_pattern(&params, fn_scope, BindingKind::Param);
            }
        }
        for body in children {
            self.declare_expression(&body, fn_scope);
            self.walk_node(&body, fn_scope);
        }
    }

    /// `f(args) do x, y ... end`: the call runs in the enclosing scope; the
    /// `do` parameters and body form a function scope.
    fn handle_do(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let params = node.children().find(|c| c.kind() == SyntaxKind::DO_PARAMS);
        let body = body_of(node);
        for child in node.children() {
            if !matches!(child.kind(), SyntaxKind::DO_PARAMS | SyntaxKind::BLOCK) {
                self.walk_node(&child, scope);
            }
        }
        let start = params
            .as_ref()
            .or(body.as_ref())
            .map_or_else(|| node.text_range().start(), |n| n.text_range().start());
        let range = TextRange::new(start, node.text_range().end());
        let fn_scope = self.push_scope(ScopeKind::Function, Some(scope), range);
        if let Some(params) = params {
            self.bind_params(&params, fn_scope, false);
        }
        if let Some(body) = body {
            self.declare_in(&body, fn_scope);
            self.walk_children(&body, fn_scope);
        }
    }

    /// Bind a parameter list: an `ARG_LIST`/`TUPLE_EXPR` (positional until a
    /// `PARAMETERS` group switches to keyword parameters) or `DO_PARAMS`
    /// (bare patterns).
    fn bind_params(&mut self, list: &SyntaxNode, scope: ScopeId, keyword: bool) {
        let kind = if keyword {
            BindingKind::KeywordParam
        } else {
            BindingKind::Param
        };
        for child in list.children() {
            match child.kind() {
                SyntaxKind::ARG => {
                    for pattern in child.children() {
                        self.bind_param_pattern(&pattern, scope, kind);
                    }
                }
                // A parameter with a default; the default is evaluated in
                // the function scope, where earlier parameters are visible.
                SyntaxKind::KEYWORD_ARG => {
                    let mut parts = child.children();
                    if let Some(pattern) = parts.next() {
                        self.bind_param_pattern(&pattern, scope, kind);
                    }
                    for default in parts {
                        self.walk_node(&default, scope);
                    }
                }
                SyntaxKind::PARAMETERS => self.bind_params(&child, scope, true),
                _ => self.bind_param_pattern(&child, scope, kind),
            }
        }
    }

    fn bind_param_pattern(&mut self, node: &SyntaxNode, scope: ScopeId, kind: BindingKind) {
        match node.kind() {
            SyntaxKind::NAME => {
                if let Some(token) = name_ident(node)
                    && token.text() != "_"
                {
                    self.push_binding(token.text(), kind, scope, token.text_range());
                }
            }
            SyntaxKind::TYPE_ANNOTATION => {
                let (pattern, types) = annotation_parts(node);
                if let Some(pattern) = pattern {
                    self.bind_param_pattern(&pattern, scope, kind);
                }
                for ty in types {
                    if kind == BindingKind::LetVar {
                        self.walk_local_type(&ty, scope);
                    } else {
                        self.walk_node(&ty, scope);
                    }
                }
            }
            SyntaxKind::SPLAT_EXPR
            | SyntaxKind::TUPLE_EXPR
            | SyntaxKind::PARAMETERS
            | SyntaxKind::ARG
            | SyntaxKind::PAREN_EXPR => {
                for child in node.children() {
                    self.bind_param_pattern(&child, scope, kind);
                }
            }
            // A parameter carrying both a type and a default, `x::T = v`,
            // parses as an assignment (an untyped default `x = v` is a
            // `KEYWORD_ARG` handled in `bind_params`). The annotated left side
            // is the parameter; the default is a read in the function scope,
            // where earlier parameters are visible.
            SyntaxKind::ASSIGNMENT_EXPR => {
                let mut children = node.children();
                if let Some(pattern) = children.next() {
                    self.bind_param_pattern(&pattern, scope, kind);
                }
                for default in children {
                    self.walk_node(&default, scope);
                }
            }
            _ => self.walk_node(node, scope),
        }
    }

    /// Bind the type parameters of one `where` clause spec: a bare `NAME`,
    /// a bound like `T <: Number` (the bound is a read), or a braced group.
    fn bind_type_param_spec(&mut self, spec: &SyntaxNode, scope: ScopeId) {
        match spec.kind() {
            SyntaxKind::NAME => {
                if let Some(token) = name_ident(spec) {
                    self.push_binding(
                        token.text(),
                        BindingKind::TypeParam,
                        scope,
                        token.text_range(),
                    );
                }
            }
            SyntaxKind::BRACES | SyntaxKind::ARG => {
                for child in spec.children() {
                    self.bind_type_param_spec(&child, scope);
                }
            }
            SyntaxKind::BINARY_EXPR | SyntaxKind::COMPARISON_EXPR => {
                let mut children = spec.children();
                if let Some(param) = children.next() {
                    self.bind_type_param_spec(&param, scope);
                }
                for bound in children {
                    self.walk_node(&bound, scope);
                }
            }
            _ => self.walk_node(spec, scope),
        }
    }

    /// `$x` and `$(expr)` in strings and commands: the payload is a read in
    /// the enclosing scope. The bare form holds a raw `IDENT` token.
    fn walk_interpolation(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for element in node.children_with_tokens() {
            match element {
                rowan::NodeOrToken::Token(token) if token.kind() == SyntaxKind::IDENT => {
                    self.record_token_read(&token, scope);
                }
                rowan::NodeOrToken::Node(child) => self.walk_node(&child, scope),
                _ => {}
            }
        }
    }

    /// `@name args...`: the final name component is a read in the macro
    /// namespace; arguments are ordinary expressions. A qualified name
    /// (`Base.@time`, `@Base.time`) instead reads its root qualifier as a
    /// value and records the whole chain as a qualified read — it must not
    /// resolve to a local macro of the same name.
    fn walk_macro_call(&mut self, node: &SyntaxNode, scope: ScopeId) {
        let call = MacroCall::cast(node.clone()).unwrap();
        if let Some(control) = self.model.control_macro(&call, scope) {
            if let Some(name) = call.name() {
                self.walk_macro_name(name.syntax(), scope);
            }
            if let ControlMacro::Block { body, .. } = control {
                match body {
                    ControlBody::Expr(_) => self.walk_node(body.syntax(), scope),
                    ControlBody::Assignment(_) => self.handle_assignment(body.syntax(), scope),
                }
            }
            return;
        }
        if self.testsets.contains(&node.text_range()) {
            self.walk_testset(&MacroCall::cast(node.clone()).unwrap(), scope);
            return;
        }
        for child in node.children() {
            if child.kind() == SyntaxKind::MACRO_NAME {
                self.walk_macro_name(&child, scope);
            } else {
                self.walk_macro_argument(&child, scope);
            }
        }
    }

    fn walk_macro_argument(&mut self, node: &SyntaxNode, scope: ScopeId) {
        if is_macro_kwarg(node) {
            for value in node.children().skip(1) {
                self.walk_node(&value, scope);
            }
        } else {
            self.walk_node(node, scope);
        }
    }

    fn walk_testset(&mut self, call: &MacroCall, scope: ScopeId) {
        if let Some(name) = call.name() {
            self.walk_macro_name(name.syntax(), scope);
        }
        let (headers, body) = testset_arguments(call).unwrap();
        if let Expr::ForExpr(loop_expr) = body {
            // Test wraps the loop in `let`, and evaluates its description
            // inside the loop where the iteration variables are visible.
            let local =
                self.push_scope(ScopeKind::Let, Some(scope), loop_expr.syntax().text_range());
            let inner = self.for_scope(loop_expr.syntax(), local);
            for header in headers {
                self.walk_macro_argument(header.syntax(), inner);
            }
            if let Some(body) = body_of(loop_expr.syntax()) {
                self.declare_in(&body, inner);
                self.walk_children(&body, inner);
            }
        } else {
            for header in headers {
                self.walk_macro_argument(header.syntax(), scope);
            }
            let local = if matches!(body, Expr::LetExpr(_)) {
                scope
            } else {
                self.push_scope(ScopeKind::Let, Some(scope), body.syntax().text_range())
            };
            self.declare_expression(body.syntax(), local);
            self.walk_node(body.syntax(), local);
        }
    }

    fn walk_macro_name(&mut self, name: &SyntaxNode, scope: ScopeId) {
        // Qualifier components are NAME nodes (`Base.@time`), a nested
        // field-access chain (`Base.Threads.@spawn` — two or more components
        // parse as one BINARY_EXPR), or the leading IDENT tokens of the
        // `@Base.time` form; the final IDENT is the macro's own name in each.
        let mut parts: Vec<(SmolStr, Option<SyntaxToken>)> = Vec::new();
        for element in name.children_with_tokens() {
            match element {
                rowan::NodeOrToken::Token(t) if t.kind() == SyntaxKind::IDENT => {
                    parts.push((SmolStr::new(t.text()), Some(t)));
                }
                rowan::NodeOrToken::Token(t) if t.kind() == SyntaxKind::STRING_PREFIX => {
                    let suffix = if name
                        .next_sibling()
                        .is_some_and(|arg| arg.kind() == SyntaxKind::CMD_LITERAL)
                    {
                        "_cmd"
                    } else {
                        "_str"
                    };
                    parts.push((SmolStr::new(format!("{}{suffix}", t.text())), Some(t)));
                }
                rowan::NodeOrToken::Node(n) if n.kind() == SyntaxKind::NAME => {
                    if let Some(t) = name_ident(&n) {
                        parts.push((SmolStr::new(t.text()), Some(t)));
                    }
                }
                rowan::NodeOrToken::Node(n) if n.kind() == SyntaxKind::BINARY_EXPR => {
                    if let Some((path, root)) = qualified_name_chain(&n) {
                        let root_token = name_ident(&root);
                        parts.extend(
                            path.into_iter()
                                .zip(std::iter::once(root_token).chain(std::iter::repeat(None))),
                        );
                    }
                }
                _ => {}
            }
        }
        let Some((macro_name, macro_token)) = parts.pop() else {
            return;
        };
        if parts.is_empty() {
            // Unqualified: a read in the macro namespace.
            let binding = self.resolve_macro_read(&macro_name, scope);
            if let Some(b) = binding {
                self.model.bindings[b.0 as usize].read = true;
            }
            if let Some(token) = macro_token {
                self.push_ident(
                    token.text(),
                    token.text_range(),
                    scope,
                    Access::Read,
                    true,
                    binding,
                );
            }
            return;
        }
        // Qualified: the root is an ordinary value read; the chain is a
        // qualified read in the macro namespace.
        if let Some(token) = &parts[0].1 {
            self.record_token_read(token, scope);
        }
        let mut path: Vec<SmolStr> = parts.into_iter().map(|(text, _)| text).collect();
        path.push(SmolStr::new(format!("@{macro_name}")));
        self.model.qualified_reads.push(QualifiedRead {
            path,
            range: name.text_range(),
            scope,
            is_macro: true,
        });
    }

    /// Quoted code is data, not evaluated here — except interpolations,
    /// which splice in values from the enclosing scope.
    fn walk_quoted(&mut self, node: &SyntaxNode, scope: ScopeId) {
        for child in node.children_with_tokens() {
            match child {
                rowan::NodeOrToken::Node(n) if n.kind() == SyntaxKind::INTERPOLATION => {
                    self.walk_node(&n, scope);
                }
                rowan::NodeOrToken::Node(n) => self.walk_quoted(&n, scope),
                // A name or operator quoted here references, by macro hygiene,
                // the enclosing module's binding, so mark any matching import
                // read. Keep it separate from evaluated identifier reads so
                // other resolution consumers continue to skip quoted code.
                rowan::NodeOrToken::Token(t)
                    if t.kind() == SyntaxKind::IDENT || t.kind().is_operator() =>
                {
                    let name = if node.kind() == SyntaxKind::MACRO_NAME
                        && macro_name_ident(node).as_ref() == Some(&t)
                    {
                        format!("@{}", t.text()).into()
                    } else {
                        SmolStr::new(t.text())
                    };
                    self.model.potential_import_reads.push((scope, name));
                    if let Some(b) = self.find_import(t.text(), scope) {
                        self.model.bindings[b.0 as usize].read = true;
                    }
                }
                rowan::NodeOrToken::Token(_) => {}
            }
        }
    }
}

/// LHS shapes that bind names (vs mutate-through-value targets, which the
/// declare phase must still scan for nested assignments).
fn is_binding_target(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::NAME
            | SyntaxKind::TUPLE_EXPR
            | SyntaxKind::BARE_TUPLE_EXPR
            | SyntaxKind::ARG
            | SyntaxKind::SPLAT_EXPR
            | SyntaxKind::PAREN_EXPR
            | SyntaxKind::TYPE_ANNOTATION
    )
}

pub(super) fn is_target_group(kind: SyntaxKind) -> bool {
    matches!(
        kind,
        SyntaxKind::TUPLE_EXPR
            | SyntaxKind::BARE_TUPLE_EXPR
            | SyntaxKind::PARAMETERS
            | SyntaxKind::ARG
            | SyntaxKind::SPLAT_EXPR
            | SyntaxKind::PAREN_EXPR
    )
}
