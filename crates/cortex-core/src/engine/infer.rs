use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, QueryCursor};

use super::infer_nodes::{field_read_at, method_call_at, receiver_and_method, receiver_type};
use super::infer_wrap::{canon_type, is_wrapped, tuple_field, unwrap_try, wrapper_method};
use super::Engine;
use crate::lang::Lang;
use crate::symbols::{self, RopeText};
use crate::types::{FileId, Symbol, SymbolKind};

/// Guards the recursive inferencer against cyclic `let` bindings
/// (`let a = a.foo()`) and pathological chains.
const MAX_DEPTH: usize = 16;

impl Engine {
    /// The inferred type of the variable named `name` in scope at a byte offset.
    /// Sources: a typed parameter, a typed/struct-literal `let`, or a `let` whose
    /// initializer's type is inferred (call, associated fn, or method chain).
    pub fn type_of(&self, file: FileId, name: &str, byte: usize) -> Option<String> {
        self.type_at(file, name, byte, 0).filter(|t| !is_wrapped(t))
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
        // a call reaches methods, a field read reaches fields: a type may
        // have both under one name (`len` field and `len()` method)
        // only the member under the cursor counts: on `std` in
        // `self.std.path()` the answer is the field, not the method above it
        let under = |n: &Node| n.start_byte() <= byte && byte <= n.end_byte();
        let (recv, member, want_field) = match method_call_at(node).filter(|(_, m)| under(m)) {
            Some((r, m)) => (r, m, false),
            None => match field_read_at(node).filter(|(_, f)| under(f)) {
                Some((r, f)) => (r, f, true),
                None => return vec![],
            },
        };
        let member_name = state.rope.byte_slice(member.byte_range()).to_string();
        let lang = state.lang;
        // a tuple value reaches the impl for a tuple of its arity
        if lang == Lang::Rust && !want_field && recv.kind() == "tuple_expression" {
            return self.tuple_impl_methods(&member_name, recv.named_child_count());
        }
        let Some(ty) = self
            .infer_expr(file, recv, 0)
            .or_else(|| self.destructured_self_element(file, recv))
            .and_then(|t| self.through_alias(file, recv.start_byte(), &t))
        else {
            return vec![];
        };
        // a wrapper (`Option<T>`) is not a type to look members up on
        if is_wrapped(&ty) {
            return vec![];
        }
        // a type parameter has no methods of its own: its bounds' do
        if lang == Lang::Rust && !want_field {
            if let Some(found) = self.bound_methods(file, member, &ty, &member_name) {
                return found;
            }
        }
        // a type name is not unique across languages (a python `Config` and a ts
        // `Config` are unrelated), so constrain the member to the caller's language.
        let cands = self
            .graph
            .methods_of(&ty)
            .into_iter()
            .filter(|m| m.name == member_name)
            .filter(|m| (m.kind == SymbolKind::Field) == want_field)
            .filter(|m| self.files.get(&m.file).map(|s| s.lang) == Some(lang))
            .collect();
        crate::index::inherent_first(self.narrow_to_visible(file, recv.start_byte(), &ty, cands))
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
        self.infer_expr(file, node, 0).filter(|t| !is_wrapped(t))
    }

    fn type_at(&self, file: FileId, name: &str, byte: usize, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        let state = self.files.get(&file)?;
        let ls = self.langs.get(&state.lang)?;

        // (type, scope span) candidates; the tightest scope wins, and a
        // pattern binder whose type is unknown still shadows the others.
        let mut cands: Vec<(Option<String>, usize)> = Vec::new();
        for (n, ty, lo, hi) in symbols::extract_bindings(&ls.bindings, &state.tree, &state.rope) {
            if n == name && byte >= lo && byte < hi {
                // a wrapped declared type (`Arc<Mutex<State>>`) keeps its layers
                let ty = if ty.contains('<') {
                    match canon_type(&ty, &|h| self.is_project_path_head(h)) {
                        Some(t) => t,
                        None => continue,
                    }
                } else {
                    ty
                };
                cands.push((Some(ty), hi - lo));
            }
        }
        if let Some(at) = state.tree.root_node().descendant_for_byte_range(byte, byte) {
            if state.lang == Lang::Rust {
                cands.extend(self.pattern_binder(file, name, at, depth));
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
                    cands.push((Some(ty), hi - lo));
                }
            }
        }

