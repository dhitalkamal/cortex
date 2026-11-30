//! js/ts dynamic imports: `import("./x")` with a literal specifier. The call
//! itself is recorded as a marker import (it carries the file dependency), and
//! `const { a, b: c } = await import("./x")` / `const m = await import("./x")`
//! bind names like a static named or namespace import.

use std::collections::HashMap;

use ropey::Rope;
use tree_sitter::Node;

/// the name of the marker import recorded at each literal `import("..")`;
/// not an identifier, so no source name can collide with it
pub(crate) const MARKER: &str = "import()";

/// the specifier of a string literal made of one plain fragment; a template
/// or a string with escapes is not a literal specifier
fn literal(string: Node, rope: &Rope) -> Option<String> {
    if string.kind() != "string" || string.named_child_count() != 1 {
        return None;
    }
    let frag = string.named_child(0)?;
    (frag.kind() == "string_fragment").then(|| rope.byte_slice(frag.byte_range()).to_string())
}

/// the specifier of `import("lit")`, given the call node
fn call_specifier(call: Node, rope: &Rope) -> Option<String> {
    if call.kind() != "call_expression" || call.child_by_field_name("function")?.kind() != "import"
    {
        return None;
    }
    let args = call.child_by_field_name("arguments")?;
    literal(args.named_child(0)?, rope)
}

/// the specifier of `await import("lit")`, given a declarator's value
fn await_specifier(value: Node, rope: &Rope) -> Option<String> {
    if value.kind() != "await_expression" {
        return None;
    }
    call_specifier(value.named_child(0)?, rope)
}

/// the module a `@import.dyn` capture (the call's string) or an
/// `@import.dyn.bind` capture (a bound name) comes through
pub(crate) fn module_of(capture: &str, node: Node, rope: &Rope) -> Option<String> {
    if capture == "import.dyn" {
        return call_specifier(node.parent()?.parent()?, rope);
    }
    binding_module(node, rope)
}

/// the module of the `await import("lit")` a name is bound from, when the
/// node is the bound identifier or one level of object destructuring
pub(crate) fn binding_module(node: Node, rope: &Rope) -> Option<String> {
    let parent = node.parent()?;
    let (decl, pattern) = match parent.kind() {
        "variable_declarator" => (parent, node),
        "object_pattern" => (parent.parent()?, parent),
        "pair_pattern" if parent.child_by_field_name("value")?.id() == node.id() => {
            let pat = parent.parent()?;
            (pat.parent()?, pat)
        }
        _ => return None,
    };
    if decl.kind() != "variable_declarator"
        || decl.child_by_field_name("name")?.id() != pattern.id()
    {
        return None;
    }
    await_specifier(decl.child_by_field_name("value")?, rope)
}

/// the exported name behind a renamed binding: `b` in `{ b: c }`
pub(crate) fn imported_key(node: Node, rope: &Rope) -> Option<String> {
    let pair = node.parent().filter(|p| p.kind() == "pair_pattern")?;
    let key = pair.child_by_field_name("key")?;
    Some(rope.byte_slice(key.byte_range()).to_string())
}

/// name -> specifier for every `const name = await import("lit")` in the
/// tree, wherever it sits: `name.member` then reads the module's exports
pub(crate) fn namespace_bindings(root: Node, rope: &Rope, out: &mut HashMap<String, String>) {
    let mut cursor = root.walk();
    'walk: loop {
        let node = cursor.node();
        if node.kind() == "variable_declarator" {
            if let (Some(name), Some(value)) = (
                node.child_by_field_name("name"),
                node.child_by_field_name("value"),
            ) {
                if name.kind() == "identifier" {
                    if let Some(spec) = await_specifier(value, rope) {
                        out.insert(rope.byte_slice(name.byte_range()).to_string(), spec);
                    }
                }
            }
        }
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
}

/// whether the source can hold a dynamic import at all. After each `import`
/// word, ASCII whitespace and complete block and line comments are skipped;
/// the answer is false only when the next byte clearly starts a static import
/// or a non-call use (identifier char, `{`, `*`, a quote, or `.` as in
/// `import.meta`). Anything else answers true: `(`, but also `<` (type
/// arguments, HTML-like comments), `-`, `@`, `#`, non-ASCII and control
/// bytes, an unterminated comment, or end of input. The parser accepts more
/// separators than we model, so false only when certain. Nearly every file
/// fails this, so the dynamic patterns and the tree walk are skipped for them.
pub(crate) fn may_have_dynamic(text: &str) -> bool {
    let bytes = text.as_bytes();
    text.match_indices("import")
        .any(|(i, kw)| gap_may_reach_paren(&bytes[i + kw.len()..]))
}

fn gap_may_reach_paren(mut rest: &[u8]) -> bool {
    loop {
        match rest.first() {
            None => return true,
            Some(b' ' | b'\t' | b'\r' | b'\n' | 0x0c) => rest = &rest[1..],
            Some(b'/') => match rest.get(1) {
                // a line comment ends at LF; CR or a non-ASCII byte (U+2028)
                // might end it earlier for the parser, so those answer true
                Some(b'/') => match rest
                    .iter()
                    .position(|&b| b == b'\n' || b == b'\r' || b >= 0x80)
                {
                    Some(n) if rest[n] == b'\n' => rest = &rest[n + 1..],
                    _ => return true,
                },
                Some(b'*') => match rest[2..].windows(2).position(|w| w == b"*/") {
                    Some(n) => rest = &rest[n + 4..],
                    None => return true,
                },
                _ => return true,
            },
            Some(&b) => {
                return !(b.is_ascii_alphanumeric()
                    || matches!(b, b'_' | b'$' | b'{' | b'*' | b'"' | b'\'' | b'.'))
            }
        }
    }
}
