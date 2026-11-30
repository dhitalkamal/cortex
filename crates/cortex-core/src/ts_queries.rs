/// module-level values: top-level const, let and var (exported or not) and
/// every name bound by a top-level destructuring. one def per name; function
/// values are dropped in ts_ns::filter_capture. shared by all four grammars.
macro_rules! module_consts {
    () => {
        "(program (_ (variable_declarator name: (identifier) @def.const)))\n\
         (program (export_statement (_ (variable_declarator name: (identifier) @def.const))))\n\
         (program (_ (variable_declarator name: (object_pattern (shorthand_property_identifier_pattern) @def.const))))\n\
         (program (export_statement (_ (variable_declarator name: (object_pattern (shorthand_property_identifier_pattern) @def.const)))))\n\
         (program (_ (variable_declarator name: (object_pattern (pair_pattern value: (identifier) @def.const)))))\n\
         (program (export_statement (_ (variable_declarator name: (object_pattern (pair_pattern value: (identifier) @def.const))))))\n\
         (program (_ (variable_declarator name: (array_pattern (identifier) @def.const))))\n\
         (program (export_statement (_ (variable_declarator name: (array_pattern (identifier) @def.const)))))"
    };
}

/// shared typescript tags query, a macro so it can be used inside concat!.
macro_rules! ts_tags {
    () => {
        "(function_declaration name: (identifier) @def.function)\n\
                 (generator_function_declaration name: (identifier) @def.function)\n\
                 (function_signature name: (identifier) @def.function)\n\
                 (variable_declarator name: (identifier) @def.function value: [(arrow_function) (function_expression)])\n\
                 (class_declaration name: (type_identifier) @def.class)\n\
                 (interface_declaration name: (type_identifier) @def.interface)\n\
                 (type_alias_declaration name: (type_identifier) @def.type)\n\
                 (enum_declaration name: (identifier) @def.enum)\n\
                 (abstract_class_declaration name: (type_identifier) @def.class)\n\
                 (internal_module name: (identifier) @def.class)\n\
                 (internal_module name: (nested_identifier . (identifier) @def.class))\n\
                 (method_definition name: (property_identifier) @def.method)\n\
                 (type_identifier) @ref.type\n\
                 (import_specifier name: (identifier) @import !alias)\n\
                 (import_specifier alias: (identifier) @import)\n\
                 (namespace_import (identifier) @import)\n\
                 (import_clause (identifier) @import)\n\
         (export_statement \"*\" source: (string (string_fragment) @import.star))\n\
                 (export_statement \"*\" source: (string (string_fragment) @import.star))\n\
                 (call_expression function: (import) arguments: (arguments . (string (string_fragment)) @import.dyn))\n\
                 (variable_declarator name: (object_pattern (shorthand_property_identifier_pattern) @import.dyn.bind) value: (await_expression (call_expression function: (import))))\n\
                 (variable_declarator name: (object_pattern (pair_pattern value: (identifier) @import.dyn.bind)) value: (await_expression (call_expression function: (import))))\n\
                 (variable_declarator name: (identifier) @import.dyn.bind value: (await_expression (call_expression function: (import))))\n\
(member_expression object: (identifier) property: (property_identifier) @ref.nsmember)\n\
                 (nested_type_identifier module: (identifier) name: (type_identifier) @ref.nstype)\n\
                 (identifier) @ref\n\
                 (shorthand_property_identifier) @ref"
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
         (jsx_expression (identifier) @ref)\n\
         ((variable_declarator name: (identifier) @def.function) (#match? @def.function \"^[A-Z]\"))"
    };
}

/// typescript parameter and catch bindings (@def.binding, scoped to the whole
/// function or catch clause by scope::local_binding_scope). generic type
/// parameters bind here too, scoped to their declaration. the grammar cannot
/// parse variance modifiers (`out T`, `in out T`), so a parameter that follows
/// one sits in an error node: identifiers there bind (the query matches any
/// error node, symbols::extract_range keeps only type parameter lists), and the modifier words
/// are dropped in symbols::extract_range. typescript wraps
/// every formal parameter in required_parameter or optional_parameter, whose
/// pattern is an identifier or a destructuring/rest pattern (see ts_patterns). only
/// valid for the typescript and tsx grammars.
macro_rules! ts_params {
    () => {
        "(arrow_function parameter: (identifier) @def.binding)\n\
         (catch_clause parameter: (identifier) @def.binding)\n\
         (required_parameter pattern: (identifier) @def.binding)\n\
         (optional_parameter pattern: (identifier) @def.binding)\n\
         (function_expression name: (identifier) @def.binding)\n\
         (class name: (type_identifier) @def.binding)\n\
         (type_parameter name: (type_identifier) @def.binding)\n\
         (ERROR (identifier) @def.binding)\n\
         (mapped_type_clause name: (type_identifier) @def.binding)\n\
         (infer_type (type_identifier) @def.binding)\n\
         (import_alias . (identifier) @def.binding)\n\
         (import_require_clause . (identifier) @def.binding)"
    };
}

/// typescript destructuring pattern bindings. patterns can nest to any depth
/// and tree-sitter queries match descendants, so these node-level forms cover
/// parameters, declarations and for-in/of heads alike without naming the
/// parent. scope comes from scope::local_binding_scope.
macro_rules! ts_patterns {
    () => {
        "(shorthand_property_identifier_pattern) @def.binding\n\
         (pair_pattern value: (identifier) @def.binding)\n\
         (assignment_pattern left: (identifier) @def.binding)\n\
         (array_pattern (identifier) @def.binding)\n\
         (rest_pattern (identifier) @def.binding)"
    };
}

/// typescript local variable bindings: const/let/var declarators and for-in/of
/// loop variables (destructured ones come from ts_patterns).
macro_rules! ts_locals {
    () => {
        "(variable_declarator name: (identifier) @def.binding)\n\
         (for_in_statement left: (identifier) @def.binding)"
    };
}

/// javascript tags: the ts_tags subset the javascript grammar has (no type
/// nodes, class names are plain identifiers).
macro_rules! js_tags {
    () => {
        "(function_declaration name: (identifier) @def.function)\n\
         (generator_function_declaration name: (identifier) @def.function)\n\
         (variable_declarator name: (identifier) @def.function value: [(arrow_function) (function_expression)])\n\
         (class_declaration name: (identifier) @def.class)\n\
         (method_definition name: (property_identifier) @def.method)\n\
         (import_specifier name: (identifier) @import !alias)\n\
         (import_specifier alias: (identifier) @import)\n\
         (namespace_import (identifier) @import)\n\
         (import_clause (identifier) @import)\n\
         (call_expression function: (import) arguments: (arguments . (string (string_fragment)) @import.dyn))\n\
         (variable_declarator name: (object_pattern (shorthand_property_identifier_pattern) @import.dyn.bind) value: (await_expression (call_expression function: (import))))\n\
         (variable_declarator name: (object_pattern (pair_pattern value: (identifier) @import.dyn.bind)) value: (await_expression (call_expression function: (import))))\n\
         (variable_declarator name: (identifier) @import.dyn.bind value: (await_expression (call_expression function: (import))))\n\
         (member_expression object: (identifier) property: (property_identifier) @ref.nsmember)\n\
         (identifier) @ref\n\
         (shorthand_property_identifier) @ref"
    };
}

/// javascript parameter and catch bindings; formal parameters are bare
/// identifiers (defaults and rest come from ts_patterns).
macro_rules! js_params {
    () => {
        "(arrow_function parameter: (identifier) @def.binding)\n\
         (catch_clause parameter: (identifier) @def.binding)\n\
         (formal_parameters (identifier) @def.binding)\n\
         (function_expression name: (identifier) @def.binding)\n\
         (class name: (identifier) @def.binding)"
    };
}
