//! Hover (`textDocument/hover`).
//!
//! The symbol under the cursor is classified against the file's semantic model,
//! in the same three shapes name resolution uses:
//!
//! - a **qualified read** (`Base.map`, `Base.@time`) carries its whole module
//!   path, so the member resolves straight to a harvested module;
//! - an **ordinary occurrence** that binds locally shows the binding's kind (and,
//!   for a function/type/macro, its definition line);
//! - a **free read** resolves through the shared masking order
//!   ([`Resolver::resolve`]) to a workspace-package sibling, a `using`'d export,
//!   or a Base/Core symbol.
//!
//! Library symbols render their signature(s) and docstring as markdown. A
//! function shows its whole method group (multiple dispatch), capped so a
//! Base function with dozens of methods stays readable.

use std::panic::AssertUnwindSafe;
use std::path::Path;
use std::sync::Arc;

use lsp_types::{Hover, HoverContents, MarkupContent, MarkupKind, Position, Range};
use rowan::{TextRange, TextSize};
use smol_str::SmolStr;

use crate::incremental::Analysis;
use crate::index::{FunctionGroup, ModuleIndex, PackageIndex};
#[cfg(test)]
use crate::parser::parse;
use crate::parser::parse_with_options;
use crate::resolve::{
    ModulePath, Namespace, PackageSource, Resolution, Resolver, module_at, resolve_submodule,
};
use crate::semantic::{BindingId, BindingKind, SemanticModel};
use crate::text::{LineIndex, PositionEncoding, TextBuffer};

use super::render::{binding_detail, render_method, render_param, type_detail};

/// At most this many method signatures are listed for a function group; the rest
/// are summarized as a trailing count so a Base function stays readable.
const MAX_METHODS: usize = 10;

/// The hover for `text` at `position`, re-parsing it. Pure and unit-testable;
/// `packages` supplies the library (Base/Core and loaded packages).
pub fn compute_hover<P: PackageSource>(
    text: &str,
    position: Position,
    encoding: PositionEncoding,
    packages: &P,
) -> Option<Hover> {
    let model = SemanticModel::build(&parse_with_options(text, packages.syntax_options()).cst);
    let line_index = LineIndex::new(text);
    let offset = TextSize::new(line_index.position_to_byte(position, encoding) as u32);
    // The pure path has no file path to key workspace membership on; the live
    // server passes the workspace module through `hover_via_db`.
    hover_for(&model, packages, None, text, offset, &line_index, encoding)
}

/// Compute the hover off the snapshot's cached parse when the db's tracked buffer
/// for `path` still matches `text`; otherwise re-parse. A write racing the read
/// trips `salsa::Cancelled`, which also falls back to a fresh parse. Mirrors
/// [`completion_via_db`](super::completion::completion_via_db).
pub(crate) fn hover_via_db(
    snapshot: &Analysis,
    path: &Path,
    text: &TextBuffer,
    position: Position,
    encoding: PositionEncoding,
) -> Option<Hover> {
    let line_index = text.line_index();
    let offset = TextSize::new(line_index.position_to_byte(position, encoding) as u32);
    let cached = salsa::Cancelled::catch(AssertUnwindSafe(|| {
        let file = snapshot.lookup_file(path)?;
        if snapshot.file_text(file) != text {
            // The tracked input lags the live buffer; the cached model is stale.
            return None;
        }
        let model = snapshot.semantic_model(file);
        let workspace = snapshot.workspace_member(path);
        // The inner `Option` is the hover result (a cursor on nothing hoverable
        // is a legitimate `None`); the outer distinguishes that from a cache miss.
        Some(hover_for(
            model,
            snapshot,
            workspace,
            text,
            offset,
            &line_index,
            encoding,
        ))
    }));
    match cached {
        Ok(Some(hover)) => hover,
        // Cache miss (`Ok(None)`) or a racing write (`Err`): re-parse from text.
        Ok(None) | Err(_) => compute_hover(text, position, encoding, snapshot),
    }
}

