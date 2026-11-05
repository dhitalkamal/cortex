//! Seeded identifier sampling from tree-sitter leaves.
use crate::model::{Pos, Role, Site};
use tree_sitter::{Node, Parser, Tree};

const IDENT_KINDS: &[&str] = &[
    "identifier",
    "type_identifier",
    "field_identifier",
    "shorthand_field_identifier",
];

/// items whose `name` field is the declared name
const NAMED_DECLS: &[&str] = &[
    "function_item",
    "function_signature_item",
    "struct_item",
    "enum_item",
    "union_item",
    "trait_item",
    "type_item",
    "const_item",
    "static_item",
    "mod_item",
    "macro_definition",
    "enum_variant",
    "associated_type",
    "field_declaration",
    "type_parameter",
    "const_parameter",
];

/// ancestors that make an identifier unresolvable for the oracle
const MACRO_KINDS: &[&str] = &[
    "token_tree",
    "macro_definition",
    "attribute_item",
    "inner_attribute_item",
];

/// every candidate identifier site in one rust file
pub fn sites(path_rel: &str, src: &str) -> Vec<Site> {
    let Some(tree) = parse(src) else {
        return Vec::new();
    };
    let bytes = src.as_bytes();
    let mut out = Vec::new();
    let mut cursor = tree.walk();
    // iterative pre-order walk, deep files would overflow a recursive one
    loop {
        let node = cursor.node();
        if IDENT_KINDS.contains(&node.kind()) {
            if let Some(site) = make_site(path_rel, bytes, node) {
                out.push(site);
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return out;
            }
        }
    }
}

fn parse(src: &str) -> Option<Tree> {
    let mut parser = Parser::new();
    parser
        .set_language(&tree_sitter_rust::LANGUAGE.into())
        .ok()?;
    parser.parse(src, None)
}

/// True when the identifier at 1-based (line, byte col) is `name` inside a
/// `use` declaration. The scorer uses it to recognise cortex stopping at the
/// in-repo import of an external item. A glob answer points at the path head
/// (`self`, `crate`, a module), never at the queried name, so it is rejected.
pub fn imports_name_at(src: &str, line: usize, col: usize, name: &str) -> bool {
    let Some(line_start) = src
        .split_inclusive('\n')
        .take(line.saturating_sub(1))
        .map(str::len)
        .try_fold(0usize, |acc, n| acc.checked_add(n))
    else {
        return false;
    };
    let byte = line_start + col.saturating_sub(1);
    if line == 0 || byte >= src.len() {
        return false;
    }
    let Some(tree) = parse(src) else {
        return false;
    };
    let Some(node) = tree.root_node().named_descendant_for_byte_range(byte, byte) else {
        return false;
    };
    if node.utf8_text(src.as_bytes()).ok() != Some(name) {
        return false;
    }
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.kind() == "use_declaration" {
            return true;
        }
        cur = p.parent();
    }
    false
}

fn make_site(path_rel: &str, src: &[u8], node: Node) -> Option<Site> {
    let name = node.utf8_text(src).ok()?;
    if name == "_" {
        return None;
    }
    let start = node.start_byte();
    let line_start = src[..start]
        .iter()
        .rposition(|&b| b == b'\n')
        .map_or(0, |i| i + 1);
    Some(Site {
        pos: Pos {
            path: path_rel.to_string(),
            line: node.start_position().row + 1,
            col: start - line_start + 1,
        },
        byte: start,
        name: name.to_string(),
        role: if is_decl(node) { Role::Decl } else { Role::Ref },
        in_macro: in_macro(node),
    })
}

fn is_name_of(node: Node, parent: Node) -> bool {
    parent
        .child_by_field_name("name")
        .is_some_and(|n| n.id() == node.id())
}

fn is_decl(node: Node) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if NAMED_DECLS.contains(&parent.kind()) {
        return is_name_of(node, parent);
    }
    if node.kind() != "identifier" {
        return false;
    }
    // binding: unwrap `mut x` / `&x` and look at where the pattern sits
    let mut top = node;
    while let Some(p) = top.parent() {
        if matches!(p.kind(), "mut_pattern" | "reference_pattern") {
            top = p;
        } else {
            break;
        }
    }
    let Some(owner) = top.parent() else {
        return false;
    };
    match owner.kind() {
        "let_declaration" | "parameter" => owner
            .child_by_field_name("pattern")
            .is_some_and(|p| p.id() == top.id()),
        // closure params have no field name, they are direct children
        "closure_parameters" => true,
        _ => false,
    }
}

fn in_macro(node: Node) -> bool {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if MACRO_KINDS.contains(&p.kind()) {
            return true;
        }
        cur = p.parent();
    }
    false
}

fn splitmix64(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// deterministic sample of up to n sites; same (sites, n, seed) -> same output on every machine
pub fn pick(sites: &[Site], n: usize, seed: u64) -> Vec<Site> {
    let len = sites.len();
    let take = n.min(len);
    let mut idx: Vec<usize> = (0..len).collect();
    let mut state = seed;
    // partial fisher-yates: only the first `take` slots get shuffled
    for i in 0..take {
        let span = (len - i) as u64;
        let j = i + (splitmix64(&mut state) % span) as usize;
        idx.swap(i, j);
    }
    let mut out: Vec<Site> = idx[..take].iter().map(|&i| sites[i].clone()).collect();
    out.sort_by(|a, b| a.pos.cmp(&b.pos));
    out
}
