use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, QueryCursor};

use super::Engine;
use crate::symbols::{self, RopeText};
use crate::types::{FileId, Symbol};

/// Guards the recursive inferencer against cyclic `let` bindings
/// (`let a = a.foo()`) and pathological chains.
const MAX_DEPTH: usize = 16;

impl Engine {
    /// The inferred type of the variable named `name` in scope at a byte offset.
    /// Sources: a typed parameter, a typed/struct-literal `let`, or a `let` whose
    /// initializer's type is inferred (call, associated fn, or method chain).
    pub fn type_of(&self, file: FileId, name: &str, byte: usize) -> Option<String> {
        self.type_at(file, name, byte, 0)
    }

    /// Resolve the method call at a byte offset to its definition(s): infer the
    /// receiver's type — recursively, so `a.b().c()` resolves `.c` on `b`'s
    /// return type — then look up the method on that type.
    pub fn resolve_method_call(&self, file: FileId, byte: usize) -> Vec<Symbol> {
        let Some(state) = self.files.get(&file) else {
            return vec![];
        };
        let Some(node) = state.tree.root_node().descendant_for_byte_range(byte, byte) else {
            return vec![];
        };
        let Some((recv, method)) = method_call_at(node) else {
            return vec![];
        };
        let Some(ty) = self.infer_expr(file, recv, 0) else {
            return vec![];
        };
        let method_name = state.rope.byte_slice(method.byte_range()).to_string();
        self.graph
            .methods_of(&ty)
            .into_iter()
            .filter(|m| m.name == method_name)
            .collect()
    }

    /// The inferred type of the expression a selection covers, if it is a
    /// single inferable expression — the return type of an extracted function.
    /// `None` for multi-statement or non-expression selections.
    pub(crate) fn infer_selection(&self, file: FileId, start: usize, end: usize) -> Option<String> {
        let state = self.files.get(&file)?;
        let slice = state.rope.byte_slice(start..end).to_string();
        let lead = slice.len() - slice.trim_start().len();
        let trail = slice.len() - slice.trim_end().len();
        let (ts, te) = (start + lead, end - trail);
        if ts >= te {
            return None;
        }
        let node = state.tree.root_node().descendant_for_byte_range(ts, te)?;
        // Only infer when the node cleanly spans the selection — a lone
        // expression (a selection ending in `;` is a statement and returns ()).
        if node.start_byte() != ts || node.end_byte() != te {
            return None;
        }
        self.infer_expr(file, node, 0)
    }

    fn type_at(&self, file: FileId, name: &str, byte: usize, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        let state = self.files.get(&file)?;
        let ls = self.langs.get(&state.lang)?;

        // (type, scope span) candidates; the tightest scope wins.
        let mut cands: Vec<(String, usize)> = Vec::new();
        for (n, ty, lo, hi) in symbols::extract_bindings(&ls.bindings, &state.tree, &state.rope) {
            if n == name && byte >= lo && byte < hi {
                cands.push((ty, hi - lo));
            }
        }

        // `let name = <expr>` — infer the initializer's type recursively.
        let names = ls.value_bindings.capture_names();
        let mut cursor = QueryCursor::new();
        let mut it = cursor.matches(
            &ls.value_bindings,
            state.tree.root_node(),
            RopeText { rope: &state.rope },
        );
        while let Some(m) = it.next() {
            let mut name_node = None;
            let mut value_node = None;
            for cap in m.captures {
                match names[cap.index as usize] {
                    "name" => name_node = Some(cap.node),
                    "value" => value_node = Some(cap.node),
                    _ => {}
                }
            }
            let (Some(nn), Some(vn)) = (name_node, value_node) else {
                continue;
            };
            if state.rope.byte_slice(nn.byte_range()) != name {
                continue;
            }
            let Some((lo, hi)) = symbols::binding_scope(nn) else {
                continue;
            };
            if byte >= lo && byte < hi {
                if let Some(ty) = self.infer_expr(file, vn, depth + 1) {
                    cands.push((ty, hi - lo));
                }
            }
        }

        cands
            .into_iter()
            .min_by_key(|(_, span)| *span)
            .map(|(ty, _)| ty)
    }

    /// The static type of an expression node, best-effort. Handles identifiers
    /// (variable lookup), struct literals, and calls — free functions,
    /// `Type::assoc()`, and method calls (recursing on the receiver for chains).
    fn infer_expr(&self, file: FileId, node: Node, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        let state = self.files.get(&file)?;
        let text = |n: Node| state.rope.byte_slice(n.byte_range()).to_string();
        match node.kind() {
            "identifier" => self.type_at(file, &text(node), node.start_byte(), depth + 1),
            "struct_expression" => node.child_by_field_name("name").map(text),
            // `&x` / `&mut x` / `(x)` have the inner expression's type for
            // method resolution.
            "reference_expression" | "parenthesized_expression" => {
                let inner = node
                    .child_by_field_name("value")
                    .or_else(|| node.named_child(node.named_child_count().checked_sub(1)?))?;
                self.infer_expr(file, inner, depth + 1)
            }
            "call_expression" => {
                let func = node.child_by_field_name("function")?;
                match func.kind() {
                    "identifier" => self.return_type(file, None, &text(func)),
                    "scoped_identifier" => {
                        let name = func.child_by_field_name("name")?;
                        let container = func.child_by_field_name("path").map(|p| {
                            let t = text(p);
                            t.rsplit("::").next().unwrap_or(&t).to_string()
                        });
                        self.return_type(file, container.as_deref(), &text(name))
                    }
                    "field_expression" => {
                        let recv = func.child_by_field_name("value")?;
                        let method = func.child_by_field_name("field")?;
                        let recv_ty = self.infer_expr(file, recv, depth + 1)?;
                        self.return_type(file, Some(&recv_ty), &text(method))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// The declared return type of the function/method named `name`, gathered
    /// across all same-language files. When `container` is given, a member of
    /// that type is preferred; otherwise any same-named function is a fallback.
    fn return_type(&self, file: FileId, container: Option<&str>, name: &str) -> Option<String> {
        let state = self.files.get(&file)?;
        let lang = state.lang;
        let ls = self.langs.get(&lang)?;
        let mut exact = None;
        let mut by_name = None;
        for st in self.files.values().filter(|s| s.lang == lang) {
            for (cont, n, ret) in symbols::extract_typed_returns(&ls.returns, &st.tree, &st.rope) {
                if n != name {
                    continue;
                }
                if cont.as_deref() == container {
                    exact = Some(ret.clone());
                }
                by_name.get_or_insert(ret);
            }
        }
        exact.or(by_name)
    }
}

/// Walk up from a node to the method call it participates in, returning the
/// receiver and method-name nodes. A method call is a `field_expression`
/// (`recv.method`) that is itself the function of a `call_expression`.
fn method_call_at(node: Node) -> Option<(Node, Node)> {
    let mut current = Some(node);
    while let Some(n) = current {
        if n.kind() == "field_expression" && n.parent().map(|p| p.kind()) == Some("call_expression")
        {
            let recv = n.child_by_field_name("value")?;
            let method = n.child_by_field_name("field")?;
            return Some((recv, method));
        }
        current = n.parent();
    }
    None
}
