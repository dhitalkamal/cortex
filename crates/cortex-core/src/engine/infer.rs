use streaming_iterator::StreamingIterator;
use tree_sitter::{Node, QueryCursor};

use super::infer_nodes::{
    deref_type_name, field_read_at, method_call_at, receiver_and_method, receiver_type,
};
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
        let Some(ty) = self.infer_expr(file, recv, 0) else {
            return vec![];
        };
        let member_name = state.rope.byte_slice(member.byte_range()).to_string();
        let lang = state.lang;
        // a type name is not unique across languages (a python `Config` and a ts
        // `Config` are unrelated), so constrain the member to the caller's language.
        self.graph
            .methods_of(&ty)
            .into_iter()
            .filter(|m| m.name == member_name)
            .filter(|m| (m.kind == SymbolKind::Field) == want_field)
            .filter(|m| self.files.get(&m.file).map(|s| s.lang) == Some(lang))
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
                        self.return_type(file, Some(&recv_ty), &text(method))
                    }
                }
            }
            // rust `recv.field`: the field's declared type, auto-deref'd
            "field_expression" => {
                let field = node.child_by_field_name("field")?;
                if field.kind() != "field_identifier" {
                    return None;
                }
                let recv_ty =
                    self.infer_expr(file, node.child_by_field_name("value")?, depth + 1)?;
                self.field_type(file, &recv_ty, &text(field))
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
                        self.return_type(file, Some(&recv_ty), &text(name))
                    }
                    None => self
                        .return_type(file, None, &text(name))
                        .or_else(|| self.constructor_type(file, &text(name))),
                }
            }
            _ => None,
        }
    }

    /// The declared type of field `name` on type `ty`, auto-deref'd. Several
    /// same-named types may declare it (ripgrep has eight `Config`s): the one
    /// in the use's own file wins, else all must agree, else no answer.
    fn field_type(&self, file: FileId, ty: &str, name: &str) -> Option<String> {
        let mut types: Vec<(FileId, Option<String>)> = Vec::new();
        for d in self.graph.methods_of(ty) {
            if d.kind != SymbolKind::Field || d.name != name {
                continue;
            }
            let st = self.files.get(&d.file)?;
            let decl = st
                .tree
                .root_node()
                .descendant_for_byte_range(d.start_byte, d.start_byte)
                .and_then(|n| n.parent())
                .filter(|p| p.kind() == "field_declaration");
            let declared = decl
                .and_then(|p| p.child_by_field_name("type"))
                .and_then(|t| deref_type_name(&st.rope.byte_slice(t.byte_range()).to_string()))
                .filter(|(_, head)| head.as_deref().is_none_or(|h| self.is_project_path_head(h)))
                .map(|(name, _)| name);
            types.push((d.file, declared));
        }
        if let Some((_, t)) = types.iter().find(|(f, _)| *f == file) {
            return t.clone();
        }
        let first = types.first()?.1.clone();
        types.iter().all(|(_, t)| *t == first).then_some(first)?
    }

    /// Whether a path head names something in this project: `crate`,
    /// `self`, `super`, or a module somewhere in the project's module tree.
    fn is_project_path_head(&self, head: &str) -> bool {
        matches!(head, "crate" | "self" | "super")
            || self
                .graph
                .modules()
                .any(|(_, path)| path.iter().any(|seg| seg == head))
    }

    /// A call to a bare name that is not a typed function may be a constructor:
    /// if a type/class of that name exists in the same language, the call's type
    /// is that name. Covers Python `Config()` and any language's `Type()` form.
    fn constructor_type(&self, file: FileId, name: &str) -> Option<String> {
        let lang = self.files.get(&file)?.lang;
        let is_type = self.graph.definitions().into_iter().any(|d| {
            d.name == name
                && matches!(
                    d.kind,
                    SymbolKind::Class
                        | SymbolKind::Struct
                        | SymbolKind::Enum
                        | SymbolKind::Interface
                        | SymbolKind::TypeAlias
                )
                && self.files.get(&d.file).map(|s| s.lang) == Some(lang)
        });
        is_type.then(|| name.to_string())
    }

    /// The declared return type of the function/method named `name`, gathered
    /// across all same-language files. When `container` is given, a member of
    /// that type is preferred; otherwise any same-named function is a fallback.
    fn return_type(&self, file: FileId, container: Option<&str>, name: &str) -> Option<String> {
        let state = self.files.get(&file)?;
        let lang = state.lang;
        let ls = self.langs.get(&lang)?;
        // files walk in id order, and both picks keep the first hit, so the
        // answer is the same on every load
        let mut exact = None;
        let mut by_name = None;
        for st in self.files.values().filter(|s| s.lang == lang) {
            for (cont, n, ret) in symbols::extract_typed_returns(&ls.returns, &st.tree, &st.rope) {
                if n != name {
                    continue;
                }
                // `-> Self` means the type whose impl declares the function
                let ret = match (ret.as_str(), &cont) {
                    ("Self", Some(c)) => c.clone(),
                    _ => ret,
                };
                if exact.is_none() && cont.as_deref() == container {
                    exact = Some(ret.clone());
                }
                // a caller that names a type (`Arc::new`, `recv.m()`) may fall
                // back to a free function (`util::make()` names a module), but
                // never to a member of some other type
                if container.is_none() || cont.is_none() {
                    by_name.get_or_insert(ret);
                }
            }
        }
        exact.or(by_name)
    }
}
