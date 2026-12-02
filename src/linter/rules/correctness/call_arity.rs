//! `call-arity`: a call no visible method of the function can accept.
//!
//! A call whose positional count falls outside every method's accepted range,
//! or that passes a keyword no positionally-matching method declares, raises
//! `MethodError` (or `UndefKeywordError`) the moment it runs. The method
//! table is assembled from the same tiers name resolution walks: a fresh
//! harvest of the file's own tree (so same-file definitions stay current
//! between saves), the enclosing workspace package's index, and — for names
//! that resolve to a `using`'d export or Base/Core — the harvested library.
//!
//! Julia's open method tables make "which methods exist?" undecidable for a
//! file in isolation, so every unknown *weakens* findings instead of
//! inventing them. The file and workspace contribute an over-approximation of
//! same-name groups. For library calls, the declaring module must supply
//! harvested signatures, and loaded libraries can contribute extensions. The
//! baked-in Base/Core snapshot contains only export names, so calls stay silent
//! even when the workspace adds methods.
//!
//! The whole file is skipped when it calls an unmodeled `eval`/`@eval`, `include`s
//! anything without a workspace context (or with a dynamic path), or
//! `using`s a module the library cannot resolve — in each case methods may
//! exist that the model cannot see. A single call is skipped when it splats
//! positional arguments, carries a `do` block (an invisible leading function
//! argument), sits inside a macro call or quoted code, targets anything but
//! a bare function name (constructors, callable values, qualified and
//! operator callees), or reaches a group with a bodyless `function f end`
//! placeholder (methods live elsewhere by design) or generated methods (other
//! overloads may evade the harvest).
//!
//! Off by default for loose files, like `undefined-name`: a bare file may be
//! an `include`d fragment whose siblings add methods. Workspace package files
//! enable the rule by default. Self-contained files can opt in with
//! `[lint] extend-select = ["call-arity"]`.

use crate::ast::AstToken;
use crate::index::model::{ExtensionIndex, FunctionGroup, Method, ModuleIndex, PackageIndex};
use crate::linter::diagnostic::Diagnostic;
use crate::linter::rules::matchers::{self, CallShape};
use crate::linter::rules::{Example, Rule, RuleContext};
use crate::resolve::{Namespace, Resolution, library_function_owner};
use crate::semantic::BindingKind;
use crate::syntax::SyntaxKind;
use smol_str::SmolStr;
use std::cell::OnceCell;
use std::collections::HashSet;
use std::sync::Arc;

pub struct CallArity;

/// Names every module defines implicitly. Their per-module methods are
/// invisible to the harvest, so a library group would misjudge them.
const MODULE_IMPLICIT: &[&str] = &["eval", "include", "new", "ccall"];

