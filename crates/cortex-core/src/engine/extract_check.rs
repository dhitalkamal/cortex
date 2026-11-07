//! Whether extract can move a selection without breaking the code. Extract
//! makes a free function whose parameters are the outer locals the selection
//! reads, typed as written, and returns at most the value of a single
//! expression. So these selections cannot be extracted cleanly: one that uses
//! `self`, one that declares a local still used after it (nothing carries the
//! value back), one that reads an outer local with no written type in a typed
//! language (it cannot become a typed parameter), and one that reads an owned
//! rust local used again after it (the by-value parameter would move it).

use super::extract_decl::{declared_names, Decl};
use super::extract_value::Shape;
use super::Engine;
use crate::index::Index;
use crate::lang::Lang;
use crate::types::{FileId, SymbolKind, SymbolRole};

impl Engine {
    /// Why the selection `start..end` cannot be extracted, or `None` when it
    /// can. Surrounding whitespace in the selection is ignored.
    pub fn extract_blocker(&self, file: FileId, start: usize, end: usize) -> Option<String> {
        let state = self.files.get(&file)?;
        let src = state.rope.to_string();
        let (s, e) = trimmed_span(&src, start, end)?;
        let rust = state.lang == Lang::Rust;
        if rust && has_node(state.tree.root_node(), "self", s, e) {
            return Some("the selection uses `self`, and extract makes a free function".into());
        }
        // the new function is not async: an await in it would not parse
        let root = state.tree.root_node();
        if has_node(root, "await_expression", s, e) || has_node(root, "await", s, e) {
            return Some(
                "the selection uses `await`, and the new function would not be async".into(),
            );
        }
        let index = Index::new(&self.graph);
        if state.lang == Lang::Python {
            let nonlocal = declared_names(root, &src, s, Decl::Nonlocal);
            let used = self.graph.symbols_of(file).find(|r| {
                r.role == SymbolRole::Ref
                    && r.start_byte >= s
                    && r.start_byte < e
                    && nonlocal.contains(&r.name)
            });
            if let Some(r) = used {
                return Some(format!(
                    "`{}` is declared nonlocal, and the new function could not rebind it",
                    r.name
                ));
            }
        }
        for d in self.graph.symbols_of(file) {
            let inside = d.start_byte >= s && d.start_byte < e;
            if d.role != SymbolRole::Def || d.kind != SymbolKind::Binding || !inside {
                continue;
            }
            let used_after = self
                .graph
                .usages_in(&index, d)
                .iter()
                .any(|u| u.file == file && u.start_byte >= e);
            if used_after {
                return Some(format!(
                    "`{}` is declared in the selection and used after it, and extract cannot hand it back",
                    d.name
                ));
            }
        }
        // python and js parameters carry no type; typed languages need one
        let typed = !matches!(state.lang, Lang::Python | Lang::JavaScript);
        let locals = self.outer_locals_at(file, s, e);
        for (name, ty, at) in locals.iter().cloned() {
            let Some(ty) = ty else {
                if typed {
                    return Some(format!("`{name}` comes from outside the selection and has no written type, so it cannot become a parameter"));
                }
                continue;
            };
            // a by-value parameter moves an owned local into the new function
            let moved_then_used = rust
                && !is_copy(&ty)
                && self.graph.symbols_of(file).any(|r| {
                    r.role == SymbolRole::Ref
                        && r.name == name
                        && r.start_byte >= e
                        && index
                            .resolve(r)
                            .iter()
                            .any(|t| t.file == file && t.start_byte == at)
                });
            if moved_then_used {
                return Some(format!(
                    "`{name}` is used after the selection, and passing it in would move it"
                ));
            }
        }
        // an expression is returned, and rust and go must say its type
        let typed_locals: Vec<_> = locals.into_iter().map(|(n, t, _)| (n, t)).collect();
        if matches!(
            self.selection_shape(file, s, e, &typed_locals),
            Shape::Unresolved
        ) {
            return Some("the selection is an expression whose type cannot be determined, so the new function cannot declare its return type".into());
        }
        None
    }

    /// The locals the selection `s..e` reads that are bound before it, in
    /// first-use order, each with its type as written at the binding (`n: u32`,
    /// `entry: &Entry`). Rust takes the written type only: navigation
    /// inference keeps just a type's head (`&Entry` becomes `Entry`) and skips
    /// primitives, which would make a wrong signature. Other languages fall
    /// back to inference.
    pub(super) fn outer_locals(
        &self,
        file: FileId,
        s: usize,
        e: usize,
    ) -> Vec<(String, Option<String>)> {
        self.outer_locals_at(file, s, e)
            .into_iter()
            .map(|(n, t, _)| (n, t))
            .collect()
    }

