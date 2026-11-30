use tree_sitter::{Node, Tree};

/// A "sub is-a sup" inheritance edge (impl/extends/subclass).
pub struct Edge {
    pub sub: String,
    pub sup: String,
    /// start byte of the sub type's name token
    pub sub_at: usize,
    /// start byte of the super type's name token
    pub sup_at: usize,
}

/// The identifier that names a possibly qualified or generic type
/// (`crate::a::Foo<T>` -> `Foo`).
fn name_node(node: Node) -> Node {
    let inner = match node.kind() {
        "scoped_identifier" | "scoped_type_identifier" => node.child_by_field_name("name"),
        "generic_type" => node.child_by_field_name("type"),
        _ => None,
    };
    inner.map_or(node, name_node)
}

fn text<'a>(node: Node, src: &'a str) -> &'a str {
    &src[node.byte_range()]
}

/// The last path segment of a possibly-qualified name (`crate::Foo` -> `Foo`).
fn leaf(name: &str) -> String {
    name.rsplit([':', '.']).next().unwrap_or(name).to_string()
}

/// Every inheritance edge in a file, read directly from the syntax tree. Uses
/// field lookups only, so an unexpected shape yields no edge rather than a
/// panic.
pub fn edges(tree: &Tree, src: &str) -> Vec<Edge> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(node) = stack.pop() {
        collect(node, src, &mut out);
        let mut cursor = node.walk();
        for child in node.named_children(&mut cursor) {
            stack.push(child);
        }
    }
    out
}

fn collect(node: Node, src: &str, out: &mut Vec<Edge>) {
    match node.kind() {
        // Rust: `impl Trait for Type`
        "impl_item" => {
            if let (Some(tr), Some(ty)) = (
                node.child_by_field_name("trait"),
                node.child_by_field_name("type"),
            ) {
                out.push(Edge {
                    sub: text(name_node(ty), src).to_string(),
                    sup: text(name_node(tr), src).to_string(),
                    sub_at: name_node(ty).start_byte(),
                    sup_at: name_node(tr).start_byte(),
                });
            }
        }
        // Python: `class Derived(Base):`
        "class_definition" => {
            if let (Some(name), Some(supers)) = (
                node.child_by_field_name("name"),
                node.child_by_field_name("superclasses"),
            ) {
                let sub = text(name, src).to_string();
                let mut cursor = supers.walk();
                for base in supers.named_children(&mut cursor) {
                    if base.kind() == "identifier" {
                        out.push(Edge {
                            sub: sub.clone(),
                            sup: leaf(text(base, src)),
                            sub_at: name.start_byte(),
                            sup_at: base.start_byte(),
                        });
                    }
                }
            }
        }
        // TypeScript: `class X extends Y implements Z`
        "class_declaration" => {
            if let Some(name) = node.child_by_field_name("name") {
                let sub = text(name, src).to_string();
                let mut cursor = node.walk();
                for child in node.named_children(&mut cursor) {
                    if child.kind() == "class_heritage" {
                        heritage(child, src, (&sub, name.start_byte()), out);
                    }
                }
            }
        }
        _ => {}
    }
}

/// Base types of a TS `class_heritage`. Only each base's own name is taken:
/// walking the whole subtree would make `Base<Arg>` inherit from `Arg`.
fn heritage(node: Node, src: &str, sub: (&str, usize), out: &mut Vec<Edge>) {
    let mut cursor = node.walk();
    for clause in node.named_children(&mut cursor) {
        if !matches!(clause.kind(), "extends_clause" | "implements_clause") {
            continue;
        }
        let mut inner = clause.walk();
        for base in clause.named_children(&mut inner) {
            if base.kind() != "type_arguments" {
                base_edges(base, src, sub, out);
            }
        }
    }
}

fn base_edges(node: Node, src: &str, sub: (&str, usize), out: &mut Vec<Edge>) {
    let named = match node.kind() {
        "identifier" | "type_identifier" => Some(node),
        "generic_type" => node.child_by_field_name("name"),
        "member_expression" => node.child_by_field_name("property"),
        "nested_type_identifier" => node.child_by_field_name("name"),
        _ => None,
    };
    match named {
        Some(n) if n.kind() == "generic_type" || n.kind() == "nested_type_identifier" => {
            base_edges(n, src, sub, out)
        }
        Some(n) => out.push(Edge {
            sub: sub.0.to_string(),
            sup: leaf(text(n, src)),
            sub_at: sub.1,
            sup_at: n.start_byte(),
        }),
        // call-expression bases (`Mixin(Base)`) keep the old walk over every identifier
        None => {
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                base_edges(child, src, sub, out);
            }
        }
    }
}
