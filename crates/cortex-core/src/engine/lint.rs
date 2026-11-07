use ropey::Rope;
use tree_sitter::Node;

use super::Engine;
use crate::lang::Lang;
use crate::types::{Diagnostic, FileId, Severity};

impl Engine {
    /// The full diagnostic set: the graph's semantic inspections (resolution
    /// based) plus tree-based lints that need syntax the graph doesn't index.
    /// Consumers (agent, editor) call this; `graph().diagnostics()` is the
    /// semantic subset.
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut out = self.graph.diagnostics();
        for (&file, state) in &self.files {
            if state.lang == Lang::Rust {
                unused_params(file, state.tree.root_node(), &state.rope, &mut out);
            }
        }
        out.sort_by(|a, b| a.file.cmp(&b.file).then(a.start_byte.cmp(&b.start_byte)));
        out
    }
}

/// Flag free-function parameters never referenced in the body. Restricted to
/// free functions (a method may be constrained by a trait signature) and to
/// names not prefixed with `_` (the intentional-unused convention).
fn unused_params(file: FileId, root: Node, rope: &Rope, out: &mut Vec<Diagnostic>) {
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind() == "function_item" && !inside_impl_or_trait(node) {
            check_params(file, node, rope, out);
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
}

fn check_params(file: FileId, func: Node, rope: &Rope, out: &mut Vec<Diagnostic>) {
    let (Some(params), Some(body)) = (
        func.child_by_field_name("parameters"),
        func.child_by_field_name("body"),
    ) else {
        return;
    };
    let mut cursor = params.walk();
    for param in params.children(&mut cursor) {
        if param.kind() != "parameter" {
            continue; // `self_parameter`, `variadic_parameter`, etc.
        }
        // `#[values(..)] x: T` (rstest) is bound by the attribute's macro
        if param
            .prev_sibling()
            .is_some_and(|p| p.kind() == "attribute_item")
        {
            continue;
        }
        let Some(pat) = param.child_by_field_name("pattern") else {
            continue;
        };
        if pat.kind() != "identifier" {
            continue; // destructuring patterns aren't tracked
        }
        let name = rope.byte_slice(pat.byte_range()).to_string();
        if name.starts_with('_') || identifier_used(body, &name, rope) {
            continue;
        }
        out.push(Diagnostic {
            file,
            start_byte: pat.start_byte(),
            end_byte: pat.end_byte(),
            severity: Severity::Warning,
            message: format!("unused parameter `{name}`"),
        });
    }
}

fn inside_impl_or_trait(node: Node) -> bool {
    let mut current = node.parent();
    while let Some(p) = current {
        match p.kind() {
            "impl_item" | "trait_item" => return true,
            _ => current = p.parent(),
        }
    }
    false
}

/// Whether an `identifier` node named `name` appears anywhere under `body`.
fn identifier_used(body: Node, name: &str, rope: &Rope) -> bool {
    let mut stack = vec![body];
    while let Some(node) = stack.pop() {
        if node.kind() == "identifier" && rope.byte_slice(node.byte_range()) == name {
            return true;
        }
        // `format!("{name}")`: a capture inside the string is a use too
        if node.kind() == "string_literal" {
            let text = rope.byte_slice(node.byte_range()).to_string();
            if crate::rust_format::captures(&text)
                .iter()
                .any(|(_, n)| *n == name)
            {
                return true;
            }
        }
        let mut cursor = node.walk();
        for child in node.children(&mut cursor) {
            stack.push(child);
        }
    }
    false
}
