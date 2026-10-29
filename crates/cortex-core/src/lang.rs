use tree_sitter::Language;

/// shared typescript tags query, a macro so it can be used inside concat!.
macro_rules! ts_tags {
    () => {
        "(function_declaration name: (identifier) @def.function)\n\
                 (variable_declarator name: (identifier) @def.function value: [(arrow_function) (function_expression)])\n\
                 (class_declaration name: (type_identifier) @def.class)\n\
                 (interface_declaration name: (type_identifier) @def.interface)\n\
                 (type_alias_declaration name: (type_identifier) @def.type)\n\
                 (method_definition name: (property_identifier) @def.method)\n\
                 (call_expression function: (identifier) @ref)\n\
                 (member_expression object: (identifier) @ref)\n\
                 (new_expression constructor: (identifier) @ref)\n\
                 (type_identifier) @ref.type\n\
                 (import_specifier name: (identifier) @import !alias)\n\
                 (import_specifier name: (identifier) @ref !alias)\n\
                 (import_specifier alias: (identifier) @import)\n\
                 (import_specifier alias: (identifier) @ref)\n\
                 (namespace_import (identifier) @import)\n\
                 (namespace_import (identifier) @ref)\n\
                 (import_clause (identifier) @import)\n\
                 (import_clause (identifier) @ref)"
    };
}