/// Shared entry point for the fresh-parse and cached-model paths: `model` must be
/// the semantic model of exactly `text`.
#[allow(clippy::too_many_arguments)]
fn hover_for<P: PackageSource>(
    model: &SemanticModel,
    packages: &P,
    workspace: Option<(Arc<PackageIndex>, ModulePath)>,
    text: &str,
    offset: TextSize,
    line_index: &LineIndex,
    encoding: PositionEncoding,
) -> Option<Hover> {
    let embedded = super::documentation::DocumentationContext::at(model, offset)
        .and_then(|context| {
            let semantic_offset = context.attachment.target_range.start();
            context
                .embedded_julia()
                .map(|embedded| (embedded, semantic_offset))
        })
        .and_then(|(embedded, semantic_offset)| {
            let parsed = parse_with_options(embedded.text, packages.syntax_options());
            let embedded_model = SemanticModel::build(&parsed.cst);
            let nested = hover_content(
                &embedded_model,
                packages,
                workspace.clone(),
                embedded.text,
                embedded.offset,
            );
            let (value, range) = nested.or_else(|| {
                let ident = embedded_model.ident_at(embedded.offset)?;
                if ident.binding.is_some() {
                    return None;
                }
                let namespace = if ident.is_macro {
                    Namespace::Macro
                } else {
                    Namespace::Value
                };
                let value = render_free_read(
                    model,
                    packages,
                    workspace.clone(),
                    text,
                    &ident.name,
                    semantic_offset,
                    namespace,
                )?;
                Some((value, ident.range))
            })?;
            Some((value, embedded.source_range(range)?))
        });
    let (value, range) =
        embedded.or_else(|| hover_content(model, packages, workspace, text, offset))?;
    Some(Hover {
        contents: HoverContents::Markup(MarkupContent {
            kind: MarkupKind::Markdown,
            value,
        }),
        range: Some(to_range(range, line_index, encoding)),
    })
}

/// The markdown body and highlight range for the symbol at `offset`, or `None`
/// when nothing there resolves to a binding or a harvested symbol.
fn hover_content<P: PackageSource>(
    model: &SemanticModel,
    packages: &P,
    workspace: Option<(Arc<PackageIndex>, ModulePath)>,
    text: &str,
    offset: TextSize,
) -> Option<(String, TextRange)> {
    // A qualified name (`Foo.bar`, `Base.@time`) carries its whole module path.
    if let Some(q) = model
        .qualified_reads()
        .iter()
        .find(|q| q.range.contains_inclusive(offset))
    {
        let (name, module_path) = q.path.split_last()?;
        return Some((
            render_qualified_symbol(packages, workspace.as_ref(), module_path, name)?,
            q.range,
        ));
    }
    // An ordinary identifier occurrence: local when it binds, else a free read.
    if let Some(ident) = model.ident_at(offset) {
        if let Some(bid) = ident.binding {
            return Some((render_local(model, bid, text), ident.range));
        }
        let ns = if ident.is_macro {
            Namespace::Macro
        } else {
            Namespace::Value
        };
        return Some((
            render_free_read(model, packages, workspace, text, &ident.name, offset, ns)?,
            ident.range,
        ));
    }
    // A definition site (hovering a name in its own definition) is not an
    // occurrence, so it is found through the binding arena instead.
    if let Some(bid) = model.binding_at(offset) {
        let range = model.binding(bid).def_range;
        return Some((render_local(model, bid, text), range));
    }
    None
}

/// Render a free (non-local, non-qualified) read by resolving it through the
/// shared masking order to a `using`'d export or a Base/Core symbol.
fn render_free_read<P: PackageSource>(
    model: &SemanticModel,
    packages: &P,
    workspace: Option<(Arc<PackageIndex>, ModulePath)>,
    text: &str,
    name: &str,
    offset: TextSize,
    ns: Namespace,
) -> Option<String> {
    match Resolver::new(model, packages)
        .with_workspace(workspace.clone())
        .resolve(name, offset, ns)
    {
        // A binding the occurrence walk missed but resolution finds: still local.
        Resolution::Binding(bid) => Some(render_local(model, bid, text)),
        // A same-module sibling: render from the file's host module.
        Resolution::Workspace { module, name } => {
            let pkg = &workspace.as_ref()?.0;
            render_library_symbol(module_at(&pkg.root, &module)?, &name)
        }
        Resolution::System { module, name } | Resolution::Using { module, name } => {
            let path: ModulePath = module.split('.').map(SmolStr::new).collect();
            render_qualified_symbol(packages, workspace.as_ref(), &path, &name)
        }
        Resolution::WorkspaceImport {
            target: Some(target),
            ..
        } => {
            let (name, module_path) = target.split_last()?;
            render_qualified_symbol(packages, workspace.as_ref(), module_path, name)
        }
        Resolution::Script { .. }
        | Resolution::Ambiguous
        | Resolution::WorkspaceImport { .. }
        | Resolution::Unresolved => None,
    }
}