impl Rule for CallArity {
    fn id(&self) -> &'static str {
        "call-arity"
    }

    fn default_enabled(&self) -> bool {
        // An included fragment's siblings may define additional methods.
        false
    }

    fn description(&self) -> &'static str {
        "Report a call when no known method accepts its number of positional arguments or its \
         keyword names. Such calls raise `MethodError`.\n\n\
         Fatou checks methods in the file, workspace package, and indexed libraries. It skips \
         calls when the available methods or arguments are uncertain, including splatted calls, \
         do blocks, constructors, and callable values.\n\n\
         Enabled by default for workspace package files. Other files require explicit selection \
         because methods may be defined in sibling files."
    }

    fn examples(&self) -> &'static [Example] {
        &[Example {
            caption: "`half` has no two-argument method:",
            source: "half(x) = x / 2\n\nhalf(3, 4)\n",
        }]
    }

    fn check_file(&self, ctx: &RuleContext<'_>, sink: &mut Vec<Diagnostic>) {
        // Script globals establish names, not a complete cross-file method
        // table. An included file may extend a function declared in this one.
        if ctx.scripts.is_some() {
            return;
        }
        // No resolution context, an unresolvable whole-module `using`, `eval`,
        // or an unfollowable `include`: all four leave the file unanswerable
        // (see `RuleContext::trusts_resolution`).
        if !ctx.trusts_resolution() {
            return;
        }
        let (Some(resolution), Some(resolver)) = (&ctx.resolution, ctx.resolver()) else {
            return;
        };

        let scan = ctx.file_scan();
        let file_index = ctx.file_index();
        let workspace_root = resolution.workspace.as_ref().map(|(pkg, _)| &pkg.root);
        let library = library_packages(ctx, workspace_root, resolution.packages);
        let extension_indexes = OnceCell::new();

        for node in ctx.root.descendants() {
            if node.kind() != SyntaxKind::CALL_EXPR {
                continue;
            }
            if scan.in_skipped(node.text_range()) {
                continue;
            }
            // A definition's signature is a `CALL_EXPR` too — declaring
            // parameters, not passing arguments.
            let Some(call) = matchers::call_expr(&node) else {
                continue;
            };
            let Some(ident) = call.callee_ident() else {
                continue;
            };
            let name = ident.text();
            if MODULE_IMPLICIT.contains(&name) {
                continue;
            }
            let site = CallShape::of(&call);
            // A positional splat leaves the count unknown; a `do` block passes
            // a leading function argument the argument list does not show.
            if site.positional_open || site.do_block {
                continue;
            }

            // Use the resolution tier to decide which trees can contribute
            // methods. Local and workspace bindings keep their own arity.
            let offset = node.text_range().start();
            let mut table = MethodTable::default();
            match resolver.resolve(name, offset, Namespace::Value) {
                Resolution::Binding(id) => {
                    let binding = ctx.model.binding(id);
                    if binding.kind != BindingKind::Function {
                        continue;
                    }
                    // A local `function` (a closure) never reaches a harvest.
                    if !ctx.model.scope(binding.scope).kind.is_global() {
                        continue;
                    }
                }
                Resolution::Workspace { .. } => {
                    if resolver
                        .workspace_module_at(offset)
                        .is_some_and(|module| module.globals.iter().any(|global| global == name))
                    {
                        continue;
                    }
                }
                Resolution::Using { module, .. } | Resolution::System { module, .. } => {
                    let path = module.split('.').map(SmolStr::new).collect();
                    let Some(function) =
                        library_function_owner(resolution.packages, path, name.into())
                    else {
                        continue;
                    };
                    // The declaration anchors the table. Extension methods
                    // can then contribute through any known re-export.
                    table.collect_module(&function.declaration, &function.targets[0].1);
                    if table.incomplete || table.arities.is_empty() {
                        continue;
                    }
                    let provider = &function.declaration.pkg;
                    let (library_indexes, project_index) = extension_indexes.get_or_init(|| {
                        let libraries: Vec<_> = library
                            .iter()
                            .map(|pkg| (pkg, ExtensionIndex::new([&pkg.root])))
                            .collect();
                        let project =
                            ExtensionIndex::new(workspace_root.into_iter().chain([file_index]));
                        (libraries, project)
                    });
                    let provider_index = library_indexes
                        .iter()
                        .find(|(pkg, _)| Arc::ptr_eq(pkg, provider));
                    for (path, member) in &function.targets {
                        let owner: Vec<_> = path.iter().map(SmolStr::as_str).collect();
                        for (_, index) in library_indexes
                            .iter()
                            .filter(|(pkg, _)| pkg.name != provider.name)
                            .chain(provider_index)
                        {
                            for group in index.groups(&owner, member) {
                                table.collect_group(group);
                            }
                        }
                        // A re-export can lead to a provider the file and its
                        // workspace did not load directly.
                        if provider_index.is_none() {
                            for group in provider.root.extension_groups(&owner, member) {
                                table.collect_group(group);
                            }
                        }
                        for group in project_index.groups(&owner, member) {
                            table.collect_group(group);
                        }
                    }
                }
                // An explicit import can extend an external function through
                // an unqualified method definition.
                Resolution::WorkspaceImport { .. }
                | Resolution::Script { .. }
                | Resolution::Ambiguous => continue,
                Resolution::Unresolved => continue, // `undefined-name`'s business
            }
            table.collect(file_index, name);
            if let Some(root) = workspace_root {
                table.collect(root, name);
            }
            if table.incomplete || table.arities.is_empty() {
                continue;
            }

            let arities = table.arities;
            let count = site.positional.len();
            if !arities.iter().any(|arity| arity.admits(count)) {
                let plural = if count == 1 { "" } else { "s" };
                let accepted = render_accepted(&arities);
                sink.push(Diagnostic::new(
                    self.id(),
                    node.text_range(),
                    format!(
                        "no method of `{name}` takes {count} positional \
                         argument{plural} (methods accept {accepted})"
                    ),
                ));
                continue;
            }
            if site.keyword_open {
                continue;
            }
            for keyword in &site.keywords {
                let kw = keyword.name.text();
                let unknown = arities
                    .iter()
                    .filter(|arity| arity.admits(count))
                    .all(|a| !a.kw_open && !a.kws.iter().any(|k| k == kw));
                if unknown {
                    sink.push(Diagnostic::new(
                        self.id(),
                        keyword.name.syntax().text_range(),
                        format!(
                            "no matching method of `{name}` accepts the keyword argument `{kw}`"
                        ),
                    ));
                }
            }
        }
    }
}

