//! Byte regions of a rust file the oracle cannot judge.
//!
//! rust-analyzer analyzes one cfg configuration of one cargo workspace with
//! proc macros off. Code under a cfg it has not enabled, or inside macro
//! bodies and arguments, is outside its view: scoring there would measure the
//! oracle, not cortex. `cfg(test)` is the exception, the oracle enables it for
//! workspace crates.

use tree_sitter::{Node, Parser};

const MACRO_KINDS: &[&str] = &[
    "token_tree",
    "macro_definition",
    "attribute_item",
    "inner_attribute_item",
];

pub struct FileRegions {
    line_starts: Vec<usize>,
    len: usize,
    macros: Vec<(usize, usize)>,
    gated: Vec<(usize, usize)>,
    /// name ranges of items declared directly in an `impl Trait for T` body
    trait_members: Vec<(usize, usize)>,
}

fn is_gating_cfg(attr: &str) -> bool {
    let t: String = attr.chars().filter(|c| !c.is_whitespace()).collect();
    t.starts_with("#[cfg(") && t != "#[cfg(test)]"
}

/// the item an attribute applies to: the next named sibling that is not
/// another attribute or a comment
fn attributed_item(attr: Node) -> Option<Node> {
    let mut cur = attr.next_named_sibling();
    while let Some(n) = cur {
        if !matches!(
            n.kind(),
            "attribute_item" | "line_comment" | "block_comment"
        ) {
            return Some(n);
        }
        cur = n.next_named_sibling();
    }
    None
}

impl FileRegions {
    pub fn of(src: &str) -> Self {
        let mut line_starts = vec![0];
        line_starts.extend(src.match_indices('\n').map(|(i, _)| i + 1));
        let mut r = FileRegions {
            line_starts,
            len: src.len(),
            macros: Vec::new(),
            gated: Vec::new(),
            trait_members: Vec::new(),
        };
        let mut parser = Parser::new();
        if parser
            .set_language(&tree_sitter_rust::LANGUAGE.into())
            .is_err()
        {
            return r;
        }
        let Some(tree) = parser.parse(src, None) else {
            return r;
        };
        let mut cursor = tree.walk();
        loop {
            let n = cursor.node();
            if MACRO_KINDS.contains(&n.kind()) {
                r.macros.push((n.start_byte(), n.end_byte()));
            }
            if n.kind() == "attribute_item" && n.utf8_text(src.as_bytes()).is_ok_and(is_gating_cfg)
            {
                if let Some(item) = attributed_item(n) {
                    r.gated.push((n.start_byte(), item.end_byte()));
                }
            }
            if n.kind() == "impl_item" && n.child_by_field_name("trait").is_some() {
                if let Some(body) = n.child_by_field_name("body") {
                    let mut c = body.walk();
                    for item in body.named_children(&mut c) {
                        if let Some(name) = item.child_by_field_name("name") {
                            r.trait_members.push((name.start_byte(), name.end_byte()));
                        }
                    }
                }
            }
            if cursor.goto_first_child() {
                continue;
            }
            while !cursor.goto_next_sibling() {
                if !cursor.goto_parent() {
                    return r;
                }
            }
        }
    }

    /// byte offset of a 1-based (line, byte col), None when out of range
    fn byte_of(&self, line: usize, col: usize) -> Option<usize> {
        let start = *self.line_starts.get(line.checked_sub(1)?)?;
        let end = self.line_starts.get(line).copied().unwrap_or(self.len);
        let b = start + col.checked_sub(1)?;
        (b < end).then_some(b)
    }

    fn hit(&self, ranges: &[(usize, usize)], line: usize, col: usize) -> bool {
        self.byte_of(line, col)
            .is_some_and(|b| ranges.iter().any(|&(s, e)| s <= b && b < e))
    }

    pub fn in_macro(&self, line: usize, col: usize) -> bool {
        self.hit(&self.macros, line, col)
    }

    pub fn cfg_gated(&self, line: usize, col: usize) -> bool {
        self.hit(&self.gated, line, col)
    }

    /// usages of a trait impl member go through trait dispatch, which neither
    /// tool can pin to one impl; the oracle and cortex answer different questions
    pub fn trait_impl_member(&self, line: usize, col: usize) -> bool {
        self.hit(&self.trait_members, line, col)
    }

    pub fn excluded(&self, line: usize, col: usize) -> bool {
        self.in_macro(line, col) || self.cfg_gated(line, col)
    }
}
