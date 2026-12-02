//! The serializable data model of a harvested package: a module tree carrying
//! function groups (one per name, many methods for multiple dispatch), types,
//! consts, macros, and exported/`public` names, each stamped with a source
//! [`DefLocation`]. Produced by the [`harvest`](super::harvest) walk and stored
//! in the [`LibraryIndex`](crate::incremental::LibraryIndex) salsa input.
//!
//! Everything is position-relative and depot-independent: [`DefLocation::file`]
//! is relative to the package root, so a cached index stays valid if the depot
//! moves. Type positions are structured [`TypeExpr`](super::TypeExpr)s; value
//! positions (parameter defaults, const right-hand sides) are normalized source
//! strings, since they are arbitrary expressions rather than types.

use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::TypeExpr;

/// A byte range in a source file, lowered from a [`rowan::TextRange`] so the
/// model does not depend on rowan's serde support.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Span {
    pub start: u32,
    pub end: u32,
}

impl From<rowan::TextRange> for Span {
    fn from(range: rowan::TextRange) -> Self {
        Span {
            start: range.start().into(),
            end: range.end().into(),
        }
    }
}

/// Where a definition's name is written: the file (relative to the package
/// root) and the name token's byte range. Enough for go-to-definition to jump
/// into the depot source and highlight the name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefLocation {
    pub file: PathBuf,
    pub range: Span,
}

/// A harvested package: its name, the root module tree, the source files that
/// make up the package (the include closure), and any non-fatal diagnostics
/// gathered along the way (unreadable files, unresolved includes, parse errors,
/// include cycles).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackageIndex {
    pub name: String,
    pub root: ModuleIndex,
    /// Every source file walked, package-relative and in walk order (the entry
    /// file first, then each statically `include`d file). The reverse-occurrence
    /// index (cross-file references/rename) seeds a salsa input per member.
    pub members: Vec<PathBuf>,
    /// The host module of each member file: the module path (relative to
    /// [`root`](Self::root), empty for the root module itself) that the file's
    /// `include` lexically landed in, so its top-level items splice there. Keyed
    /// by the same package-relative path as [`members`](Self::members). The
    /// harvester's own record: resolution derives the same hosts from the
    /// include graph (`project_graph`'s `host_modules`, the authority), and a
    /// parity test holds the two walks in lockstep.
    pub member_modules: BTreeMap<PathBuf, Vec<String>>,
    pub diagnostics: Vec<HarvestDiagnostic>,
}

/// One module: the top-level `module <Name>` of the package, or a nested
/// `module`/`baremodule`. `include`d files splice their top-level items into
/// the module that lexically contains the `include`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleIndex {
    pub name: String,
    /// `true` for `baremodule` (no implicit `Base`/`Core` import).
    pub bare: bool,
    pub loc: DefLocation,
    /// Statically recoverable documentation on this module.
    pub doc: Option<Docstring>,
    /// `export`/`public` names, in source order.
    pub exports: Vec<ExportedName>,
    /// Functions grouped by `(owner, name)`; each group holds the recovered methods.
    pub functions: Vec<FunctionGroup>,
    pub types: Vec<TypeDef>,
    pub consts: Vec<ConstDef>,
    pub macros: Vec<MacroDef>,
    pub submodules: Vec<ModuleIndex>,
    /// Whole-module `using X` clauses written in any file spliced into this
    /// module, in walk order. An `include` splices every member file into one
    /// module, so a `using`'s exports are visible in every file of the module;
    /// this lets a sibling file's free reads resolve against them. Only the
    /// whole-module form is recorded (an item list `using X: a` binds explicit
    /// names via [`imported_names`](Self::imported_names) instead).
    pub usings: Vec<ModuleUsing>,
    /// Names any module-level `using`/`import` in this module binds: the module
    /// name of `import X`/`using X`, each item of `using X: a`/`import X: a`,
    /// and any `as` alias. `@`-prefixed for macros, bare for values, matching
    /// [`ExportedName`]/resolution's sigil convention. A sibling file sees these
    /// as module globals. Excludes a `using X`'s export *surface*, which lives
    /// in [`usings`](Self::usings).
    pub imported_names: Vec<String>,
    /// Absolute import targets keyed by the name bound here. An empty path
    /// records a relative, interpolated, or ambiguous import.
    pub import_paths: BTreeMap<String, Vec<String>>,
    /// Names introduced by plain module-level assignments.
    pub globals: Vec<String>,
}