/// Libraries loaded by this source and its workspace. A load anywhere in the
/// package can make extensions available to calls in sibling files.
fn library_packages(
    ctx: &RuleContext<'_>,
    workspace: Option<&ModuleIndex>,
    packages: &dyn crate::resolve::PackageSource,
) -> Vec<Arc<PackageIndex>> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut add = |name: &str| {
        if seen.insert(name.to_string())
            && let Some(pkg) = packages.package(name)
        {
            out.push(pkg);
        }
    };
    add("Base");
    add("Core");
    for load in ctx.model.module_loads() {
        if load.path.leading_dots == 0
            && !load.path.interpolated
            && let Some(first) = load.path.components.first()
        {
            add(first);
        }
    }
    let mut modules: Vec<_> = workspace.into_iter().collect();
    while let Some(module) = modules.pop() {
        for path in module.import_paths.values() {
            if let Some(name) = path.first() {
                add(name);
            }
        }
        for using in &module.usings {
            if using.leading_dots == 0
                && let Some(name) = using.components.first()
            {
                add(name);
            }
        }
        modules.extend(&module.submodules);
    }
    out
}

/// The unioned method set for one name, with the guards that void it.
#[derive(Default)]
struct MethodTable {
    arities: Vec<Arity>,
    /// Constructors, placeholders, generated methods, and opaque parameter
    /// macros can all admit calls beyond the harvested arities.
    incomplete: bool,
}

impl MethodTable {
    /// Union every same-name group in `module`'s tree, owners included — a
    /// qualified extension in any nested module adds a method globally.
    fn collect(&mut self, module: &ModuleIndex, name: &str) {
        for group in module.functions.iter().filter(|g| g.name == name) {
            self.collect_group(group);
        }
        if module.types.iter().any(|t| t.name == name) {
            self.incomplete = true;
        }
        for sub in &module.submodules {
            self.collect(sub, name);
        }
    }
    fn collect_module(&mut self, module: &ModuleIndex, name: &str) {
        for group in module
            .functions
            .iter()
            .filter(|g| g.owner.is_none() && g.name == name)
        {
            self.collect_group(group);
        }
    }

    fn collect_group(&mut self, group: &FunctionGroup) {
        for method in &group.methods {
            if !method.has_body
                || method.is_generated
                || method
                    .params
                    .iter()
                    .chain(&method.keyword_params)
                    .any(|param| param.is_opaque)
            {
                self.incomplete = true;
                return;
            }
            self.arities.push(Arity::of(method));
        }
    }
}

/// One method's accepted shape: the positional range and the keyword names.
struct Arity {
    min: usize,
    /// `None` for a vararg method (no upper bound).
    max: Option<usize>,
    kws: Vec<String>,
    /// Accepts any keyword: a `kwargs...` slurp or an unnamed keyword
    /// parameter the harvest could not name.
    kw_open: bool,
}

impl Arity {
    fn of(method: &Method) -> Self {
        let min = method
            .params
            .iter()
            .take_while(|p| p.default.is_none() && !p.is_vararg)
            .count();
        let max = if method.params.iter().any(|p| p.is_vararg) {
            None
        } else {
            Some(method.params.len())
        };
        let kw_open = method
            .keyword_params
            .iter()
            .any(|p| p.is_vararg || p.name.is_none());
        let kws = method
            .keyword_params
            .iter()
            .filter_map(|p| p.name.clone())
            .collect();
        Arity {
            min,
            max,
            kws,
            kw_open,
        }
    }

    fn admits(&self, positional: usize) -> bool {
        self.min <= positional && self.max.is_none_or(|max| positional <= max)
    }
}

