//! name/type pairs the type inferer reads: typed local bindings and declared
//! function return types, pulled from `@name`/`@type` query captures.

use ropey::Rope;
use streaming_iterator::StreamingIterator;
use tree_sitter::{Query, QueryCursor, Tree};

use crate::symbol_meta::container_of;
use crate::symbols::{binding_scope, RopeText};

/// A local variable/parameter and its inferred type, visible within a byte
/// range: `(name, type, scope_lo, scope_hi)`.
pub type Binding = (String, String, usize, usize);

/// Pair each `@name` capture with its `@type` within a match, scoping the
/// binding to the name's enclosing block.
pub fn extract_bindings(query: &Query, tree: &Tree, rope: &Rope) -> Vec<Binding> {
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut out = Vec::new();
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        let mut name_node = None;
        let mut type_node = None;
        for cap in m.captures {
            match names[cap.index as usize] {
                "name" => name_node = Some(cap.node),
                "type" => type_node = Some(cap.node),
                _ => {}
            }
        }
        if let (Some(nn), Some(tn)) = (name_node, type_node) {
            if let Some((lo, hi)) = binding_scope(nn) {
                let name = rope.byte_slice(nn.byte_range()).to_string();
                let ty = rope.byte_slice(tn.byte_range()).to_string();
                // `var` (java/ts) and `auto` (c++) are inference placeholders, not
                // real types; skip them so value-based inference drives instead.
                if ty == "var" || ty == "auto" {
                    continue;
                }
                out.push((name, ty, lo, hi));
            }
        }
    }
    out
}

/// A function/method's declared return type: `(container, name, return_type)`,
/// where `container` is the enclosing `impl`/class type (`None` for free
/// functions). Container-keyed so `Config::build -> Widget` and `Other::build ->
/// Thing` don't collide during method-chain inference.
pub type TypedReturn = (Option<String>, String, String);

/// Extract each function/method's return type with its container (`@fname` ->
/// `@ret`, container from the enclosing `impl`/class).
pub fn extract_typed_returns(query: &Query, tree: &Tree, rope: &Rope) -> Vec<TypedReturn> {
    let names = query.capture_names();
    let mut cursor = QueryCursor::new();
    let mut out = Vec::new();
    let mut it = cursor.matches(query, tree.root_node(), RopeText { rope });
    while let Some(m) = it.next() {
        let mut fname = None;
        let mut ret = None;
        for cap in m.captures {
            match names[cap.index as usize] {
                "fname" => fname = Some(cap.node),
                "ret" => ret = Some(cap.node),
                _ => {}
            }
        }
        if let (Some(fnn), Some(rn)) = (fname, ret) {
            out.push((
                container_of(fnn, rope, &crate::walk::Plain),
                rope.byte_slice(fnn.byte_range()).to_string(),
                rope.byte_slice(rn.byte_range()).to_string(),
            ));
        }
    }
    out
}