/// jsx element usages; lowercase tags are html intrinsics and skipped, member
/// tags reference their root object, and capitalized const declarators count
/// as component definitions. only valid for grammars that have jsx nodes
/// (tsx, js).
macro_rules! jsx_tags {
    () => {
        "((jsx_self_closing_element name: (identifier) @ref) (#match? @ref \"^[A-Z]\"))\n\
         ((jsx_opening_element name: (identifier) @ref) (#match? @ref \"^[A-Z]\"))\n\
         (jsx_self_closing_element name: (member_expression object: (identifier) @ref))\n\
         (jsx_opening_element name: (member_expression object: (identifier) @ref))\n\
         ((variable_declarator name: (identifier) @def.function) (#match? @def.function \"^[A-Z]\"))"
    };
}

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
    /// Whether two languages resolve names against each other: tsx shares
    /// typescript's namespace, so a .tsx file can import from a .ts module.
    pub fn same_family(self, other: Lang) -> bool {
        self == other
            || matches!(
                (self, other),
                (Lang::TypeScript, Lang::Tsx) | (Lang::Tsx, Lang::TypeScript)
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

    /// A minimal tags query: `@def` captures name-defining sites, `@ref`
    /// captures use sites. Kept to functions/calls in the spike so name-based
    /// resolution is unambiguous.
    pub fn tags_query(&self) -> &'static str {
        match self {
            Lang::Rust => {
                "(function_item name: (identifier) @def.function)\n\
                 (struct_item name: (type_identifier) @def.struct)\n\
                 (enum_item name: (type_identifier) @def.enum)\n\
                 (trait_item name: (type_identifier) @def.trait)\n\
                 (type_item name: (type_identifier) @def.type)\n\
                 (call_expression function: (identifier) @ref)\n\
                 (scoped_identifier path: (identifier) @ref)\n\
                 (type_identifier) @ref.type\n\
                 (use_declaration argument: (scoped_identifier name: (identifier) @import))\n\
                 (use_declaration argument: (identifier) @import)\n\
                 (use_list (identifier) @import)"
            }
            Lang::Python => {
                // parameters (function and lambda) are @def.binding, scoped to the
                // whole function or lambda node, or to a comprehension for its loop
                // variables (see symbols::local_binding_scope)
                // bare names read in value positions (return, argument, assignment rhs,
                // dict value, list/tuple/set element, conditional branch, lambda body, default
                // value, decorator) are refs, so a function used as a
                // value counts as used. a bare tuple is only matched in value positions,
                // since `except (A, B) as e` types are not reads we resolve
                "(function_definition name: (identifier) @def.function)\n\
                 (class_definition name: (identifier) @def.class)\n\
                 (call function: (identifier) @ref)\n\
                 (attribute object: (identifier) @ref)\n\
                 (return_statement (identifier) @ref)\n\
                 (argument_list (identifier) @ref)\n\
                 (keyword_argument value: (identifier) @ref)\n\
                 (assignment right: (identifier) @ref)\n\
                 (pair value: (identifier) @ref)\n\
                 (list (identifier) @ref)\n\
                 (assignment right: (tuple (identifier) @ref))\n\
                 (return_statement (expression_list (identifier) @ref))\n\
                 (argument_list (tuple (identifier) @ref))\n\
                 (set (identifier) @ref)\n\
                 (conditional_expression (identifier) @ref)\n\
                 (lambda body: (identifier) @ref)\n\
                 (default_parameter value: (identifier) @ref)\n\
                 (typed_default_parameter value: (identifier) @ref)\n\
                 (decorator (identifier) @ref)\n\
                 (import_from_statement name: (dotted_name (identifier) @import))\n\
                 (import_from_statement name: (aliased_import alias: (identifier) @import))\n\
                 (import_statement name: (dotted_name . (identifier) @import))\n\
                 (import_statement name: (aliased_import alias: (identifier) @import))\n\
                 (parameters (identifier) @def.binding)\n\
                 (parameters (default_parameter name: (identifier) @def.binding))\n\
                 (parameters (typed_parameter (identifier) @def.binding))\n\
                 (parameters (typed_default_parameter name: (identifier) @def.binding))\n\
                 (parameters (list_splat_pattern (identifier) @def.binding))\n\
                 (parameters (dictionary_splat_pattern (identifier) @def.binding))\n\
                 (parameters (typed_parameter (list_splat_pattern (identifier) @def.binding)))\n\
                 (parameters (typed_parameter (dictionary_splat_pattern (identifier) @def.binding)))\n\
                 (lambda_parameters (identifier) @def.binding)\n\
                 (lambda_parameters (default_parameter name: (identifier) @def.binding))\n\
                 (lambda_parameters (typed_parameter (identifier) @def.binding))\n\
                 (lambda_parameters (typed_default_parameter name: (identifier) @def.binding))\n\
                 (lambda_parameters (list_splat_pattern (identifier) @def.binding))\n\
                 (lambda_parameters (dictionary_splat_pattern (identifier) @def.binding))\n\
                 (lambda_parameters (typed_parameter (list_splat_pattern (identifier) @def.binding)))\n\
                 (lambda_parameters (typed_parameter (dictionary_splat_pattern (identifier) @def.binding)))\n\
                 (with_item value: (as_pattern alias: (as_pattern_target (identifier) @def.binding)))\n\
                 (with_item value: (as_pattern alias: (as_pattern_target (tuple (identifier) @def.binding))))\n\
                 (with_item value: (as_pattern alias: (as_pattern_target (list (identifier) @def.binding))))\n\
                 (for_statement left: (identifier) @def.binding)\n\
                 (for_statement left: (pattern_list (identifier) @def.binding))\n\
                 (for_statement left: (tuple_pattern (identifier) @def.binding))\n\
                 (for_in_clause left: (identifier) @def.binding)\n\
                 (for_in_clause left: (pattern_list (identifier) @def.binding))\n\
                 (for_in_clause left: (tuple_pattern (identifier) @def.binding))\n\
                 (except_clause value: (as_pattern alias: (as_pattern_target (identifier) @def.binding)))\n\
                 (named_expression name: (identifier) @def.binding)\n\
                 (assignment left: (identifier) @def.binding)\n\
                 (assignment left: (pattern_list (identifier) @def.binding))\n\
                 (assignment left: (pattern_list (list_splat_pattern (identifier) @def.binding)))\n\
                 (assignment left: (tuple_pattern (identifier) @def.binding))\n\
                 (assignment left: (tuple_pattern (list_splat_pattern (identifier) @def.binding)))\n\
                 (assignment left: (list_pattern (identifier) @def.binding))\n\
                 (assignment left: (list_pattern (list_splat_pattern (identifier) @def.binding)))"
            }
            Lang::TypeScript => ts_tags!(),
            // the tsx grammar adds jsx nodes: opening and self-closing tags
            // are usages of the component; closing tags are skipped so a
            // paired element is counted once.
            Lang::Tsx => concat!(ts_tags!(), "\n", jsx_tags!()),
            Lang::Go => {
                "(function_declaration name: (identifier) @def.function)\n\
                 (method_declaration name: (field_identifier) @def.method)\n\
                 (type_spec name: (type_identifier) @def.struct)\n\
                 (call_expression function: (identifier) @ref)\n\
                 (selector_expression operand: (identifier) @ref)\n\
                 (type_identifier) @ref.type"
            }
            Lang::JavaScript => concat!(
                "(function_declaration name: (identifier) @def.function)\n\
                 (variable_declarator name: (identifier) @def.function value: [(arrow_function) (function_expression)])\n\
                 (class_declaration name: (identifier) @def.class)\n\
                 (method_definition name: (property_identifier) @def.method)\n\
                 (call_expression function: (identifier) @ref)\n\
                 (member_expression object: (identifier) @ref)\n\
                 (new_expression constructor: (identifier) @ref)\n\
                 (import_specifier name: (identifier) @import)\n\
                 (import_specifier name: (identifier) @ref)\n",
                jsx_tags!()
            ),
            Lang::Java => {
                "(class_declaration name: (identifier) @def.class)\n\
                 (interface_declaration name: (identifier) @def.interface)\n\
                 (method_declaration name: (identifier) @def.method)\n\
                 (method_invocation name: (identifier) @ref)\n\
                 (object_creation_expression type: (type_identifier) @ref.type)\n\
                 (type_identifier) @ref.type"
            }
            Lang::C => {
                "(function_definition declarator: \
                    (function_declarator declarator: (identifier) @def.function))\n\
                 (struct_specifier name: (type_identifier) @def.struct)\n\
                 (call_expression function: (identifier) @ref)\n\
                 (type_identifier) @ref.type"
            }
            Lang::Cpp => {
                "(function_definition declarator: \
                    (function_declarator declarator: (identifier) @def.function))\n\
                 (struct_specifier name: (type_identifier) @def.struct)\n\
                 (class_specifier name: (type_identifier) @def.class)\n\
                 (call_expression function: (identifier) @ref)\n\
                 (type_identifier) @ref.type"
            }
            Lang::Ruby => {
                "(method name: (identifier) @def.function)\n\
                 (class name: (constant) @def.class)\n\
                 (module name: (constant) @def.class)\n\
                 (call method: (identifier) @ref)"
            }
            Lang::Kotlin => {
                "(function_declaration name: (identifier) @def.function)\n\
                 (class_declaration name: (identifier) @def.class)\n\
                 (call_expression (identifier) @ref)"
            }
        }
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
        matches!(self, Lang::Python | Lang::TypeScript | Lang::Tsx)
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
            Lang::Rust => {
                "(parameter pattern: (identifier) @name type: (type_identifier) @type)\n\
                 (parameter pattern: (identifier) @name \
                    type: (reference_type type: (type_identifier) @type))\n\
                 (let_declaration pattern: (identifier) @name type: (type_identifier) @type)\n\
                 (let_declaration pattern: (identifier) @name \
                    type: (reference_type type: (type_identifier) @type))\n\
                 (let_declaration pattern: (identifier) @name \
                    value: (struct_expression name: (type_identifier) @type))"
            }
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
                 (var_spec name: (identifier) @name type: (type_identifier) @type)"
            }
            _ => "",
        }
    }

    /// A query mapping a function/method name (`@fname`) to its return type
    /// (`@ret`), for `let x = f()` inference. Empty where unsupported.
    pub fn returns_query(&self) -> &'static str {
        match self {
            Lang::Rust => {
                "(function_item name: (identifier) @fname return_type: (type_identifier) @ret)"
            }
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