/// Render the accepted positional counts compactly: `1`, `1-2`, `2+`, merged
/// across methods and joined with commas.
fn render_accepted(arities: &[Arity]) -> String {
    let mut ranges: Vec<(usize, Option<usize>)> = arities.iter().map(|a| (a.min, a.max)).collect();
    ranges.sort_by_key(|r| (r.0, r.1.is_none(), r.1));
    let mut merged: Vec<(usize, Option<usize>)> = Vec::new();
    for (min, max) in ranges {
        match merged.last_mut() {
            // Extend the open or adjacent/overlapping previous range.
            Some((_, prev_max)) if prev_max.is_none_or(|pm| min <= pm + 1) => {
                *prev_max = match (*prev_max, max) {
                    (None, _) | (_, None) => None,
                    (Some(a), Some(b)) => Some(a.max(b)),
                };
            }
            _ => merged.push((min, max)),
        }
    }
    let parts: Vec<String> = merged
        .into_iter()
        .map(|(min, max)| match max {
            None => format!("{min}+"),
            Some(max) if max == min => format!("{min}"),
            Some(max) => format!("{min}-{max}"),
        })
        .collect();
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::index::harvest_tree;
    use crate::index::model::{
        DefLocation, ExportedName, ModuleIndex, PackageIndex, Param, Span, Visibility,
    };
    use crate::linter::rules::ResolutionContext;
    use crate::semantic::SemanticModel;
    use std::collections::BTreeMap;
    use std::sync::Arc;

    fn loc() -> DefLocation {
        DefLocation {
            file: "src/x.jl".into(),
            range: Span { start: 0, end: 0 },
        }
    }

    fn positional(n: usize) -> Vec<Param> {
        (0..n)
            .map(|i| Param {
                name: Some(format!("x{i}")),
                ..Param::default()
            })
            .collect()
    }

    fn method(params: Vec<Param>) -> Method {
        Method {
            params,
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

    fn module_named(name: &str) -> ModuleIndex {
        ModuleIndex {
            name: name.to_string(),
            bare: false,
            loc: loc(),
            doc: None,
            exports: Vec::new(),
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

    /// A Base index exporting `name` with one `arity`-positional method.
    fn base_with(name: &str, arity: usize) -> BTreeMap<String, Arc<PackageIndex>> {
        let mut root = module_named("Base");
        root.exports.push(ExportedName {
            name: name.to_string(),
            visibility: Visibility::Exported,
            loc: loc(),
        });
        root.functions.push(FunctionGroup {
            name: name.to_string(),
            owner: None,
            methods: vec![method(positional(arity))],
            doc: None,
        });
        let pkg = PackageIndex {
            name: "Base".to_string(),
            root,
            members: Vec::new(),
            member_modules: Default::default(),
            diagnostics: Vec::new(),
        };
        BTreeMap::from([("Base".to_string(), Arc::new(pkg))])
    }

    /// A workspace package whose root holds `groups`.
    fn workspace(groups: Vec<FunctionGroup>) -> Arc<PackageIndex> {
        let mut root = module_named("MyPkg");
        root.functions = groups;
        Arc::new(PackageIndex {
            name: "MyPkg".to_string(),
            root,
            members: Vec::new(),
            member_modules: Default::default(),
            diagnostics: Vec::new(),
        })
    }

    fn messages(
        src: &str,
        packages: &BTreeMap<String, Arc<PackageIndex>>,
        ws: Option<Arc<PackageIndex>>,
    ) -> Vec<String> {
        let parsed = crate::parser::parse(src);
        assert!(parsed.diagnostics.is_empty(), "fixture must parse clean");
        let model = SemanticModel::build(&parsed.cst);
        let ctx =
            RuleContext::new(None, &parsed.cst, &model).with_resolution(Some(ResolutionContext {
                packages,
                workspace: ws.map(|pkg| (pkg, Vec::new())),
                declared_deps: None,
            }));
        let mut sink = Vec::new();
        CallArity.check_file(&ctx, &mut sink);
        sink.into_iter().map(|d| d.message.body).collect()
    }

    #[test]
    fn base_call_is_checked_against_harvested_signatures() {
        let lib = base_with("clamp", 3);
        let msgs = messages("clamp(1, 2)\n", &lib, None);
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert!(msgs[0].contains("clamp"), "{msgs:?}");
        assert_eq!(
            messages("clamp(1, 2, 3)\n", &lib, None),
            Vec::<String>::new()
        );
    }

    #[test]
    fn workspace_sibling_methods_are_seen() {
        let lib = base_with("clamp", 3);
        let ws = workspace(vec![FunctionGroup {
            name: "helper".to_string(),
            owner: None,
            methods: vec![method(positional(2))],
            doc: None,
        }]);
        let msgs = messages("helper(1)\n", &lib, Some(ws.clone()));
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert_eq!(
            messages("helper(1, 2)\n", &lib, Some(ws)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn partially_generated_method_tables_are_not_exhaustive() {
        let source = concat!(
            "export f, g\n",
            "for op in (:f,)\n@eval ($op)(x) = x\nend\n",
            "for op in (:f,)\n",
            "@eval @inline ($op)(x, y; extra=true) = x + y\n",
            "@eval @inline ($op)(x::Int; extra=true) = x\nend\n",
            "g(x) = x\n",
        );
        let parsed = crate::parser::parse(source);
        assert!(parsed.diagnostics.is_empty());
        let mut root = harvest_tree(&parsed.cst);
        root.name = "MyPkg".to_string();
        let f = root.functions.iter().find(|g| g.name == "f").unwrap();
        assert_eq!(f.methods.len(), 1, "only the unary template is recovered");
        let pkg = Arc::new(PackageIndex {
            name: "MyPkg".to_string(),
            root,
            members: Vec::new(),
            member_modules: Default::default(),
            diagnostics: Vec::new(),
        });
        let calls = "f(1, 2)\nf(1, 2; extra=true)\nf(1; extra=true)\ng(1, 2)\n";
        let packages = BTreeMap::from([("MyPkg".to_string(), pkg.clone())]);
        for (source, workspace) in [
            (format!("using MyPkg\n{calls}"), None),
            (calls.to_string(), Some(pkg)),
        ] {
            let msgs = messages(&source, &packages, workspace);
            assert_eq!(msgs.len(), 1, "{source}: {msgs:?}");
            assert!(msgs[0].contains("`g`"), "{msgs:?}");
        }
    }

    #[test]
    fn workspace_extension_of_a_base_function_clears_the_call() {
        // The workspace adds a two-argument method to Base's three-argument
        // `clamp` via a qualified extension; the union admits both counts.
        let lib = base_with("clamp", 3);
        let ws = workspace(vec![FunctionGroup {
            name: "clamp".to_string(),
            owner: Some(vec!["Base".to_string()]),
            methods: vec![method(positional(2))],
            doc: None,
        }]);
        assert_eq!(
            messages("clamp(1, 2)\n", &lib, Some(ws)),
            Vec::<String>::new()
        );
    }

    #[test]
    fn same_file_definitions_mask_the_library_group() {
        // The file's own one-argument `clamp` masks Base's three-argument
        // one, so the two-argument call has no admitting method.
        let lib = base_with("clamp", 3);
        let msgs = messages("clamp(x) = x\nclamp(1, 2)\n", &lib, None);
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert!(msgs[0].contains("accept 1"), "{msgs:?}");
    }

    #[test]
    fn a_generator_argument_counts_as_one_positional() {
        // The lone-generator call carries no argument list, and a generator
        // sharing one is not wrapped in an `ARG`; either way it is exactly one
        // positional argument.
        let lib = base_with("minimum", 1);
        assert_eq!(
            messages("minimum(g(x) for x in group)\n", &lib, None),
            Vec::<String>::new()
        );

        let lib = base_with("reduce", 2);
        assert_eq!(
            messages("reduce(+, x for x in xs)\n", &lib, None),
            Vec::<String>::new()
        );
        // Counted, not waved through: a genuinely wrong count still reports.
        let msgs = messages("reduce(x for x in xs)\n", &lib, None);
        assert_eq!(msgs.len(), 1, "{msgs:?}");
        assert!(msgs[0].contains("takes 1 positional argument"), "{msgs:?}");
    }

    #[test]
    fn no_resolution_context_is_silent() {
        let parsed = crate::parser::parse("f(x) = x\nf(1, 2)\n");
        let model = SemanticModel::build(&parsed.cst);
        let ctx = RuleContext::new(None, &parsed.cst, &model);
        let mut sink = Vec::new();
        CallArity.check_file(&ctx, &mut sink);
        assert!(sink.is_empty());
    }

    #[test]
    fn accepted_ranges_render_compactly() {
        let a = |min, max| Arity {
            min,
            max,
            kws: Vec::new(),
            kw_open: false,
        };
        assert_eq!(render_accepted(&[a(1, Some(1))]), "1");
        assert_eq!(render_accepted(&[a(1, Some(2))]), "1-2");
        assert_eq!(render_accepted(&[a(2, None)]), "2+");
        // Adjacent ranges merge; a gap stays split.
        assert_eq!(render_accepted(&[a(1, Some(1)), a(2, Some(3))]), "1-3");
        assert_eq!(render_accepted(&[a(0, Some(0)), a(2, Some(2))]), "0, 2");
        assert_eq!(render_accepted(&[a(1, Some(1)), a(1, None)]), "1+");
    }
}