/// Render a library symbol with a resolved module path (`Foo.bar`), with
/// workspace methods extending it (`Foo.bar(x) = ...` harvested with `owner`)
/// merged into the rendered method group. The module walk is best-effort — an
/// unindexed target package still renders the extensions alone. Macro reads
/// and library macro/type/const hits render unchanged (extensions on a type
/// name are constructor methods; the type detail wins).
fn render_qualified_symbol<P: PackageSource>(
    packages: &P,
    workspace: Option<&(Arc<PackageIndex>, ModulePath)>,
    module_path: &[SmolStr],
    name: &str,
) -> Option<String> {
    let pkg = module_path.first().and_then(|head| {
        workspace
            .map(|(package, _)| package)
            .filter(|package| package.name == head.as_str())
            .cloned()
            .or_else(|| packages.package(head))
    });
    let module = pkg.as_ref().and_then(|pkg| {
        let rest: Vec<&str> = module_path[1..].iter().map(|s| s.as_str()).collect();
        resolve_submodule(&pkg.root, &rest)
    });
    let owner: Vec<&str> = module_path.iter().map(|s| s.as_str()).collect();
    let extensions = workspace
        .map(|(ws, _)| ws.root.extension_groups(&owner, name))
        .unwrap_or_default();
    if name.starts_with('@') || extensions.is_empty() {
        return render_library_symbol(module?, name);
    }
    if let Some(m) = module
        && (m.types.iter().any(|t| t.name == name) || m.consts.iter().any(|c| c.name == name))
    {
        return render_library_symbol(m, name);
    }
    let mut group = module
        .and_then(|m| library_function_group(m, name))
        .cloned()
        .unwrap_or_else(|| FunctionGroup {
            name: name.to_string(),
            owner: None,
            methods: Vec::new(),
            doc: None,
        });
    for ext in extensions {
        group.methods.extend(ext.methods.iter().cloned());
        if group.doc.is_none() {
            group.doc = ext.doc.clone();
        }
    }
    Some(markdown(
        &method_group(&group),
        group.doc.as_ref().map(|d| d.text.as_str()),
    ))
}

/// The function group `name` refers to in `module`: the bare group when one
/// exists — a qualified-extension group of the same name holds the *owner's*
/// methods — falling back to any name match so a module that only extends
/// still answers.
fn library_function_group<'m>(module: &'m ModuleIndex, name: &str) -> Option<&'m FunctionGroup> {
    module
        .functions
        .iter()
        .find(|f| f.name == name && f.owner.is_none())
        .or_else(|| module.functions.iter().find(|f| f.name == name))
}

/// Look `name` up among `module`'s defined symbols (macros for an `@` name, then
/// types, consts, functions) and render its signature(s) and docstring. Mirrors
/// the search order of completion's `enrich`.
fn render_library_symbol(module: &ModuleIndex, name: &str) -> Option<String> {
    if name.starts_with('@') {
        let m = module.macros.iter().find(|m| m.name == name)?;
        let mut head = m.name.clone();
        if !m.params.is_empty() {
            let ps: Vec<String> = m.params.iter().map(render_param).collect();
            head.push('(');
            head.push_str(&ps.join(", "));
            head.push(')');
        }
        return Some(markdown(&head, m.doc.as_ref().map(|d| d.text.as_str())));
    }
    if let Some(t) = module.types.iter().find(|t| t.name == name) {
        return Some(markdown(
            &type_detail(t),
            t.doc.as_ref().map(|d| d.text.as_str()),
        ));
    }
    if let Some(c) = module.consts.iter().find(|c| c.name == name) {
        let head = match &c.value_repr {
            Some(repr) => format!("{name} = {repr}"),
            None => name.to_string(),
        };
        return Some(markdown(&head, c.doc.as_ref().map(|d| d.text.as_str())));
    }
    if let Some(f) = library_function_group(module, name) {
        return Some(markdown(
            &method_group(f),
            f.doc.as_ref().map(|d| d.text.as_str()),
        ));
    }
    None
}

