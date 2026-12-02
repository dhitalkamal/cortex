//! Facts about a definition read from the tree around its name: the type it
//! belongs to, whether it is visible outside its module, and whether it
//! carries an attribute.

use ropey::Rope;
use tree_sitter::Node;

use crate::lang::Lang;
use crate::walk::Up;

/// The byte ranges of the inline rust `mod x { .. }` bodies overlapping
/// lo..hi. Inline mods only nest as items, so this walks items, jumping to
/// the first one at lo: a keystroke re-extract stays off the rest of the file.
pub(crate) fn inline_mod_bodies(root: Node, lo: usize, hi: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        let mut c = n.walk();
        if c.goto_first_child_for_byte(lo).is_none() {
            continue;
        }
        loop {
            let item = c.node();
            if item.start_byte() >= hi {
                break;
            }
            if let Some(body) = (item.kind() == "mod_item")
                .then(|| item.child_by_field_name("body"))
                .flatten()
            {
                out.push((body.start_byte(), body.end_byte()));
                stack.push(body);
            }
            if !c.goto_next_sibling() {
                break;
            }
        }
    }
    out
}

/// The start of the innermost inline mod body (from `inline_mod_bodies`)
/// around a byte, `None` at file level.
pub(crate) fn inline_mod_at(bodies: &[(usize, usize)], byte: usize) -> Option<usize> {
    bodies
        .iter()
        .filter(|(lo, hi)| byte >= *lo && byte < *hi)
        .map(|(lo, _)| *lo)
        .max()
}

/// The type a definition is a member of: the enclosing `impl` type (Rust) or
/// class (Python/TypeScript/JavaScript). `None` for free functions.
/// ts/js: the namespace a definition sits directly inside (`namespace N { type
/// T = 1 }` gives `N`; the innermost one for nested namespaces, and the last
/// segment of `namespace A.B`). `None` for anything in a function or class
/// body, and for `module "x"` augmentations.
pub(crate) fn namespace_container<'t>(
    node: Node<'t>,
    rope: &Rope,
    up: &impl Up<'t>,
) -> Option<String> {
    let mut cur = up.up(node);
    while let Some(p) = cur {
        match p.kind() {
            "statement_block" => {
                let owner = up.up(p).filter(|o| o.kind() == "internal_module")?;
                let name = owner.child_by_field_name("name")?;
                let last = if name.kind() == "nested_identifier" {
                    name.named_child(name.named_child_count().checked_sub(1)?)?
                } else {
                    name
                };
                return Some(rope.byte_slice(last.byte_range()).to_string());
            }
            // a class or function body is its own container
            "class_body" | "program" => return None,
            _ => cur = up.up(p),
        }
    }
    None
}

pub(crate) fn container_of<'t>(node: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> Option<String> {
    let mut current = up.up(node);
    while let Some(parent) = current {
        match parent.kind() {
            "impl_item" => {
                let ty = parent.child_by_field_name("type")?;
                let text = rope.byte_slice(ty.byte_range()).to_string();
                // `W<T>` is the type `W`: drop generic arguments before the path
                let bare = text.split('<').next().unwrap_or(&text);
                return Some(bare.rsplit("::").next().unwrap_or(bare).to_string());
            }
            // a named struct field belongs to its struct; a field of a
            // struct-like enum variant belongs to the variant, which is also
            // what a literal or pattern names (`E::Parse { value }`)
            // a variant belongs to its enum
            "struct_item" | "union_item" | "enum_variant" | "enum_item" => {
                let name = parent.child_by_field_name("name")?;
                if name.id() == node.id() {
                    current = up.up(parent);
                    continue;
                }
                return Some(rope.byte_slice(name.byte_range()).to_string());
            }
            // rust trait default methods and associated items belong to the trait
            "trait_item"
            | "class_definition"
            | "class_declaration"
            | "abstract_class_declaration" => {
                let name = parent.child_by_field_name("name")?;
                // a class is not a member of itself: its container is the
                // class around it, if any
                if name.id() == node.id() {
                    current = up.up(parent);
                    continue;
                }
                return Some(rope.byte_slice(name.byte_range()).to_string());
            }
            // python: a def nested in another def is a local function, not a
            // member of the class around the outer one
            "function_definition"
                if parent
                    .child_by_field_name("name")
                    .is_some_and(|n| n.id() != node.id()) =>
            {
                return None;
            }
            // go: a method_declaration binds its type through a receiver
            // (`func (c Config) m()` / `func (c *Config) m()`). only go has this
            // field; java's method_declaration has none, so it keeps walking to
            // its enclosing class above.
            "method_declaration" => {
                if let Some(recv) = parent.child_by_field_name("receiver") {
                    if let Some(ty) = go_receiver_type(recv, rope) {
                        return Some(ty);
                    }
                }
                current = up.up(parent);
            }
            _ => current = up.up(parent),
        }
    }
    None
}

