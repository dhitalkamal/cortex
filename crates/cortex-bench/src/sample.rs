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
        role: if is_decl(node, name) {
            Role::Decl
        } else {
            Role::Ref
        },
        in_macro: in_macro(node),
    })
}

fn is_name_of(node: Node, parent: Node) -> bool {
    parent
        .child_by_field_name("name")
        .is_some_and(|n| n.id() == node.id())
}

fn is_decl(node: Node, name: &str) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    if NAMED_DECLS.contains(&parent.kind()) {
        return is_name_of(node, parent);
    }
    if !matches!(node.kind(), "identifier" | "shorthand_field_identifier") {
        return false;
    }
    // a capitalized name in a pattern is a const or a variant, not a binding
    if name.chars().next().is_some_and(char::is_uppercase) {
        return false;
    }
    // climb through the patterns that wrap the name (`mut x`, `&x`, `(a, b)`,
    // `Some(x)`, `P { x, f: y }`, `[x, ..]`, `a | b`, `x @ ..`)
    let mut top = node;
    while let Some(p) = top.parent() {
        match p.kind() {
            "mut_pattern" | "reference_pattern" | "ref_pattern" | "tuple_pattern"
            | "slice_pattern" | "or_pattern" | "captured_pattern" | "field_pattern" => top = p,
            // the path of `Some(x)` / `P { .. }` names a variant or a type
            "tuple_struct_pattern" | "struct_pattern" => {
                if p.child_by_field_name("type") == Some(top) {
                    return false;
                }
                top = p;
            }
            _ => break,
        }
    }
    let Some(owner) = top.parent() else {
        return false;
    };
    let is_field = |f: &str| owner.child_by_field_name(f) == Some(top);
    match owner.kind() {
        "let_declaration" | "parameter" | "let_condition" | "for_expression" => {
            is_field("pattern")
        }
        // a guard (`Some(m) if flag`) is an expression, not a pattern
        "match_pattern" => !is_field("condition"),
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
    // rank each site by a seeded hash of where it is and keep the lowest n:
    // a site's draw depends on itself only, so a change to the pool (a site
    // reclassified, a file edited) moves only the sites it touches
    let mut ranked: Vec<(u64, &Site)> = sites.iter().map(|s| (rank(s, seed), s)).collect();
    ranked.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.pos.cmp(&b.1.pos)));
    let mut out: Vec<Site> = ranked.into_iter().take(n).map(|(_, s)| s.clone()).collect();
    out.sort_by(|a, b| a.pos.cmp(&b.pos));
    out
}

/// fnv-1a over the site's path and byte, mixed with the seed
fn rank(site: &Site, seed: u64) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in site.pos.path.bytes().chain(site.byte.to_le_bytes()) {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let mut state = h ^ seed;
    splitmix64(&mut state)
}