/// The method group of a function, one `name(signature)` per method up to
/// [`MAX_METHODS`], with any remainder summarized as a trailing comment.
fn method_group(group: &FunctionGroup) -> String {
    if group.methods.is_empty() {
        return group.name.clone();
    }
    let mut lines: Vec<String> = group
        .methods
        .iter()
        .take(MAX_METHODS)
        .map(|m| format!("{}{}", group.name, render_method(m)))
        .collect();
    let extra = group.methods.len().saturating_sub(MAX_METHODS);
    if extra > 0 {
        let plural = if extra == 1 { "" } else { "s" };
        lines.push(format!("# + {extra} more method{plural}"));
    }
    lines.join("\n")
}

/// Render a local binding: its definition line for a function/type/macro (the
/// signature the user wants), otherwise just its name, tagged with its kind.
fn render_local(model: &SemanticModel, bid: BindingId, text: &str) -> String {
    let binding = model.binding(bid);
    let code = match binding.kind {
        BindingKind::Function | BindingKind::Type | BindingKind::Macro => {
            definition_line(text, binding.def_range.start().into())
                .unwrap_or_else(|| binding.name.to_string())
        }
        _ => binding.name.to_string(),
    };
    let mut out = format!(
        "```julia\n{code}\n```\n\n*{}*",
        binding_detail(binding.kind)
    );
    if let Some(doc) = model
        .documentation_for_binding(bid)
        .find_map(|doc| match &doc.text {
            crate::ast::DocText::Static(text) => super::documentation::render(text.as_str()),
            crate::ast::DocText::Opaque(_) | crate::ast::DocText::Invalid(_) => None,
        })
    {
        append_documentation(&mut out, &doc);
    }
    out
}

/// The trimmed source line containing byte `offset` (the definition's first
/// line), or `None` when that line is blank.
fn definition_line(text: &str, offset: usize) -> Option<String> {
    let offset = offset.min(text.len());
    let start = text[..offset].rfind('\n').map(|i| i + 1).unwrap_or(0);
    let end = text[offset..]
        .find('\n')
        .map(|i| offset + i)
        .unwrap_or(text.len());
    let line = text[start..end].trim();
    (!line.is_empty()).then(|| line.to_string())
}

/// A `julia` code block for `code`, with `doc` (already markdown) below a rule.
fn markdown(code: &str, doc: Option<&str>) -> String {
    let mut out = format!("```julia\n{code}\n```");
    if let Some(doc) = doc.and_then(super::documentation::render) {
        append_documentation(&mut out, &doc);
    }
    out
}

fn append_documentation(out: &mut String, doc: &str) {
    out.push_str("\n\n---\n\n");
    out.push_str(doc);
}

