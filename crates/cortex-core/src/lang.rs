use tree_sitter::Language;

/// The supported languages, as error messages name them.
pub const SUPPORTED: &str = "rust, python, typescript (ts, tsx), javascript (js, jsx), go";

/// The language registry. A language is *activated* (its grammar + tags query
/// built) only when a file of that type is first opened — the lazy-activation
/// model. Adding a language is one variant plus its tags query.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Lang {
    Rust,
    Python,
    TypeScript,
    Tsx,
    Go,
    JavaScript,
    Java,
    C,
    Cpp,
    Ruby,
    Kotlin,
}

impl Lang {
    /// Whether two languages resolve names against each other: tsx and js
    /// share typescript's namespace, so a .tsx or .js file can import from a
    /// .ts module and the reverse.
    pub fn same_family(self, other: Lang) -> bool {
        self == other || (self.is_ts_js() && other.is_ts_js())
    }

    /// Typescript, tsx and javascript (jsx included): the languages that
    /// share tsconfig/jsconfig aliases and workspace packages.
    pub fn is_ts_js(self) -> bool {
        matches!(self, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
    }

    /// Whether cortex supports this language end to end. Java, C, C++, Ruby
    /// and Kotlin parse, but nothing links names across their files (no
    /// import, include or package model), so a 2026-11-07 tour over real
    /// repos found tens of thousands of false diagnostics and empty
    /// navigation for them. They stay switched off, grammars and queries
    /// kept, until that exists: the project walker skips their files and
    /// open_file refuses them.
    pub fn is_supported(&self) -> bool {
        matches!(
            self,
            Lang::Rust | Lang::Python | Lang::TypeScript | Lang::Tsx | Lang::JavaScript | Lang::Go
        )
    }

    pub fn from_path(path: &str) -> Option<Lang> {
        match path.rsplit('.').next()? {
            "rs" => Some(Lang::Rust),
            "py" => Some(Lang::Python),
            "ts" => Some(Lang::TypeScript),
            "tsx" => Some(Lang::Tsx),
            "go" => Some(Lang::Go),
            // jsx rides the javascript grammar, which already parses jsx syntax
            "js" | "jsx" => Some(Lang::JavaScript),
            "java" => Some(Lang::Java),
            "c" | "h" => Some(Lang::C),
            "cpp" | "cc" | "cxx" | "hpp" | "hh" | "hxx" => Some(Lang::Cpp),
            "rb" => Some(Lang::Ruby),
            "kt" | "kts" => Some(Lang::Kotlin),
            _ => None,
        }
    }

    pub fn ts_language(&self) -> Language {
        match self {
            Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
            Lang::Python => tree_sitter_python::LANGUAGE.into(),
            Lang::TypeScript => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Go => tree_sitter_go::LANGUAGE.into(),
            Lang::JavaScript => tree_sitter_javascript::LANGUAGE.into(),
            Lang::Java => tree_sitter_java::LANGUAGE.into(),
            Lang::C => tree_sitter_c::LANGUAGE.into(),
            Lang::Cpp => tree_sitter_cpp::LANGUAGE.into(),
            Lang::Ruby => tree_sitter_ruby::LANGUAGE.into(),
            Lang::Kotlin => tree_sitter_kotlin_ng::LANGUAGE.into(),
        }
    }

    /// The tags query for this language (see `tags::tags_query`).
    pub fn tags_query(&self) -> &'static str {
        crate::tags::tags_query(*self)
    }

    /// A minimal function definition stub, used by the "create function"
    /// quick-fix.
    pub fn function_stub(&self, name: &str) -> String {
        match self {
            Lang::Rust => format!("fn {name}() {{}}"),
            Lang::Python => format!("def {name}():\n    pass"),
            Lang::TypeScript | Lang::Tsx | Lang::JavaScript => format!("function {name}() {{}}"),
            Lang::Go => format!("func {name}() {{}}"),
            Lang::Java | Lang::C | Lang::Cpp => format!("void {name}() {{}}"),
            Lang::Ruby => format!("def {name}\nend"),
            Lang::Kotlin => format!("fun {name}() {{}}"),
        }
    }

