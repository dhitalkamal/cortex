use tree_sitter::{Node, Tree};

/// A "sub is-a sup" inheritance edge (impl/extends/subclass).
pub struct Edge {
    pub sub: String,
    pub sup: String,
}

fn text<'a>(node: Node, src: &'a str) -> &'a str {
    &src[node.byte_range()]
}

/// The last path segment of a possibly-qualified name (`crate::Foo` -> `Foo`).
fn leaf(name: &str) -> String {
    name.rsplit(|c| c == ':' || c == '.')
        .next()
        .unwrap_or(name)
        .to_string()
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
                    sub: leaf(text(ty, src)),
                    sup: leaf(text(tr, src)),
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
                        heritage(child, src, &sub, out);
                    }
                }
            }
        }
        _ => {}
    }
}

fn heritage(node: Node, src: &str, sub: &str, out: &mut Vec<Edge>) {
    let mut cursor = node.walk();
    for child in node.children(&mut cursor) {
        if matches!(child.kind(), "identifier" | "type_identifier") {
            out.push(Edge {
                sub: sub.to_string(),
                sup: leaf(text(child, src)),
            });
        }
        heritage(child, src, sub, out);
    }
}