/// One whole-module `using X.Y` clause harvested from a module's files. Mirrors
/// the resolvable-path parts of `semantic::ModulePath` (relative dots and the
/// dotted components), lowered to owned strings so the index stays serializable
/// and depot-independent. An empty [`components`](Self::components) marks an
/// interpolated path (`using $M`); a nonzero [`leading_dots`](Self::leading_dots)
/// a relative one (`using .M`) — both unresolvable against the library, so the
/// `has_unresolvable_using` gate bails on them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleUsing {
    pub leading_dots: u32,
    pub components: Vec<String>,
}

impl ModuleIndex {
    pub(crate) fn record_import_path(&mut self, name: String, path: Vec<String>) {
        self.import_paths
            .entry(name)
            .and_modify(|previous| {
                if *previous != path {
                    previous.clear();
                }
            })
            .or_insert(path);
    }

    /// Methods extending a function anywhere in this module tree. Qualifiers
    /// use the import bindings of the module containing the definition.
    pub fn extension_groups<'m>(&'m self, owner: &[&str], name: &str) -> Vec<&'m FunctionGroup> {
        let mut groups = Vec::new();
        self.visit_extensions(&mut |member, extension| {
            if member == name && extension.matches(owner) {
                groups.push(extension.group);
            }
        });
        groups
    }

    fn visit_extensions<'m>(&'m self, visit: &mut impl FnMut(&'m str, ExtensionGroup<'m>)) {
        for group in &self.functions {
            if let Some((member, extension)) = self.extension_target(group) {
                visit(member, extension);
            }
        }
        for submodule in &self.submodules {
            submodule.visit_extensions(visit);
        }
    }

    fn extension_target<'m>(
        &'m self,
        group: &'m FunctionGroup,
    ) -> Option<(&'m str, ExtensionGroup<'m>)> {
        let (member, prefix, suffix) = if let Some(qualifier) = &group.owner {
            let (head, suffix) = qualifier.split_first()?;
            let prefix = self
                .import_paths
                .get(head)
                .map(Vec::as_slice)
                .unwrap_or_else(|| std::slice::from_ref(head));
            if prefix.is_empty() {
                return None;
            }
            (group.name.as_str(), prefix, suffix)
        } else {
            let (member, path) = self.import_paths.get(&group.name)?.split_last()?;
            (member.as_str(), path, &[][..])
        };
        Some((
            member,
            ExtensionGroup {
                group,
                prefix,
                suffix,
            },
        ))
    }

    /// Add each module's own name to its export surface, recursing into
    /// submodules. Julia binds a module's name inside itself and lists it in
    /// `names(M)` without any `export <Self>` statement (the binding is
    /// implicit), so the export-statement harvest misses it. `Base` is the
    /// concrete case: `base/exports.jl` exports `Core` but never `Base`, so a
    /// harvested Base would not resolve `Base` in `Base.show` — a false
    /// `undefined-name`. A module that already exports its own name (or an
    /// anonymous root, [`crate::index::harvest::harvest_tree`]'s nameless tree)
    /// is left untouched.
    pub fn add_self_name_exports(&mut self) {
        if !self.name.is_empty() && !self.exports.iter().any(|e| e.name == self.name) {
            self.exports.push(ExportedName {
                name: self.name.clone(),
                visibility: Visibility::Exported,
                loc: self.loc.clone(),
            });
        }
        for sub in &mut self.submodules {
            sub.add_self_name_exports();
        }
    }
}

