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

/// typescript parameter and catch bindings (@def.binding, scoped to the whole
/// function or catch clause by symbols::local_binding_scope). typescript wraps
/// every formal parameter in required_parameter or optional_parameter, whose
/// pattern is an identifier, a destructuring pattern or a rest pattern. only
/// valid for the typescript and tsx grammars.
macro_rules! ts_params {
    () => {
        "(arrow_function parameter: (identifier) @def.binding)\n\
         (catch_clause parameter: (identifier) @def.binding)\n\
         (required_parameter pattern: (identifier) @def.binding)\n\
         (optional_parameter pattern: (identifier) @def.binding)\n\
         (required_parameter pattern: (rest_pattern (identifier) @def.binding))\n\
         (required_parameter pattern: (array_pattern (identifier) @def.binding))\n\
         (required_parameter pattern: (object_pattern (shorthand_property_identifier_pattern) @def.binding))\n\
         (required_parameter pattern: (object_pattern (object_assignment_pattern left: (shorthand_property_identifier_pattern) @def.binding)))\n\
         (required_parameter pattern: (object_pattern (pair_pattern value: (identifier) @def.binding)))\n\
         (required_parameter pattern: (object_pattern (pair_pattern value: (assignment_pattern left: (identifier) @def.binding))))\n\
         (required_parameter pattern: (object_pattern (rest_pattern (identifier) @def.binding)))"
    };
}