/// The type name of a Go method receiver, stripping a leading pointer:
/// `(c Config)` and `(c *Config)` both yield `Config`.
fn go_receiver_type(receiver: Node, rope: &Rope) -> Option<String> {
    let param = receiver.named_child(0)?; // parameter_declaration
    let ty = param.child_by_field_name("type")?;
    type_name(ty, rope)
}

/// The bare type name of a type node, unwrapping a Go `pointer_type` (`*Config`).
fn type_name(node: Node, rope: &Rope) -> Option<String> {
    match node.kind() {
        "type_identifier" => Some(rope.byte_slice(node.byte_range()).to_string()),
        "pointer_type" => node.named_child(0).and_then(|c| type_name(c, rope)),
        _ => None,
    }
}

/// Whether a definition (`node` is its name) is visible outside its module/file.
/// Conservative: returns true whenever visibility can't be determined, so a
/// public definition is never mistaken for private.
pub(crate) fn is_exported<'t>(
    node: Node<'t>,
    lang: Lang,
    name: &str,
    may_declare: bool,
    up: &impl Up<'t>,
) -> bool {
    match lang {
        // rust: a module-level item is public only with a `pub` visibility_modifier.
        Lang::Rust => enclosing_has_child(node, "visibility_modifier", up),
        // go: exported iff the name begins with an uppercase letter.
        Lang::Go => name.chars().next().is_some_and(char::is_uppercase),
        // ts/js: exported iff the declaration sits under an `export_statement`.
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => ts_is_exported(node, may_declare, up),
        // java: exported unless an explicit `private` modifier (package-private,
        // protected, and public are all reachable elsewhere, so not flagged).
        Lang::Java => !java_is_private(node, up),
        // python: private only by the single-underscore convention; dunders
        // (`__init__`) are implicitly-called, so treated as exported.
        Lang::Python => !(name.starts_with('_') && !name.starts_with("__")),
        // languages without a visibility notion: treat everything as exported.
        _ => true,
    }
}

/// ts/js: the declaration the name belongs to sits directly under an
/// `export_statement`, or is a member of an exported class. A local inside an
/// exported function is not exported.
fn ts_is_exported<'t>(node: Node<'t>, may_declare: bool, up: &impl Up<'t>) -> bool {
    // anything under `declare` (including `declare module "x" { .. }`
    // augmentations) describes something outside this file's own scope
    // (every ambient declaration starts with the `declare` keyword, so a file
    // without that word needs no walk to the root)
    let mut anc = if may_declare { up.up(node) } else { None };
    while let Some(a) = anc {
        if a.kind() == "ambient_declaration" {
            return true;
        }
        anc = up.up(a);
    }
    // `export declare namespace N {}` wraps the declaration in an ambient node
    let under_export = |decl: Node<'t>| {
        let mut p = up.up(decl);
        if p.is_some_and(|p| p.kind() == "ambient_declaration") {
            p = p.and_then(|p| up.up(p));
        }
        p.is_some_and(|p| p.kind() == "export_statement")
    };
    let mut decl = up.up(node);
    while let Some(d) = decl {
        match d.kind() {
            "method_definition" => {
                return up
                    .up(d)
                    .and_then(|body| up.up(body))
                    .is_some_and(under_export);
            }
            // a destructured name belongs to the declarator its pattern sits in
            "nested_identifier"
            | "variable_declarator"
            | "object_pattern"
            | "array_pattern"
            | "pair_pattern"
            | "assignment_pattern"
            | "object_assignment_pattern"
            | "rest_pattern" => decl = up.up(d),
            _ => return under_export(d),
        }
    }
    false
}

