use crate::lang::Lang;

// ts_tags!, jsx_tags! and the ts binding queries live in ts_queries.rs

/// a minimal tags query: `@def` captures name-defining sites, `@ref`
/// captures use sites, `@def.binding` captures local bindings.
pub fn tags_query(lang: Lang) -> &'static str {
    match lang {
        Lang::Rust => {
            // generic params (`<T: Clone>`) are @def.binding, scoped to their
            // item (see scope::local_binding_scope)
            "(function_item name: (identifier) @def.function)\n\
             (struct_item name: (type_identifier) @def.struct)\n\
             (enum_item name: (type_identifier) @def.enum)\n\
             (trait_item name: (type_identifier) @def.trait)\n\
             (type_item name: (type_identifier) @def.type)\n\
             (call_expression function: (identifier) @ref)\n\
             (scoped_identifier path: (identifier) @ref)\n\
             (scoped_type_identifier path: (identifier) @ref)\n\
             (scoped_identifier name: (identifier) @ref)\n\
             (type_parameter name: (type_identifier) @def.binding)\n\
             (let_declaration pattern: (_) @def.pattern)\n\
             (use_wildcard) @import.glob\n\
             (identifier) @ref.use\n\
             (const_item name: (identifier) @def.const)\n\
             (static_item name: (identifier) @def.const)\n\
             (mod_item name: (identifier) @def.module)\n\
             (parameters (parameter pattern: (_) @def.pattern))\n\
             (closure_parameters (_) @def.pattern)\n\
             (match_pattern (_) @def.pattern)\n\
             (let_condition pattern: (_) @def.pattern)\n\
             (for_expression pattern: (_) @def.pattern)\n\
             (type_identifier) @ref.type\n\
             (use_declaration argument: (scoped_identifier name: (identifier) @import))\n\
             (use_declaration argument: (identifier) @import)\n\
             (use_list (identifier) @import)"
        }
        Lang::Python => {
            // parameters (function and lambda) are @def.binding, scoped to the
            // whole function or lambda node, or to a comprehension for its loop
            // variables (see scope::local_binding_scope)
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
        Lang::TypeScript => concat!(ts_tags!(), "\n", ts_params!(), "\n", ts_patterns!(), "\n", ts_locals!()),
        // the tsx grammar adds jsx nodes: opening and self-closing tags
        // are usages of the component; closing tags are skipped so a
        // paired element is counted once.
        Lang::Tsx => concat!(
            ts_tags!(),
            "\n",
            ts_params!(),
            "\n",
            ts_patterns!(),
            "\n",
            ts_locals!(),
            "\n",
            jsx_tags!()
        ),
        Lang::Go => {
            // params, receivers, named results and locals (:=, var, range, type
            // switch alias) are @def.binding, scoped to their function, block or
            // statement (see scope::local_binding_scope)
            "(function_declaration name: (identifier) @def.function)\n\
             (method_declaration name: (field_identifier) @def.method)\n\
             (type_spec name: (type_identifier) @def.struct)\n\
             (call_expression function: (identifier) @ref)\n\
             (selector_expression operand: (identifier) @ref)\n\
             (expression_list (identifier) @ref)\n\
             (argument_list (identifier) @ref)\n\
             (literal_value (literal_element (identifier) @ref))\n\
             (keyed_element value: (literal_element (identifier) @ref))\n\
             (binary_expression left: (identifier) @ref)\n\
             (binary_expression right: (identifier) @ref)\n\
             (unary_expression operand: (identifier) @ref)\n\
             (parenthesized_expression (identifier) @ref)\n\
             (index_expression operand: (identifier) @ref)\n\
             (index_expression index: (identifier) @ref)\n\
             (type_assertion_expression operand: (identifier) @ref)\n\
             (type_conversion_expression operand: (identifier) @ref)\n\
             (type_alias name: (type_identifier) @def.struct)\n\
             (type_parameter_declaration name: (identifier) @def.binding)\n\
             (method_declaration receiver: (parameter_list (parameter_declaration \
                type: [(generic_type type_arguments: (type_arguments (type_elem (type_identifier) @def.binding))) \
                       (pointer_type (generic_type type_arguments: (type_arguments (type_elem (type_identifier) @def.binding))))])))\n\
             (parameter_declaration name: (identifier) @def.binding)\n\
             (variadic_parameter_declaration name: (identifier) @def.binding)\n\
             (short_var_declaration left: (expression_list (identifier) @def.binding))\n\
             (var_spec name: (identifier) @def.binding)\n\
             (const_spec name: (identifier) @def.binding)\n\
             (range_clause left: (expression_list (identifier) @def.binding))\n\
             (type_switch_statement alias: (expression_list (identifier) @def.binding))\n\
             (import_spec !name path: (_) @import)\n\
             (import_spec name: (package_identifier) @import)\n\
             (qualified_type package: (package_identifier) @ref)\n\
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
