pub type FileId = u32;

/// The role a name plays at a source location. The spike models the two roles
/// that drive go-to-definition and find-usages; richer node kinds come later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SymbolRole {
    Def,
    Ref,
    Import,
    /// `receiver.name` where the receiver's type is not known to the grammar
    /// query: a method call, property read, or method passed as a value.
    /// Resolved separately from plain references (see `Index::member_targets`);
    /// `container` holds the receiver's type when cheaply known, and `module`
    /// is `Some("self")` when that type came from a `self`/`this` receiver.
    MemberRef,
}

/// What a definition is — the vocabulary an outline/structure view needs.
/// References carry `Reference`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SymbolKind {
    Function,
    Method,
    Struct,
    Enum,
    Trait,
    Class,
    Interface,
    TypeAlias,
    Reference,
    TypeRef,
    /// A name bound locally by a language construct (a Python parameter, later
    /// `with .. as`, loop targets). Resolves references in its scope but is not
    /// an outline item and is never reported unused.
    Binding,
    /// A named constant: a Rust `const` or `static` item.
    Const,
    /// A Rust `mod name;` declaration; its `module` holds a `#[path]` value.
    Module,
    /// A named struct field; its container is the struct. Navigation only:
    /// kept out of outlines and never reported unused.
    Field,
    /// A rust enum variant; its container is the enum. Navigation only, and
    /// reached through qualified paths (`Enum::V`), never by bare name.
    Variant,
    /// A rust reference used as a path qualifier (`env` in `env::var`): it
    /// names a module or type, never a function or constant.
    PathRef,
    /// A rust reference being called (`tempdir()`): it names a value, never a
    /// module.
    CallRef,
}

impl SymbolKind {
    /// Whether a rust def of this kind is in the namespace a reference's
    /// position reads: a path qualifier names a module or type (or a type
    /// parameter), a callee a value; any other reference reads both.
    pub fn in_namespace_of(self, reference: SymbolKind) -> bool {
        match reference {
            SymbolKind::PathRef => !matches!(
                self,
                SymbolKind::Function | SymbolKind::Method | SymbolKind::Const
            ),
            SymbolKind::CallRef => self != SymbolKind::Module,
            _ => true,
        }
    }

    /// Maps a tags-query capture name (`def.struct`, `ref`, …) to a kind.
    pub fn from_capture(capture: &str) -> SymbolKind {
        match capture {
            "def.struct" => SymbolKind::Struct,
            "def.enum" => SymbolKind::Enum,
            "def.trait" => SymbolKind::Trait,
            "def.class" => SymbolKind::Class,
            "def.interface" => SymbolKind::Interface,
            "def.method" => SymbolKind::Method,
            "def.type" => SymbolKind::TypeAlias,
            "ref.type" => SymbolKind::TypeRef,
            "def.binding" => SymbolKind::Binding,
            "def.const" => SymbolKind::Const,
            "def.module" => SymbolKind::Module,
            "def.field" => SymbolKind::Field,
            "def.variant" => SymbolKind::Variant,
            c if c.starts_with("def") => SymbolKind::Function,
            _ => SymbolKind::Reference,
        }
    }

    /// Kinds kept out of the compact project views (outline, overview,
    /// codemap): they are for navigation, and a type with many of them would
    /// add a row each.
    pub fn is_navigation_only(&self) -> bool {
        matches!(self, SymbolKind::Field | SymbolKind::Variant)
    }