    /// A function stub taking `params` (name, type). A `None` type is unknown:
    /// rust gets a generic parameter for it and go/ts get `any`, so the call
    /// still compiles; python and js take names only.
    pub fn function_stub_with(&self, name: &str, params: &[(String, Option<String>)]) -> String {
        let names = params
            .iter()
            .map(|(n, _)| n.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        let typed = |unknown: &str| {
            params
                .iter()
                .map(|(n, t)| format!("{n}: {}", t.as_deref().unwrap_or(unknown)))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match self {
            Lang::Rust => {
                // one generic per unknown type: T1, T2, ...
                let mut generics = Vec::new();
                let ps = params
                    .iter()
                    .map(|(n, t)| match t {
                        Some(t) => format!("{n}: {t}"),
                        None => {
                            generics.push(format!("T{}", generics.len() + 1));
                            format!("{n}: {}", generics[generics.len() - 1])
                        }
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                let g = if generics.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", generics.join(", "))
                };
                format!("fn {name}{g}({ps}) {{}}")
            }
            Lang::Python => format!("def {name}({names}):\n    pass"),
            Lang::JavaScript => format!("function {name}({names}) {{}}"),
            Lang::TypeScript | Lang::Tsx => format!("function {name}({}) {{}}", typed("any")),
            Lang::Go => {
                let ps = params
                    .iter()
                    .map(|(n, t)| format!("{n} {}", t.as_deref().unwrap_or("any")))
                    .collect::<Vec<_>>()
                    .join(", ");
                format!("func {name}({ps}) {{}}")
            }
            _ => self.function_stub(name),
        }
    }

    /// A minimal type definition stub, used by the "create type" quick-fix.
    pub fn type_stub(&self, name: &str) -> String {
        match self {
            Lang::Rust => format!("struct {name} {{}}"),
            Lang::Python => format!("class {name}:\n    pass"),
            Lang::TypeScript | Lang::Tsx | Lang::JavaScript => format!("class {name} {{}}"),
            Lang::Go => format!("type {name} struct {{}}"),
            Lang::Java => format!("class {name} {{}}"),
            Lang::C => format!("struct {name} {{}};"),
            Lang::Cpp => format!("class {name} {{}};"),
            Lang::Ruby => format!("class {name}\nend"),
            Lang::Kotlin => format!("class {name}"),
        }
    }

    /// Whether an import whose module is not in the project still binds its
    /// name locally (python `import os`), so references to it resolve to the
    /// import itself rather than being reported unresolved.
    pub fn imports_bind_locally(&self) -> bool {
        // python and ts import names, go `import "strings"`, and rust
        // `use serde_json::Value` bind the imported name locally the same way
        matches!(
            self,
            Lang::Python | Lang::TypeScript | Lang::Tsx | Lang::Go | Lang::Rust
        )
    }

    /// Whether `name` is a well-known builtin/prelude symbol for this language.
    /// Used to suppress unresolved-reference noise for std/prelude names we
    /// don't index (e.g. `Option`, `Vec`, `print`).
    pub fn is_builtin(&self, name: &str) -> bool {
        crate::builtins::is_builtin(*self, name)
    }

    /// A query pairing a local variable/parameter (`@name`) with its type
    /// (`@type`), for simple type inference. Empty for languages we don't infer
    /// yet (an empty query matches nothing).
    pub fn bindings_query(&self) -> &'static str {
        match self {
            Lang::Rust => crate::rust_infer_queries::BINDINGS,
            // python: typed parameter `c: Config` and typed assignment `y: Config = ...`.
            // the annotation is a `(type (identifier))`, so capture the inner identifier.
            Lang::Python => {
                "(typed_parameter (identifier) @name type: (type (identifier) @type))\n\
                 (assignment left: (identifier) @name type: (type (identifier) @type))"
            }
            // typescript: typed parameter and typed `const`/`let`, both annotated
            // via `(type_annotation (type_identifier))`.
            Lang::TypeScript | Lang::Tsx => {
                "(required_parameter pattern: (identifier) @name \
                    type: (type_annotation (type_identifier) @type))\n\
                 (variable_declarator name: (identifier) @name \
                    type: (type_annotation (type_identifier) @type))"
            }
            // java: typed parameter `Config c` and typed local `Config d = ...`.
            // the local's type sits on local_variable_declaration, the name in the
            // declarator. `var` is captured too but filtered as a non-type below.
            Lang::Java => {
                "(formal_parameter type: (type_identifier) @type name: (identifier) @name)\n\
                 (local_variable_declaration type: (type_identifier) @type \
                    declarator: (variable_declarator name: (identifier) @name))"
            }
            // go: typed parameter `c Config` and typed `var x Config`.
            Lang::Go => {
                "(parameter_declaration name: (identifier) @name type: (type_identifier) @type)\n\
                 (parameter_declaration name: (identifier) @name \
                    type: (pointer_type (type_identifier) @type))\n\
                 (var_spec name: (identifier) @name type: (type_identifier) @type)\n\
                 (var_spec name: (identifier) @name \
                    type: (pointer_type (type_identifier) @type))"
            }
            _ => "",
        }
    }

    /// A query mapping a function/method name (`@fname`) to its return type
    /// (`@ret`), for `let x = f()` inference. Empty where unsupported.
    pub fn returns_query(&self) -> &'static str {
        match self {
            Lang::Rust => crate::rust_infer_queries::RETURNS,
            // python: a `def` with a `-> Type` annotation. methods (defs inside a
            // class) use the same node, so container-keying falls out of container_of.
            Lang::Python => {
                "(function_definition name: (identifier) @fname \
                    return_type: (type (identifier) @ret))"
            }
            // typescript: free functions and class methods both carry a
            // `return_type: (type_annotation ...)`; only class-type returns
            // (type_identifier) matter for chaining, so predefined types are ignored.
            Lang::TypeScript | Lang::Tsx => {
                "(function_declaration name: (identifier) @fname \
                    return_type: (type_annotation (type_identifier) @ret))\n\
                 (method_definition name: (property_identifier) @fname \
                    return_type: (type_annotation (type_identifier) @ret))"
            }
            // java: a method's declared return type is the `type:` field before the
            // name; only class-typed returns (type_identifier) matter for chaining.
            Lang::Java => {
                "(method_declaration type: (type_identifier) @ret name: (identifier) @fname)"
            }
            // go: a function/method result type is the `result:` field. only a
            // single named return type (type_identifier) is inferred, not tuples.
            Lang::Go => {
                "(function_declaration name: (identifier) @fname result: (type_identifier) @ret)\n\
                 (method_declaration name: (field_identifier) @fname \
                    result: (type_identifier) @ret)"
            }
            _ => "",
        }
    }

    /// A query pairing a `let`-bound variable (`@name`) with its initializer
    /// expression (`@value`), whose type is inferred recursively — covering
    /// `let x = f()`, `let x = Type::new()`, and method chains `let x = a.b().c()`.
    /// Empty where unsupported.
    pub fn value_bindings_query(&self) -> &'static str {
        match self {
            Lang::Rust => "(let_declaration pattern: (identifier) @name value: (_) @value)",
            // python: a plain `x = <expr>` assignment (attribute/subscript targets
            // are not (identifier), so they are correctly excluded).
            Lang::Python => "(assignment left: (identifier) @name right: (_) @value)",
            // typescript/javascript: `const`/`let`/`var x = <expr>`. js has no
            // type annotations, so only constructor-typed values (`new C()`) flow.
            Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
                "(variable_declarator name: (identifier) @name value: (_) @value)"
            }
            // java: `Type x = <expr>` / `var x = <expr>` (both variable_declarator).
            Lang::Java => "(variable_declarator name: (identifier) @name value: (_) @value)",
            // go: `x := <expr>` short declarations (single-name form).
            Lang::Go => {
                "(short_var_declaration left: (expression_list (identifier) @name) \
                    right: (expression_list (_) @value))"
            }
            _ => "",
        }
    }

    /// The grammar's syntax-highlighting query. Owned because C++ has no
    /// self-contained query: its grammar's highlights `inherit` C's, so we
    /// concatenate the C base with the C++ additions. Called once per language
    /// at activation, so the allocation is a non-issue.
    pub fn highlights_query(&self) -> String {
        match self {
            Lang::Rust => tree_sitter_rust::HIGHLIGHTS_QUERY.to_string(),
            Lang::Python => tree_sitter_python::HIGHLIGHTS_QUERY.to_string(),
            Lang::TypeScript | Lang::Tsx => tree_sitter_typescript::HIGHLIGHTS_QUERY.to_string(),
            Lang::Go => tree_sitter_go::HIGHLIGHTS_QUERY.to_string(),
            Lang::JavaScript => tree_sitter_javascript::HIGHLIGHT_QUERY.to_string(),
            Lang::Java => tree_sitter_java::HIGHLIGHTS_QUERY.to_string(),
            Lang::C => tree_sitter_c::HIGHLIGHT_QUERY.to_string(),
            Lang::Cpp => {
                format!(
                    "{}\n{}",
                    tree_sitter_c::HIGHLIGHT_QUERY,
                    tree_sitter_cpp::HIGHLIGHT_QUERY
                )
            }
            Lang::Ruby => tree_sitter_ruby::HIGHLIGHTS_QUERY.to_string(),
            Lang::Kotlin => KOTLIN_HIGHLIGHTS.to_string(),
        }
    }

    /// A body that is a single expression, as the function's return statement.
    /// Rust returns its tail expression as is; python parenthesizes a
    /// multi-line value so the line breaks stay legal.
    pub fn return_body(&self, expr: &str) -> String {
        match self {
            Lang::Rust => expr.to_string(),
            Lang::Python if expr.contains('\n') => format!("return ({expr})"),
            Lang::Python | Lang::Go => format!("return {expr}"),
            _ => format!("return {expr};"),
        }
    }

    /// Wrap a body of code as a new function with inferred parameters and, when
    /// known, an inferred return type. `params` are (name, type); `ret` is the
    /// return type of the extracted expression. Languages without static types
    /// use the names only and ignore `ret`.
    pub fn wrap_function(
        &self,
        name: &str,
        params: &[(String, String)],
        ret: Option<&str>,
        body: &str,
    ) -> String {
        let names = |sep: &str| {
            params
                .iter()
                .map(|(n, _)| n.clone())
                .collect::<Vec<_>>()
                .join(sep)
        };
        match self {
            Lang::Rust => {
                let ps = typed(params, ": ");
                let arrow = ret.map(|t| format!(" -> {t}")).unwrap_or_default();
                format!("fn {name}({ps}){arrow} {{\n    {body}\n}}")
            }
            Lang::TypeScript | Lang::Tsx => {
                let ps = typed(params, ": ");
                let anno = ret.map(|t| format!(": {t}")).unwrap_or_default();
                format!("function {name}({ps}){anno} {{\n    {body}\n}}")
            }
            Lang::Go => {
                let ps = typed(params, " ");
                let anno = ret.map(|t| format!(" {t}")).unwrap_or_default();
                format!("func {name}({ps}){anno} {{\n    {body}\n}}")
            }
            Lang::JavaScript => format!("function {name}({}) {{\n    {body}\n}}", names(", ")),
            Lang::Python => format!("def {name}({}):\n    {body}", names(", ")),
            Lang::Java | Lang::C | Lang::Cpp => {
                format!("void {name}({}) {{\n    {body}\n}}", names(", "))
            }
            Lang::Ruby => format!("def {name}({})\n    {body}\nend", names(", ")),
            Lang::Kotlin => format!("fun {name}({}) {{\n    {body}\n}}", names(", ")),
        }
    }
}

/// Kotlin highlights, authored inline: the `tree-sitter-kotlin-ng` crate ships
/// no highlights query, unlike the other grammar crates. Capture names match the
/// set in `highlight::HIGHLIGHT_NAMES`; node names match kotlin-ng's grammar
/// (function/class names are an `identifier` under a `name:` field).
const KOTLIN_HIGHLIGHTS: &str = "\
    (function_declaration name: (identifier) @function)\n\
    (call_expression (identifier) @function)\n\
    (number_literal) @number\n\
    (line_comment) @comment\n\
    (block_comment) @comment\n\
    (string_literal) @string\n\
    [\"fun\" \"val\" \"var\" \"class\" \"object\" \"interface\" \"return\" \"if\" \"else\" \
     \"when\" \"for\" \"while\" \"import\" \"package\" \"in\" \"is\" \"as\"] @keyword";

/// Join parameters as `name{sep}type`, e.g. `c: Config` (Rust) or `c Config` (Go).
fn typed(params: &[(String, String)], sep: &str) -> String {
    params
        .iter()
        .map(|(n, t)| format!("{n}{sep}{t}"))
        .collect::<Vec<_>>()
        .join(", ")
}