/// Borrowed extension targets for consumers that look up many methods in the
/// same module trees. Index by the imported member name, including aliases.
pub(crate) struct ExtensionIndex<'m> {
    by_member: HashMap<&'m str, Vec<ExtensionGroup<'m>>>,
}

impl<'m> ExtensionIndex<'m> {
    pub(crate) fn new(roots: impl IntoIterator<Item = &'m ModuleIndex>) -> Self {
        let mut by_member = HashMap::<_, Vec<_>>::new();
        for root in roots {
            root.visit_extensions(&mut |member, extension| {
                by_member.entry(member).or_default().push(extension);
            });
        }
        Self { by_member }
    }

    pub(crate) fn groups(
        &self,
        owner: &[&str],
        member: &str,
    ) -> impl Iterator<Item = &'m FunctionGroup> {
        self.by_member
            .get(member)
            .into_iter()
            .flatten()
            .filter(move |extension| extension.matches(owner))
            .map(|extension| extension.group)
    }
}

struct ExtensionGroup<'m> {
    group: &'m FunctionGroup,
    /// An imported qualifier can expand to several module path segments.
    prefix: &'m [String],
    suffix: &'m [String],
}

impl ExtensionGroup<'_> {
    fn matches(&self, owner: &[&str]) -> bool {
        self.prefix
            .iter()
            .chain(self.suffix)
            .map(String::as_str)
            .eq(owner.iter().copied())
    }
}

/// An `export`ed or `public` name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportedName {
    pub name: String,
    pub visibility: Visibility,
    pub loc: DefLocation,
}

/// Whether a name was made visible by `export` or `public` (1.11+).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Visibility {
    Exported,
    Public,
}

/// Every method sharing one function name in a module — the multiple-dispatch
/// group. `owner` distinguishes a qualified extension (`Base.show`) from a bare
/// definition (`show`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FunctionGroup {
    pub name: String,
    /// The module path a qualified extension targets (`Some(["Base"])` for
    /// `Base.show`); `None` for a bare `f`.
    pub owner: Option<Vec<String>>,
    pub methods: Vec<Method>,
    /// The docstring of the first documented method, promoted to the group.
    pub doc: Option<Docstring>,
}

/// One method: the signature of a single `function`/short-form definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Method {
    pub params: Vec<Param>,
    pub keyword_params: Vec<Param>,
    /// The type arguments applied to the defined name itself, as in the
    /// constructor `MyStruct{Float64}(...)`, which is a method of
    /// `Type{MyStruct{Float64}}` rather than of `Type{MyStruct}`. Empty for the
    /// usual `f(...)` definition.
    pub type_args: Vec<TypeExpr>,
    /// The `where` specs, each a [`TypeExpr::TypeVar`] (or [`TypeExpr::Raw`]).
    pub where_clauses: Vec<TypeExpr>,
    /// The declared return type of `f()::T`, if any.
    pub return_type: Option<TypeExpr>,
    /// `false` for a bodyless `function f end` method placeholder.
    pub has_body: bool,
    /// Recovered from an `@eval` template. Its location points to the template's
    /// interpolation, not an editable declaration of this name. Other generated
    /// overloads may remain unharvested, so its group is not exhaustive.
    pub is_generated: bool,
    pub doc: Option<Docstring>,
    pub loc: DefLocation,
}

/// One parameter of a method: positional or keyword.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Param {
    /// `None` for an unnamed argument (`::Int`).
    pub name: Option<String>,
    pub type_annotation: Option<TypeExpr>,
    /// The default value as a normalized source string (`x = zeros(3)`).
    pub default: Option<String>,
    /// `true` for a slurping `x...`/`args::Int...` parameter or a built-in
    /// `Vararg` annotation. The type annotation retains any element type and count.
    pub is_vararg: bool,
    /// `true` when a parameter's pattern or type contains an unknown macro
    /// expansion. The other fields do not establish its dispatch type or
    /// accepted argument count.
    pub is_opaque: bool,
}