    /// `outer_locals`, each with its binding's start byte.
    fn outer_locals_at(
        &self,
        file: FileId,
        s: usize,
        e: usize,
    ) -> Vec<(String, Option<String>, usize)> {
        let Some(state) = self.files.get(&file) else {
            return vec![];
        };
        let index = Index::new(&self.graph);
        let mut out: Vec<(String, Option<String>, usize)> = Vec::new();
        let mut refs: Vec<_> = self
            .graph
            .symbols_of(file)
            .filter(|r| r.role == SymbolRole::Ref && r.start_byte >= s && r.start_byte < e)
            .collect();
        refs.sort_by_key(|r| r.start_byte);
        let py = state.lang == Lang::Python;
        // `global x` makes x a module binding even when the function assigns it
        let globals = if state.lang == Lang::Python {
            declared_names(
                state.tree.root_node(),
                &state.rope.to_string(),
                s,
                Decl::Global,
            )
        } else {
            vec![]
        };
        for r in refs {
            if out.iter().any(|(n, _, _)| *n == r.name) || globals.contains(&r.name) {
                continue;
            }
            // only locals of an enclosing function become parameters: module
            // and file level bindings stay visible to the new function
            let binding = index.resolve(r).into_iter().find(|t| {
                t.file == file && t.start_byte < s && is_outer_local(&state.tree, t, s, py)
            });
            let Some(b) = binding else {
                continue;
            };
            let written = written_type(&state.tree, &state.rope, b.start_byte);
            let ty = if state.lang == Lang::Rust {
                written
            } else {
                written.or_else(|| self.type_of(file, &r.name, s))
            };
            out.push((r.name.clone(), ty, b.start_byte));
        }
        out
    }
}

/// The type written at a binding whose name starts at `byte`: a rust
/// parameter or `let` annotation, a ts parameter or declarator annotation
/// (`a: number`, stored with its leading colon), a go parameter or `var` type.
/// An optional ts parameter is left out: its real type is `T | undefined`.
pub(super) fn written_type(
    tree: &tree_sitter::Tree,
    rope: &ropey::Rope,
    byte: usize,
) -> Option<String> {
    let name = tree.root_node().descendant_for_byte_range(byte, byte)?;
    let decl = name.parent()?;
    if !matches!(
        decl.kind(),
        "parameter"
            | "let_declaration"
            | "required_parameter"
            | "variable_declarator"
            | "parameter_declaration"
            | "var_spec"
    ) {
        return None;
    }
    let ty = decl.child_by_field_name("type")?;
    let text = rope.byte_slice(ty.byte_range()).to_string();
    let text = text.strip_prefix(':').unwrap_or(&text).trim();
    (!text.is_empty()).then(|| text.to_string())
}

/// Whether a definition is a local the new function cannot see: a binding
/// inside some function, or a scoped definition around the selection (a
/// nested function, or a `const App = <C />` the grammar rules call one).
fn is_outer_local(tree: &tree_sitter::Tree, d: &crate::types::Symbol, s: usize, py: bool) -> bool {
    // a python import inside a function binds a local name like an assignment
    if d.kind == SymbolKind::Binding || (py && d.role == SymbolRole::Import) {
        return inside_function(tree, d.start_byte);
    }
    d.scope.is_some_and(|(lo, hi)| lo <= s && s < hi) && inside_function(tree, d.start_byte)
}

/// Whether `byte` lies inside a function, method, closure or lambda.
fn inside_function(tree: &tree_sitter::Tree, byte: usize) -> bool {
    let mut node = tree.root_node().descendant_for_byte_range(byte, byte);
    while let Some(n) = node {
        if matches!(
            n.kind(),
            "function_item"
                | "closure_expression"
                | "function_definition"
                | "lambda"
                | "function_declaration"
                | "method_declaration"
                | "func_literal"
                | "arrow_function"
                | "function_expression"
                | "function"
                | "method_definition"
                | "generator_function"
                | "generator_function_declaration"
        ) {
            return true;
        }
        node = n.parent();
    }
    false
}

/// Whether a written rust type is Copy as far as extract needs: a shared or
/// mutable reference (a `&mut` argument reborrows) or a primitive.
fn is_copy(ty: &str) -> bool {
    ty.starts_with('&')
        || matches!(
            ty,
            "u8" | "u16"
                | "u32"
                | "u64"
                | "u128"
                | "usize"
                | "i8"
                | "i16"
                | "i32"
                | "i64"
                | "i128"
                | "isize"
                | "f32"
                | "f64"
                | "bool"
                | "char"
        )
}

/// Whether a node of `kind` lies inside `s..e`.
fn has_node(root: tree_sitter::Node, kind: &str, s: usize, e: usize) -> bool {
    let mut stack = vec![root];
    while let Some(n) = stack.pop() {
        if n.end_byte() <= s || n.start_byte() >= e {
            continue;
        }
        if n.kind() == kind && n.start_byte() >= s && n.end_byte() <= e {
            return true;
        }
        let mut c = n.walk();
        stack.extend(n.children(&mut c));
    }
    false
}

/// The selection without its leading and trailing whitespace. `None` when
/// the range is empty, out of bounds, or not on char boundaries.
pub(super) fn trimmed_span(src: &str, start: usize, end: usize) -> Option<(usize, usize)> {
    if start >= end || end > src.len() || !src.is_char_boundary(start) || !src.is_char_boundary(end)
    {
        return None;
    }
    let text = &src[start..end];
    let lead = text.len() - text.trim_start().len();
    let trail = text.len() - text.trim_end().len();
    let (s, e) = (start + lead, end - trail);
    (s < e).then_some((s, e))
}