        cands
            .into_iter()
            .min_by_key(|(_, span)| *span)
            .and_then(|(ty, _)| ty)
    }

    /// The static type of an expression node, best-effort. Handles identifiers
    /// (variable lookup), struct literals, and calls — free functions,
    /// `Type::assoc()`, and method calls (recursing on the receiver for chains).
    pub(super) fn infer_expr(&self, file: FileId, node: Node, depth: usize) -> Option<String> {
        if depth > MAX_DEPTH {
            return None;
        }
        let state = self.files.get(&file)?;
        let text = |n: Node| state.rope.byte_slice(n.byte_range()).to_string();
        match node.kind() {
            // rust `self`, ts/java `this`, python `self` (a plain identifier there)
            "self" | "this" => receiver_type(node, &state.rope),
            "identifier" if state.lang == Lang::Python && text(node) == "self" => {
                receiver_type(node, &state.rope)
            }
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
            // rust/ts `call_expression` and python `call` share this shape: a
            // `function` field that is either a bare name (free fn or, failing
            // that, a constructor) or a member access (method call on a receiver).
            "call_expression" | "call" => {
                let func = node.child_by_field_name("function")?;
                match func.kind() {
                    "identifier" => self
                        .return_type(file, None, &text(func))
                        .or_else(|| self.constructor_type(file, &text(func))),
                    "scoped_identifier" => {
                        let name = func.child_by_field_name("name")?;
                        let container = func.child_by_field_name("path").map(|p| {
                            let t = text(p);
                            t.rsplit("::").next().unwrap_or(&t).to_string()
                        });
                        self.return_type(file, container.as_deref(), &text(name))
                    }
                    // rust field_expression / python attribute / ts member_expression.
                    _ => {
                        let (recv, method) = receiver_and_method(func)?;
                        let recv_ty = self.infer_expr(file, recv, depth + 1)?;
                        self.member_return(file, &recv_ty, &text(method))
                    }
                }
            }
            // `expr?`: the success type of an Option/Result
            "try_expression" => {
                let inner = self.infer_expr(file, node.named_child(0)?, depth + 1)?;
                unwrap_try(&inner)
            }
            // `*expr`: types are carried reference-free, so one deref is the
            // identity; `**expr` may reach through a reference type: unknown
            "unary_expression" if text(node).starts_with('*') => {
                let operand = node.named_child(0)?;
                if operand.kind() == "unary_expression" && text(operand).starts_with('*') {
                    return None;
                }
                self.infer_expr(file, operand, depth + 1)
            }
            "index_expression" => {
                let base = self.infer_expr(file, node.named_child(0)?, depth + 1)?;
                super::infer_wrap::loop_element(&base).filter(|_| base.starts_with("Vec<"))
            }
            "tuple_expression" => {
                let parts: Vec<String> = (0..node.named_child_count())
                    .map(|i| {
                        let e = node.named_child(i)?;
                        self.infer_expr(file, e, depth + 1)
                    })
                    .map(|t| t.unwrap_or_else(|| "_".into()))
                    .collect();
                parts
                    .iter()
                    .any(|p| p != "_")
                    .then(|| format!("({})", parts.join(",")))
            }
            // rust `recv.field`: the field's declared type, auto-deref'd
            "field_expression" => {
                let field = node.child_by_field_name("field")?;
                if field.kind() == "integer_literal" {
                    let base =
                        self.infer_expr(file, node.child_by_field_name("value")?, depth + 1)?;
                    return tuple_field(&base, text(field).parse().ok()?);
                }
                if field.kind() != "field_identifier" {
                    return None;
                }
                let recv_ty =
                    self.infer_expr(file, node.child_by_field_name("value")?, depth + 1)?;
                if is_wrapped(&recv_ty) {
                    return None;
                }
                self.field_type(file, node.start_byte(), &recv_ty, &text(field))
            }
            // ts `new Config()`: the constructed type is the constructor name.
            "new_expression" => node.child_by_field_name("constructor").map(text),
            // java `new Config()`: the constructed type is the `type` field.
            "object_creation_expression" => node.child_by_field_name("type").map(text),
            // go `Config{}`: the composite literal's `type` is the value's type.
            "composite_literal" => node
                .child_by_field_name("type")
                .filter(|t| t.kind() == "type_identifier")
                .map(text),
            // java `recv.method(...)` / `method(...)`: a self-contained call node
            // with `object` (the receiver, absent for an unqualified call) and
            // `name` fields, rather than a call wrapping a member access.
            "method_invocation" => {
                let name = node.child_by_field_name("name")?;
                match node.child_by_field_name("object") {
                    Some(obj) => {
                        let recv_ty = self.infer_expr(file, obj, depth + 1)?;
                        self.member_return(file, &recv_ty, &text(name))
                    }
                    None => self
                        .return_type(file, None, &text(name))
                        .or_else(|| self.constructor_type(file, &text(name))),
                }
            }
            _ => None,
        }
    }
}

impl Engine {
    /// The return type of method `name` on a receiver of type `recv`: a
    /// wrapper moves only through its known operations, any other type looks
    /// the method up by declared return.
    fn member_return(&self, file: FileId, recv: &str, name: &str) -> Option<String> {
        if name == "clone" {
            return Some(recv.to_string());
        }
        if is_wrapped(recv) {
            return wrapper_method(recv, name);
        }
        self.return_type(file, Some(recv), name)
    }
}