/// A `struct`, `abstract type`, or `primitive type` definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TypeDef {
    pub name: String,
    pub kind: TypeKind,
    /// The `{T, S<:Real}` parameters, each a [`TypeExpr::TypeVar`].
    pub type_params: Vec<TypeExpr>,
    /// The declared supertype (right of `<:`), if any.
    pub supertype: Option<TypeExpr>,
    pub fields: Vec<Field>,
    pub doc: Option<Docstring>,
    pub loc: DefLocation,
}

/// The flavor of a [`TypeDef`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TypeKind {
    Struct { mutable: bool },
    Abstract,
    Primitive { bits: Option<String> },
}

/// One struct field: a name, an optional `::T` annotation, and an optional
/// `@kwdef`-style default.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub type_annotation: Option<TypeExpr>,
    pub default: Option<String>,
    /// Statically recoverable documentation on this field.
    pub doc: Option<Docstring>,
}

/// A `const` binding. `const a, b = 1, 2` yields one [`ConstDef`] per name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConstDef {
    pub name: String,
    /// The right-hand side as a truncated normalized source string, if present.
    pub value_repr: Option<String>,
    pub doc: Option<Docstring>,
    pub loc: DefLocation,
}

/// A `macro` definition. `name` keeps the `@` sigil.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroDef {
    pub name: String,
    pub params: Vec<Param>,
    pub doc: Option<Docstring>,
    pub loc: DefLocation,
}

/// A statically recoverable docstring attached to a definition. `text` is the
/// Julia string value after escape decoding, newline normalization, and
/// triple-string dedent; `loc` covers the source payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Docstring {
    pub text: String,
    pub loc: DefLocation,
}

/// A non-fatal problem encountered while harvesting. Harvesting is best-effort:
/// these are recorded and the walk continues.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum HarvestDiagnostic {
    /// The package's `src/<Name>.jl` entry file was missing.
    EntryFileMissing { path: PathBuf },
    /// A source file could not be read.
    ReadError { path: PathBuf, message: String },
    /// An `include` chain reached a file already being walked, or a file
    /// already walked (duplicate include); it is walked only once.
    IncludeCycle { path: PathBuf },
    /// A static `include("path")` pointed at a file that could not be read, or
    /// a dynamic/interpolated/qualified `include` that cannot be resolved.
    UnresolvedInclude { raw: String, from: PathBuf },
    /// A file parsed with `count` errors; its recoverable tree was still walked.
    ParseError { path: PathBuf, count: usize },
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn indexes_absolute_extensions_through_aliases_and_nested_modules() {
        let parsed = crate::parser::parse(
            "import Library as L\n\
             import Library.Inner: target as aliased\n\
             import .Local: target as relative\n\
             target(x) = x\n\
             L.Inner.target(x, y) = x\n\
             aliased(x, y, z) = x\n\
             relative(x, y, z, w) = x\n\
             module Child\n\
                 import Library.Inner: target\n\
                 target(x, y, z, w, v) = x\n\
             end\n",
        );
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let root = crate::index::harvest_tree(&parsed.cst);
        let index = ExtensionIndex::new([&root]);
        let owner = ["Library", "Inner"];
        let groups: Vec<_> = index.groups(&owner, "target").collect();
        assert_eq!(groups, root.extension_groups(&owner, "target"));

        let mut arities: Vec<_> = groups
            .iter()
            .flat_map(|group| group.methods.iter().map(|method| method.params.len()))
            .collect();
        arities.sort_unstable();
        assert_eq!(arities, [2, 3, 5]);
        assert!(index.groups(&["L", "Inner"], "target").next().is_none());
        assert!(index.groups(&["Local"], "target").next().is_none());
        assert!(index.groups(&owner, "aliased").next().is_none());
    }
}