/// Whether the def's item (its parent, or grandparent) has a direct child of
/// the given kind - used for Rust's `visibility_modifier`.
fn enclosing_has_child<'t>(node: Node<'t>, kind: &str, up: &impl Up<'t>) -> bool {
    let mut cur = up.up(node);
    for _ in 0..2 {
        let Some(p) = cur else { return false };
        if child_of_kind(p, kind).is_some() {
            return true;
        }
        cur = up.up(p);
    }
    false
}

/// Whether a Java member declaration carries a `private` modifier.
fn java_is_private<'t>(node: Node<'t>, up: &impl Up<'t>) -> bool {
    let mut cur = up.up(node);
    while let Some(p) = cur {
        if matches!(
            p.kind(),
            "method_declaration"
                | "field_declaration"
                | "class_declaration"
                | "interface_declaration"
                | "constructor_declaration"
        ) {
            return child_of_kind(p, "modifiers")
                .is_some_and(|m| child_of_kind(m, "private").is_some());
        }
        cur = up.up(p);
    }
    false
}

/// Whether a definition (`node` is its name) carries an attribute. Rust
/// attributes are `attribute_item` nodes preceding the item as siblings, so we
/// check the item's previous sibling. A python decorator wraps the def in a
/// `decorated_definition`; it registers the def with something cortex cannot
/// see (a router, a fixture registry), so the def counts the same way, and so
/// does a python protocol or test hook (see `python_refs::is_hook`).
pub(crate) fn is_attributed<'t>(node: Node<'t>, lang: Lang, rope: &Rope, up: &impl Up<'t>) -> bool {
    let item = up.up(node);
    match lang {
        // a rust member of `impl Trait for X` is reached through its trait
        Lang::Rust => in_trait_impl(node, up) || item.is_some_and(has_attribute_before),
        // a method of an object literal is a property any consumer reads
        // and a type assertion alias is read by the compiler, not by name
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            (item.is_some_and(|i| i.kind() == "method_definition")
                && item
                    .and_then(|i| up.up(i))
                    .is_some_and(|p| p.kind() == "object"))
                || crate::ts_assert::is_assertion_alias(node, rope, up)
        }
        Lang::Python => {
            item.and_then(|item| up.up(item))
                .is_some_and(|p| p.kind() == "decorated_definition")
                || crate::python_refs::is_hook(node, rope, up)
                || crate::python_branches::is_branch_twin(node, rope, up)
        }
        _ => false,
    }
}

/// Whether an `attribute_item` precedes `item`, looking back over comments
/// (`#[test]`, `#[ignore]`, `// slow`, `fn ..`) and stacked attributes.
fn has_attribute_before(item: Node) -> bool {
    let mut prev = item.prev_sibling();
    while let Some(p) = prev {
        match p.kind() {
            "attribute_item" => return true,
            "line_comment" | "block_comment" => prev = p.prev_sibling(),
            _ => return false,
        }
    }
    false
}

/// Whether the item is a member of `impl Trait for Type`: the trait, not a
/// call site in the program, is what reaches it.
pub(crate) fn in_trait_impl<'t>(node: Node<'t>, up: &impl Up<'t>) -> bool {
    let mut cur = up.up(node);
    while let Some(p) = cur {
        match p.kind() {
            "impl_item" => return p.child_by_field_name("trait").is_some(),
            // a nested fn body is a different item
            "function_item" if p.child_by_field_name("name") != Some(node) => return false,
            _ => cur = up.up(p),
        }
    }
    false
}

/// The first child of `node` (named or anonymous) with the given kind.
fn child_of_kind<'a>(node: Node<'a>, kind: &str) -> Option<Node<'a>> {
    (0..node.child_count())
        .filter_map(|i| node.child(i))
        .find(|c| c.kind() == kind)
}