fn to_range(range: TextRange, line_index: &LineIndex, encoding: PositionEncoding) -> Range {
    Range {
        start: line_index.byte_to_position(range.start().into(), encoding),
        end: line_index.byte_to_position(range.end().into(), encoding),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    use crate::incremental::IncrementalDatabase;
    use crate::index::model::{DefLocation, ExportedName, PackageIndex, Span, Visibility};
    use crate::index::{
        ConstDef, Docstring, FunctionGroup, MacroDef, Method, Param, TypeDef, TypeExpr, TypeKind,
    };

    fn loc() -> DefLocation {
        DefLocation {
            file: "src/x.jl".into(),
            range: Span { start: 0, end: 0 },
        }
    }

    fn doc(text: &str) -> Option<Docstring> {
        Some(Docstring {
            text: text.to_string(),
            loc: loc(),
        })
    }

    fn module(name: &str, exports: &[&str]) -> ModuleIndex {
        ModuleIndex {
            name: name.to_string(),
            bare: false,
            loc: loc(),
            doc: None,
            exports: exports
                .iter()
                .map(|n| ExportedName {
                    name: n.to_string(),
                    visibility: Visibility::Exported,
                    loc: loc(),
                })
                .collect(),
            functions: Vec::new(),
            types: Vec::new(),
            consts: Vec::new(),
            macros: Vec::new(),
            submodules: Vec::new(),
            usings: Vec::new(),
            imported_names: Vec::new(),
            import_paths: Default::default(),
            globals: Default::default(),
        }
    }

    fn package(root: ModuleIndex) -> Arc<PackageIndex> {
        Arc::new(PackageIndex {
            name: root.name.clone(),
            root,
            members: Vec::new(),
            member_modules: Default::default(),
            diagnostics: Vec::new(),
        })
    }

    fn library(pkgs: Vec<Arc<PackageIndex>>) -> BTreeMap<String, Arc<PackageIndex>> {
        pkgs.into_iter().map(|p| (p.name.clone(), p)).collect()
    }

    fn method(params: &[&str]) -> Method {
        Method {
            params: params
                .iter()
                .map(|p| Param {
                    name: Some(p.to_string()),
                    type_annotation: None,
                    default: None,
                    is_vararg: false,
                    is_opaque: false,
                })
                .collect(),
            keyword_params: Vec::new(),
            type_args: Vec::new(),
            where_clauses: Vec::new(),
            return_type: None,
            has_body: true,
            is_generated: false,
            doc: None,
            loc: loc(),
        }
    }

    /// The hover markdown at the position just past `needle` in `src`.
    fn hover_at(
        src: &str,
        needle: &str,
        lib: &BTreeMap<String, Arc<PackageIndex>>,
    ) -> Option<String> {
        let offset = src.find(needle).unwrap() + needle.len();
        let line_index = LineIndex::new(src);
        let position = line_index.byte_to_position(offset, PositionEncoding::Utf16);
        compute_hover(src, position, PositionEncoding::Utf16, lib).map(|h| match h.contents {
            HoverContents::Markup(m) => m.value,
            _ => panic!("expected markup hover"),
        })
    }

    /// The hover markdown for `src` just past `needle`, resolving free reads
    /// against `workspace` (the enclosing package's module).
    fn hover_ws(src: &str, needle: &str, workspace: Arc<PackageIndex>) -> Option<String> {
        let model = SemanticModel::build(&parse(src).cst);
        let offset = TextSize::new((src.find(needle).unwrap() + needle.len()) as u32);
        let lib: BTreeMap<String, Arc<PackageIndex>> = BTreeMap::new();
        hover_content(&model, &lib, Some((workspace, Vec::new())), src, offset)
            .map(|(value, _)| value)
    }

    #[test]
    fn workspace_sibling_shows_its_signature() {
        // `sibling` is a top-level function of the enclosing workspace package,
        // defined in another file: hover renders its method signature.
        let root = ModuleIndex {
            functions: vec![FunctionGroup {
                name: "sibling".to_string(),
                owner: None,
                methods: vec![method(&["x"])],
                doc: doc("a sibling function"),
            }],
            ..module("MyPkg", &[])
        };
        let value = hover_ws("sibling(1)", "sibling", package(root)).unwrap();
        assert!(value.contains("sibling"), "{value}");
        assert!(value.contains("a sibling function"), "{value}");
    }

    #[test]
    fn sibling_nested_using_renders_the_type_declaration() {
        let mut creatures = crate::index::harvest_tree(
            &parse("module Types\nexport Animal\n\"An animal.\"\nabstract type Animal end\nend\n")
                .cst,
        );
        creatures.name = "Creatures".into();
        let lib = library(vec![package(creatures)]);
        let mut workspace = crate::index::harvest_tree(
            &parse(
                "using Creatures.Types\nfor op in (:Animal,)\n    @eval ($op)(x::Int) = x\nend\n",
            )
            .cst,
        );
        workspace.name = "MyPkg".into();
        let workspace = package(workspace);
        for src in ["Animal(1)", "struct Dog <: Animal end"] {
            let model = SemanticModel::build(&parse(src).cst);
            let offset = TextSize::new((src.find("Animal").unwrap() + 3) as u32);
            let (value, _) = hover_content(
                &model,
                &lib,
                Some((Arc::clone(&workspace), Vec::new())),
                src,
                offset,
            )
            .expect("the sibling using supplies the type's hover");
            assert!(value.contains("abstract type Animal"), "{value}");
            assert!(value.contains("An animal."), "{value}");
        }
    }

    #[test]
    fn local_parameter_shows_kind() {
        let lib = library(vec![]);
        let value = hover_at("function f(abc)\n    abc\nend", "    ab", &lib).unwrap();
        assert!(value.contains("abc"), "{value}");
        assert!(value.contains("*parameter*"), "{value}");
    }

    #[test]
    fn local_function_shows_signature() {
        let lib = library(vec![]);
        // Hover the call site of a function defined in the same file.
        let value = hover_at(
            "function greet(a, b)\n    a + b\nend\ngreet(1, 2)",
            "gre",
            &lib,
        )
        .unwrap();
        assert!(value.contains("function greet(a, b)"), "{value}");
        assert!(value.contains("*function*"), "{value}");
    }

    #[test]
    fn local_function_shows_decoded_documentation() {
        let lib = library(vec![]);
        let value = hover_at(
            "\"A decoded\\n**docstring**.\"\ngreet(name) = name\nresult = greet(\"Ada\")",
            "result = gre",
            &lib,
        )
        .unwrap();
        assert!(value.contains("A decoded\n**docstring**."), "{value}");
    }

    #[test]
    fn embedded_julia_has_hover() {
        let lib = library(vec![]);
        let value = hover_at(
            concat!(
                "\"\"\"\n",
                "```julia\n",
                "example_value = 1\n",
                "answer = example_value\n",
                "```\n",
                "\"\"\"\n",
                "f() = 1\n",
            ),
            "answer = example_va",
            &lib,
        )
        .unwrap();
        assert!(value.contains("example_value"), "{value}");
        assert!(value.contains("*global*"), "{value}");
    }

    #[test]
    fn embedded_julia_hover_sees_the_documented_file_scope() {
        let lib = library(vec![]);
        let value = hover_at(
            concat!(
                "\"\"\"\n",
                "```julia\n",
                "answer = greet(\"Ada\")\n",
                "```\n",
                "\"\"\"\n",
                "greet(name) = name\n",
            ),
            "answer = gre",
            &lib,
        )
        .unwrap();
        assert!(value.contains("greet(name) = name"), "{value}");
    }

    #[test]
    fn library_function_shows_method_group_and_docstring() {
        let mut base = module("Base", &["map"]);
        base.functions.push(FunctionGroup {
            name: "map".into(),
            owner: None,
            methods: vec![method(&["f", "iter"]), method(&["f", "A"])],
            doc: doc("Transform collection `iter` by applying `f`."),
        });
        let lib = library(vec![package(base)]);
        let value = hover_at("map(sin, xs)", "ma", &lib).unwrap();
        assert!(value.contains("map(f, iter)"), "{value}");
        assert!(value.contains("map(f, A)"), "{value}");
        assert!(value.contains("Transform collection"), "{value}");
    }

    #[test]
    fn method_group_is_capped_with_a_count() {
        let mut base = module("Base", &["f"]);
        base.functions.push(FunctionGroup {
            name: "f".into(),
            owner: None,
            methods: (0..15).map(|_| method(&["x"])).collect(),
            doc: None,
        });
        let lib = library(vec![package(base)]);
        let value = hover_at("f(1)", "f", &lib).unwrap();
        assert_eq!(value.matches("f(x)").count(), MAX_METHODS);
        assert!(value.contains("# + 5 more methods"), "{value}");
    }

    #[test]
    fn library_type_shows_definition() {
        let mut base = module("Base", &["Dict"]);
        base.types.push(TypeDef {
            name: "Dict".into(),
            kind: TypeKind::Struct { mutable: true },
            type_params: Vec::new(),
            supertype: Some(TypeExpr::Name {
                path: vec!["AbstractDict".into()],
            }),
            fields: Vec::new(),
            doc: doc("A hash table."),
            loc: loc(),
        });
        let lib = library(vec![package(base)]);
        let value = hover_at("Dict()", "Di", &lib).unwrap();
        assert!(
            value.contains("mutable struct Dict <: AbstractDict"),
            "{value}"
        );
        assert!(value.contains("A hash table."), "{value}");
    }

    #[test]
    fn library_type_hover_precedes_constructors() {
        for constructor in [
            "for op in (:Animal,)\n    @eval ($op)(x::Int) = x\nend\n",
            "Animal(x::Int) = x\n",
        ] {
            let parsed = parse(&format!(
                "export Animal\n\"An animal.\"\nabstract type Animal end\n{constructor}"
            ));
            assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
            let mut creatures = crate::index::harvest_tree(&parsed.cst);
            let constructors = creatures
                .functions
                .iter()
                .find(|f| f.name == "Animal")
                .unwrap();
            assert_eq!(constructors.methods.len(), 1);
            creatures.name = "Creatures".into();
            let lib = library(vec![package(creatures)]);

            for (src, needle) in [
                ("using Creatures\nx::Animal", "x::Ani"),
                ("x::Creatures.Animal", "Creatures.Ani"),
                ("using Creatures\nAnimal(1)", "Ani"),
            ] {
                let value = hover_at(src, needle, &lib).unwrap();
                assert!(value.contains("abstract type Animal"), "{value}");
                assert!(value.contains("An animal."), "{value}");
            }

            let mut workspace =
                crate::index::harvest_tree(&parse("Creatures.Animal(x::String) = x\n").cst);
            workspace.name = "MyPkg".into();
            let value = hover_with_library(
                "x::Creatures.Animal",
                "Creatures.Ani",
                &lib,
                package(workspace),
            )
            .unwrap();
            assert!(value.contains("abstract type Animal"), "{value}");
            assert!(value.contains("An animal."), "{value}");
        }
    }

    #[test]
    fn library_alias_hover_precedes_generated_constructors() {
        let parsed = parse(concat!(
            "export Alias\n",
            "\"An integer vector.\"\n",
            "const Alias = Vector{Int}\n",
            "for op in (:Alias,)\n",
            "    @eval ($op)(x::Int) = x\n",
            "end\n",
        ));
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let mut aliases = crate::index::harvest_tree(&parsed.cst);
        assert_eq!(aliases.functions.len(), 1);
        aliases.name = "Aliases".into();
        let lib = library(vec![package(aliases)]);
        for (src, needle) in [
            ("using Aliases\nx::Alias", "x::Ali"),
            ("x::Aliases.Alias", "Aliases.Ali"),
            ("using Aliases\nAlias(1)", "\nAli"),
        ] {
            let value = hover_at(src, needle, &lib).unwrap();
            assert!(value.contains("Alias = Vector{Int}"), "{value}");
            assert!(value.contains("An integer vector."), "{value}");
        }
        let mut workspace =
            crate::index::harvest_tree(&parse("Aliases.Alias(x::String) = x\n").cst);
        workspace.name = "MyPkg".into();
        let value = hover_with_library("x::Aliases.Alias", "Aliases.Ali", &lib, package(workspace))
            .unwrap();
        assert!(value.contains("Alias = Vector{Int}"), "{value}");
        assert!(value.contains("An integer vector."), "{value}");
    }

    #[test]
    fn library_macro_shows_at_name() {
        let mut base = module("Base", &["@time"]);
        base.macros.push(MacroDef {
            name: "@time".into(),
            params: vec![Param {
                name: Some("expr".into()),
                type_annotation: None,
                default: None,
                is_vararg: false,
                is_opaque: false,
            }],
            doc: doc("Time an expression."),
            loc: loc(),
        });
        let lib = library(vec![package(base)]);
        let value = hover_at("@time f()", "@ti", &lib).unwrap();
        assert!(value.contains("@time(expr)"), "{value}");
        assert!(value.contains("Time an expression."), "{value}");
    }

    #[test]
    fn qualified_read_resolves_member() {
        let mut root = module("LinearAlgebra", &[]);
        root.functions.push(FunctionGroup {
            name: "norm".into(),
            owner: None,
            methods: vec![method(&["x"])],
            doc: doc("The norm."),
        });
        let lib = library(vec![package(root)]);
        let value = hover_at("LinearAlgebra.norm(v)", "LinearAlgebra.no", &lib).unwrap();
        assert!(value.contains("norm(x)"), "{value}");
        assert!(value.contains("The norm."), "{value}");
    }

    /// [`hover_ws`] with a library map too, for reads that merge extension methods.
    fn hover_with_library(
        src: &str,
        needle: &str,
        lib: &BTreeMap<String, Arc<PackageIndex>>,
        workspace: Arc<PackageIndex>,
    ) -> Option<String> {
        let model = SemanticModel::build(&parse(src).cst);
        let offset = TextSize::new((src.find(needle).unwrap() + needle.len()) as u32);
        hover_content(&model, lib, Some((workspace, Vec::new())), src, offset)
            .map(|(value, _)| value)
    }

    /// A workspace package whose root holds one `Base.show` extension group.
    fn extending_workspace() -> Arc<PackageIndex> {
        let root = ModuleIndex {
            functions: vec![FunctionGroup {
                name: "show".to_string(),
                owner: Some(vec!["Base".to_string()]),
                methods: vec![method(&["io", "x"])],
                doc: None,
            }],
            ..module("MyPkg", &[])
        };
        package(root)
    }

    #[test]
    fn library_read_merges_workspace_extension_methods() {
        let mut base = module("Base", &["show"]);
        base.functions.push(FunctionGroup {
            name: "show".into(),
            owner: None,
            methods: vec![method(&["io"])],
            doc: doc("Write a representation."),
        });
        let lib = library(vec![package(base)]);
        for source in ["Base.show(io, 2)", "show(io, 2)", "using Base\nshow(io, 2)"] {
            let value = hover_with_library(source, "sh", &lib, extending_workspace()).unwrap();
            assert!(value.contains("show(io)"), "{source}: {value}");
            assert!(value.contains("show(io, x)"), "{source}: {value}");
            assert!(
                value.contains("Write a representation."),
                "{source}: {value}"
            );
        }
    }

    #[test]
    fn sibling_import_renders_an_extension_defined_through_an_alias() {
        let mut base = module("Base", &["show"]);
        base.functions.push(FunctionGroup {
            name: "show".into(),
            owner: None,
            methods: vec![method(&["io"])],
            doc: None,
        });
        let lib = library(vec![package(base)]);
        let mut root = crate::index::harvest_tree(
            &parse("import Base: show as display_it\nimport Base as B\nB.show(io, x) = 1\n").cst,
        );
        root.name = "MyPkg".into();
        for source in ["display_it(io, 2)", "show(io, 2)"] {
            let value =
                hover_with_library(source, &source[..2], &lib, package(root.clone())).unwrap();
            assert!(value.contains("show(io)"), "{value}");
            assert!(value.contains("show(io, x)"), "{value}");
        }
    }

    #[test]
    fn qualified_read_renders_extensions_without_the_target_package() {
        // No `Base` index loaded: the extension methods still render alone.
        let lib = library(vec![]);
        let value =
            hover_with_library("Base.show(io, 2)", "Base.sh", &lib, extending_workspace()).unwrap();
        assert!(value.contains("show(io, x)"), "{value}");
    }

    #[test]
    fn const_shows_value() {
        let mut base = module("Base", &["pi"]);
        base.consts.push(ConstDef {
            name: "pi".into(),
            value_repr: Some("3.14159".into()),
            doc: doc("The constant pi."),
            loc: loc(),
        });
        let lib = library(vec![package(base)]);
        let value = hover_at("pi", "p", &lib).unwrap();
        assert!(value.contains("pi = 3.14159"), "{value}");
    }

    #[test]
    fn unresolved_name_has_no_hover() {
        let lib = library(vec![]);
        assert!(hover_at("unknown_symbol", "unk", &lib).is_none());
    }

    #[test]
    fn hover_via_db_matches_compute_and_falls_back() {
        let path = Path::new("/work/a.jl");
        let mut base = module("Base", &["map"]);
        base.functions.push(FunctionGroup {
            name: "map".into(),
            owner: None,
            methods: vec![method(&["f", "iter"])],
            doc: doc("Map."),
        });
        let lib = library(vec![package(base)]);
        let buffer = "map(sin, xs)\n";
        let position = {
            let li = LineIndex::new(buffer);
            li.byte_to_position(1, PositionEncoding::Utf8)
        };
        let expected = compute_hover(buffer, position, PositionEncoding::Utf8, &lib);
        assert!(expected.is_some());

        let mut db = IncrementalDatabase::default();
        db.set_library_packages(lib.clone());
        db.upsert_file(path, buffer.to_string());

        // Cache hit: tracked text equals the live buffer.
        assert_eq!(
            hover_via_db(
                &db.snapshot(),
                path,
                &TextBuffer::new(buffer.to_string()),
                position,
                PositionEncoding::Utf8
            ),
            expected
        );
        // Stale buffer: the tracked text differs, so it re-parses `other`.
        let other = "xs\n";
        assert_eq!(
            hover_via_db(
                &db.snapshot(),
                path,
                &TextBuffer::new(other.to_string()),
                position,
                PositionEncoding::Utf8
            ),
            compute_hover(other, position, PositionEncoding::Utf8, &db.snapshot())
        );
    }
}
