//! `receiver.name` member uses (a method call, a property read, a method
//! passed as a value). The plain tags query does not capture them because
//! the receiver's type is usually unknown, so they live in their own role:
//! resolution decides later whether each one is a precise use of one type's
//! method or only a possible use of every method with that name.

use std::sync::OnceLock;

use ropey::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, Query, QueryCursor};

use crate::lang::Lang;
use crate::symbol_meta::container_of;
use crate::symbols::{binding_scope, RopeText};
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// The `module` marker on a member ref whose receiver is the enclosing
/// type itself (`self`, `this`, `cls`).
pub(crate) const SELF_RECEIVER: &str = "self";

/// Language families whose grammars share a member query.
fn slot(lang: Lang) -> Option<usize> {
    match lang {
        Lang::Rust => Some(0),
        Lang::Python => Some(1),
        Lang::Go => Some(2),
        Lang::TypeScript => Some(3),
        Lang::Tsx => Some(4),
        Lang::JavaScript => Some(5),
        _ => None,
    }
}

/// Receiver and member name captures. Python and the ts/js family count a
/// plain attribute read too (properties, getters, bound methods passed as
/// values); rust and go count calls only, since a field read is not a use of a
/// method there.
fn member_query_text(lang: Lang) -> &'static str {
    match lang {
        Lang::Rust => {
            "(call_expression function: (field_expression value: (_) @recv field: (field_identifier) @name))\n\
             (call_expression function: (generic_function function: \
                (field_expression value: (_) @recv field: (field_identifier) @name)))"
        }
        Lang::Python => "(attribute object: (_) @recv attribute: (identifier) @name)",
        Lang::Go => "(selector_expression operand: (_) @recv field: (field_identifier) @name)",
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => {
            "(member_expression object: (_) @recv property: (property_identifier) @name)"
        }
        _ => "",
    }
}

/// A query is compiled once per language for the whole process.
fn cached<'a>(
    cells: &'a [OnceLock<Query>; 6],
    lang: Lang,
    text: &str,
) -> Option<&'a Query> {
    let i = slot(lang)?;
    Some(cells[i].get_or_init(|| {
        Query::new(&lang.ts_language(), text).expect("valid member query")
    }))
}

fn member_query(lang: Lang) -> Option<&'static Query> {
    static CELLS: [OnceLock<Query>; 6] = [const { OnceLock::new() }; 6];
    cached(&CELLS, lang, member_query_text(lang))
}

fn bindings_query(lang: Lang) -> Option<&'static Query> {
    static CELLS: [OnceLock<Query>; 6] = [const { OnceLock::new() }; 6];
    cached(&CELLS, lang, lang.bindings_query())
}

/// Member refs in `[lo, hi)`: each carries the receiver's type in
/// `container` when it is cheap to know (a `self` receiver, or a local with a
/// declared type) and `module == Some("self")` for the former.
pub(crate) fn extract(
    tree: &tree_sitter::Tree,
    rope: &Rope,
    file: FileId,
    lo: usize,
    hi: usize,
    lang: Lang,
) -> Vec<Symbol> {
    let Some(query) = member_query(lang) else {
        return vec![];
    };
    let names = query.capture_names();
    let typed = typed_locals(tree, rope, lo, hi, lang);
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(lo..hi);
    let mut out = Vec::new();
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        let (mut recv, mut name) = (None, None);
        for cap in m.captures {
            match names[cap.index as usize] {
                "recv" => recv = Some(cap.node),
                "name" => name = Some(cap.node),
                _ => {}
            }
        }
        let (Some(recv), Some(name)) = (recv, name) else {
            continue;
        };
        let (container, module) = receiver_type(recv, rope, lang, &typed);
        let range = name.byte_range();
        out.push(Symbol {
            name: rope.byte_slice(range.clone()).to_string(),
            role: SymbolRole::MemberRef,
            file,
            start_byte: range.start,
            end_byte: range.end,
            scope: None,
            kind: SymbolKind::Reference,
            module,
            container,
            exported: false,
            attributed: false,
            quiet: false,
            inline_mod: None,
        });
    }
    out
}

/// (type, marker) for a receiver: the enclosing type for `self`-like
/// receivers, a declared type for a typed local, else nothing.
fn receiver_type(
    recv: Node,
    rope: &Rope,
    lang: Lang,
    typed: &[(String, String, usize, usize)],
) -> (Option<String>, Option<String>) {
    let text = rope.byte_slice(recv.byte_range()).to_string();
    let selfish = match lang {
        Lang::Rust => recv.kind() == "self",
        Lang::Python => recv.kind() == "identifier" && (text == "self" || text == "cls"),
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => recv.kind() == "this",
        _ => false,
    };
    if selfish {
        return match container_of(recv, rope) {
            Some(c) => (Some(c), Some(SELF_RECEIVER.to_string())),
            None => (None, None),
        };
    }
    if recv.kind() != "identifier" {
        return (None, None);
    }
    let at = recv.start_byte();
    let best = typed
        .iter()
        .filter(|(n, _, lo, hi)| *n == text && at >= *lo && at < *hi)
        .min_by_key(|(_, _, lo, hi)| hi - lo);
    (best.map(|(_, ty, _, _)| ty.clone()), None)
}

/// Typed locals and parameters (name, type, scope) in the window.
fn typed_locals(
    tree: &tree_sitter::Tree,
    rope: &Rope,
    lo: usize,
    hi: usize,
    lang: Lang,
) -> Vec<(String, String, usize, usize)> {
    let Some(query) = bindings_query(lang) else {
        return vec![];
    };
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    cursor.set_byte_range(lo..hi);
    let mut out = Vec::new();
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        let (mut name, mut ty) = (None, None);
        for cap in m.captures {
            match names[cap.index as usize] {
                "name" => name = Some(cap.node),
                "type" => ty = Some(cap.node),
                _ => {}
            }
        }
        let (Some(n), Some(t)) = (name, ty) else {
            continue;
        };
        let Some((slo, shi)) = binding_scope(n) else {
            continue;
        };
        let ty = rope.byte_slice(t.byte_range()).to_string();
        if ty != "var" && ty != "auto" {
            out.push((rope.byte_slice(n.byte_range()).to_string(), ty, slo, shi));
        }
    }
    out
}