    pub fn label(&self) -> &'static str {
        match self {
            SymbolKind::Function => "function",
            SymbolKind::Method => "method",
            SymbolKind::Struct => "struct",
            SymbolKind::Enum => "enum",
            SymbolKind::Trait => "trait",
            SymbolKind::Class => "class",
            SymbolKind::Interface => "interface",
            SymbolKind::TypeAlias => "type",
            SymbolKind::Reference | SymbolKind::PathRef | SymbolKind::CallRef => "reference",
            SymbolKind::TypeRef => "type reference",
            SymbolKind::Binding => "binding",
            SymbolKind::Const => "constant",
            SymbolKind::Module => "module",
            SymbolKind::Field => "field",
            SymbolKind::Variant => "variant",
        }
    }

    pub fn glyph(&self) -> &'static str {
        match self {
            SymbolKind::Function | SymbolKind::Method => "ƒ",
            SymbolKind::Struct | SymbolKind::Class => "◆",
            SymbolKind::Enum => "▦",
            SymbolKind::Trait | SymbolKind::Interface | SymbolKind::TypeAlias => "◇",
            SymbolKind::Reference | SymbolKind::TypeRef => "·",
            SymbolKind::PathRef | SymbolKind::CallRef => SymbolKind::Reference.glyph(),
            SymbolKind::Binding => "-",
            SymbolKind::Const => "c",
            SymbolKind::Module => "m",
            SymbolKind::Field => "f",
            SymbolKind::Variant => "v",
        }
    }
}

/// One named occurrence in a file: a definition or a reference, with its byte
/// span. A node in the semantic graph, in spike form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Symbol {
    pub name: String,
    pub role: SymbolRole,
    pub file: FileId,
    pub start_byte: usize,
    pub end_byte: usize,
    /// For a scoped definition (e.g. a nested function), the byte range it is
    /// visible within. `None` for module-level definitions and all references.
    pub scope: Option<(usize, usize)>,
    pub kind: SymbolKind,
    /// For an import, the module path segment it came through (Rust
    /// `use a::helper` -> `Some("a")`); `None` otherwise.
    pub module: Option<String>,
    /// For a method, the type it is defined on (Rust `impl Config`, or a
    /// Python/TS class); `None` for free functions and non-definitions.
    pub container: Option<String>,
    /// Whether a definition is visible outside its module/file: Rust `pub`, a
    /// TS/JS `export`, a Go capitalized name, a non-`private` Java member, a
    /// non-underscore Python name. Meaningful only for definitions (false for
    /// references and imports). Defaults to exported when visibility is unknown.
    pub exported: bool,
    /// Whether a definition carries an attribute/annotation (Rust `#[test]`,
    /// `#[no_mangle]`, `#[derive(...)]`, and the like). Such items may be reached
    /// by a test harness or macro the graph doesn't see, so they are never
    /// flagged unused.
    /// (A rust reference in macro-name position, `json!(..)`, sets it too: macros
    /// live in their own namespace.)
    pub attributed: bool,
    /// Rust: a reference that counts as a use but is never reported
    /// unresolved: a path head (`std` in `std::fs::read`, naming a crate or
    /// module cortex does not model) or a plain identifier use (a fn passed as
    /// a value, a name inside macro arguments, a `{name}` format capture).
    /// On a rust import: an alias (`use a::B as C`), which binds `C` locally
    /// when it cannot be followed by name.
    pub quiet: bool,
    /// Rust: the start byte of the innermost inline `mod x { .. }` body the
    /// symbol sits in, `None` at file level. An inline mod is its own
    /// namespace, so `use super::f` inside `mod tests` does not clash with `f`.
    /// Python: the start of the conditional block (`try`, `if`, ..) a def or
    /// import is bound in, so alternatives in sibling branches do not clash.
    pub inline_mod: Option<usize>,
    /// Rust: a definition inside `impl Trait for Type`. Method lookup tries
    /// a type's inherent items first, so such a member answers only when no
    /// inherent one of the name exists.
    pub trait_impl: bool,
}

impl Symbol {
    pub fn contains(&self, byte: usize) -> bool {
        byte >= self.start_byte && byte < self.end_byte
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Severity {
    Error,
    Warning,
}

/// A problem the engine found, derived from the graph.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: FileId,
    pub start_byte: usize,
    pub end_byte: usize,
    pub severity: Severity,
    pub message: String,
}
