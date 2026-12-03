//! rust fn return types of a file, as (container, name, return type text).
//! A side table for the index: it lets a `let x = Foo::new()` find what
//! `new` returns without re-reading the file.

use ropey::Rope;
use tree_sitter::{Node, Tree};

use crate::lang::Lang;

/// `(container, fn name, return type text)`; the container is the impl's
/// type or the trait's name, None for a free fn; the type is empty when the
/// fn declares none.
pub(crate) type RustReturn = (Option<String>, String, String);

pub(crate) fn rust_returns(lang: Lang, tree: &Tree, rope: &Rope) -> Vec<RustReturn> {
    let mut out = Vec::new();
    if lang == Lang::Rust {
        walk(tree.root_node(), None, rope, &mut out);
    }
    out
}

fn walk(n: Node, container: Option<&str>, rope: &Rope, out: &mut Vec<RustReturn>) {
    match n.kind() {
        "impl_item" => {
            // an impl on a non-named type (tuple, ref, slice) has no container
            if let Some(name) = n
                .child_by_field_name("type")
                .and_then(type_name)
                .map(|t| text(t, rope))
            {
                walk_children(n, Some(&name), rope, out);
            }
        }
        "trait_item" => {
            if let Some(name) = n.child_by_field_name("name").map(|t| text(t, rope)) {
                walk_children(n, Some(&name), rope, out);
            }
        }
        "function_item" => {
            if let Some(name) = n.child_by_field_name("name") {
                let ret = n
                    .child_by_field_name("return_type")
                    .map(|r| text(r, rope))
                    .unwrap_or_default();
                out.push((container.map(str::to_string), text(name, rope), ret));
            }
            // fns nested in a body are free fns
            walk_children(n, None, rope, out);
        }
        "source_file" | "mod_item" | "declaration_list" | "block" => {
            walk_children(n, container, rope, out);
        }
        _ => {}
    }
}

fn walk_children(n: Node, container: Option<&str>, rope: &Rope, out: &mut Vec<RustReturn>) {
    for c in n.named_children(&mut n.walk()) {
        walk(c, container, rope, out);
    }
}

/// The name node of a plain named type: `Foo`, `a::Foo`, `Foo<T>`.
fn type_name(n: Node) -> Option<Node> {
    match n.kind() {
        "type_identifier" => Some(n),
        "scoped_type_identifier" => n.child_by_field_name("name"),
        "generic_type" => n.child_by_field_name("type").and_then(type_name),
        _ => None,
    }
}

fn text(n: Node, rope: &Rope) -> String {
    rope.byte_slice(n.byte_range()).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(lang: Lang, src: &str) -> Vec<RustReturn> {
        let mut p = tree_sitter::Parser::new();
        p.set_language(&lang.ts_language()).unwrap();
        let tree = p.parse(src, None).unwrap();
        rust_returns(lang, &tree, &Rope::from_str(src))
    }

    fn row(c: Option<&str>, n: &str, r: &str) -> RustReturn {
        (c.map(str::to_string), n.to_string(), r.to_string())
    }

    #[test]
    fn inherent_and_trait_impls() {
        let got = parse(
            Lang::Rust,
            "impl Foo { fn new() -> Foo { Foo } fn run(&self) {} }\n\
             impl Tr for Bar { fn make() -> Self { Bar } }\n\
             trait T { fn dflt() -> u8 { 1 } }",
        );
        assert_eq!(
            got,
            vec![
                row(Some("Foo"), "new", "Foo"),
                row(Some("Foo"), "run", ""),
                row(Some("Bar"), "make", "Self"),
                row(Some("T"), "dflt", "u8"),
            ]
        );
    }

    #[test]
    fn generic_and_scoped_impl_types() {
        let got = parse(
            Lang::Rust,
            "impl<T> Foo<T> { fn a() -> T { x } }\nimpl a::Baz { fn b() {} }\n\
             impl Tr for (u8, u8) { fn c() {} }\nimpl Tr for &str { fn d() {} }\n\
             impl Tr for [u8] { fn e() {} }",
        );
        assert_eq!(
            got,
            vec![row(Some("Foo"), "a", "T"), row(Some("Baz"), "b", "")]
        );
    }

    #[test]
    fn free_and_nested_fns_have_no_container() {
        let got = parse(
            Lang::Rust,
            "fn top() -> Option<Foo> { fn inner() -> u8 { 1 } None }\n\
             mod m { pub fn deep() -> String { s } }",
        );
        assert_eq!(
            got,
            vec![
                row(None, "top", "Option<Foo>"),
                row(None, "inner", "u8"),
                row(None, "deep", "String"),
            ]
        );
    }

    #[test]
    fn other_languages_give_nothing() {
        assert!(parse(Lang::Python, "def f(): pass").is_empty());
    }
}
