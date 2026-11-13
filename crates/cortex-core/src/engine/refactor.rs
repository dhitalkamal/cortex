//! The two structural refactorings: extract a selection into a function, and
//! inline a local variable into its uses.

use super::extract_value::Shape;
use super::Engine;
use crate::intent::IntentResult;
use crate::parse::RawEdit;
use crate::types::FileId;

impl Engine {
    /// Extract a selected range into a new function and replace the range with a
    /// call to it. Parameters are the selection's free typed variables; when the
    /// selection is a single inferable expression, its type becomes the return.
    /// A no-op when `extract_blocker` says the result would not compile.
    pub(super) fn extract_function(
        &mut self,
        file: FileId,
        start: usize,
        end: usize,
        name: &str,
    ) -> IntentResult {
        // validate before anything slices the rope at these offsets: a range
        // off a char boundary would panic in ropey
        let Some(state) = self.files.get(&file) else {
            return IntentResult::default();
        };
        let src = state.rope.to_string();
        // surrounding whitespace stays where it is: only the code moves
        let Some((start, end)) = super::extract_check::trimmed_span(&src, start, end) else {
            return IntentResult::default();
        };
        if self.extract_blocker(file, start, end).is_some() {
            return IntentResult::default();
        }

        // the blocker check above guarantees every typed-language param has a type
        let params: Vec<(String, String)> = self
            .outer_locals(file, start, end)
            .into_iter()
            .map(|(n, t)| (n, t.unwrap_or_default()))
            .collect();
        let locals: Vec<_> = params
            .iter()
            .map(|(n, t)| (n.clone(), Some(t.clone()).filter(|t| !t.is_empty())))
            .collect();
        // an expression selection hands its value back; statements do not
        let (ret, is_value) = match self.selection_shape(file, start, end, &locals) {
            Shape::Value(ret) => (ret, true),
            _ => (None, false),
        };
        let Some(state) = self.files.get(&file) else {
            return IntentResult::default();
        };
        let mut body = reindent(&src, start, end);
        if is_value {
            body = state.lang.return_body(&body);
        }
        let wrapped = state
            .lang
            .wrap_function(name, &params, ret.as_deref(), &body);
        let args = params
            .iter()
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>()
            .join(", ");
        // a run of statements becomes a call statement
        let semi = if src[start..end].ends_with(';') {
            ";"
        } else {
            ""
        };
        let at = src.len();
        let mut edits = vec![
            RawEdit {
                start: at,
                old_end: at,
                new_text: format!("\n{wrapped}\n"),
            },
            RawEdit {
                start,
                old_end: end,
                new_text: format!("{name}({args}){semi}"),
            },
        ];
        edits.sort_by_key(|e| std::cmp::Reverse(e.start));
        self.edit_file(file, edits)
    }
    /// Inline a local variable: replace its in-scope uses with its initializer
    /// and delete the declaration. Conservative by design: it returns a no-op
    /// (empty result) rather than risk a wrong edit whenever the situation isn't
    /// a simple, unshadowed local binding.
    pub(super) fn inline_variable(&mut self, file: FileId, byte: usize) -> IntentResult {
        use streaming_iterator::StreamingIterator;
        use tree_sitter::{Node, QueryCursor};

        let Some(state) = self.files.get(&file) else {
            return IntentResult::default();
        };
        let Some(ls) = self.langs.get(&state.lang) else {
            return IntentResult::default();
        };
        let root = state.tree.root_node();

        // collect every `let/const/:=/=` binding as (name, name_node, value_node).
        let cap_names = ls.value_bindings.capture_names();
        let mut bindings: Vec<(String, Node, Node)> = Vec::new();
        let mut cursor = QueryCursor::new();
        let mut it = cursor.matches(
            &ls.value_bindings,
            root,
            crate::symbols::RopeText { rope: &state.rope },
        );
        while let Some(m) = it.next() {
            let mut name_node = None;
            let mut value_node = None;
            for cap in m.captures {
                match cap_names[cap.index as usize] {
                    "name" => name_node = Some(cap.node),
                    "value" => value_node = Some(cap.node),
                    _ => {}
                }
            }
            if let (Some(nn), Some(vn)) = (name_node, value_node) {
                let name = state.rope.byte_slice(nn.byte_range()).to_string();
                bindings.push((name, nn, vn));
            }
        }

        // the binding to inline: the one whose declaration statement covers
        // `byte` (cursor in the declaration), innermost if nested.
        let mut chosen: Option<(String, Node, Node, Node)> = None;
        for (name, nn, vn) in &bindings {
            let Some(stmt) = enclosing_statement(*nn) else {
                continue;
            };
            if byte >= stmt.start_byte() && byte < stmt.end_byte() {
                let smaller = match &chosen {
                    Some((_, _, _, s)) => {
                        stmt.end_byte() - stmt.start_byte() < s.end_byte() - s.start_byte()
                    }
                    None => true,
                };
                if smaller {
                    chosen = Some((name.clone(), *nn, *vn, stmt));
                }
            }
        }
        // cursor on a use instead: the nearest earlier binding of that name
        // whose scope covers the use
        if chosen.is_none() {
            let at = root
                .descendant_for_byte_range(byte, byte)
                .filter(|n| n.kind() == "identifier");
            if let Some(at) = at {
                let used = state.rope.byte_slice(at.byte_range()).to_string();
                chosen = bindings
                    .iter()
                    .filter(|(name, nn, _)| *name == used && nn.start_byte() < byte)
                    .filter(|(_, nn, _)| {
                        crate::symbols::binding_scope(*nn)
                            .is_some_and(|(lo, hi)| byte >= lo && byte < hi)
                    })
                    .max_by_key(|(_, nn, _)| nn.start_byte())
                    .and_then(|(name, nn, vn)| {
                        enclosing_statement(*nn).map(|s| (name.clone(), *nn, *vn, s))
                    });
            }
        }
        let Some((name, name_node, value_node, stmt)) = chosen else {
            return IntentResult::default();
        };

        let Some(scope) = crate::symbols::binding_scope(name_node) else {
            return IntentResult::default();
        };

        // shadowing guard: if another binding of the same name has a scope that
        // overlaps ours, inlining is unsafe - bail out untouched.
        for (other_name, other_nn, _) in &bindings {
            if other_name != &name || other_nn.start_byte() == name_node.start_byte() {
                continue;
            }
            if let Some(os) = crate::symbols::binding_scope(*other_nn) {
                if os.0 < scope.1 && scope.0 < os.1 {
                    return IntentResult::default();
                }
            }
        }

        let value_text = state.rope.byte_slice(value_node.byte_range()).to_string();
        let stmt_span = (stmt.start_byte(), stmt.end_byte());

        // find every use of the name within the binding's scope, excluding the
        // declaration statement itself.
        let mut uses: Vec<(usize, usize)> = Vec::new();
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            if node.kind() == "identifier"
                && node.start_byte() >= scope.0
                && node.end_byte() <= scope.1
                && !(node.start_byte() >= stmt_span.0 && node.end_byte() <= stmt_span.1)
                && state.rope.byte_slice(node.byte_range()) == name.as_str()
                && !is_member_name(node)
            {
                // a reassignment (`x = ...`, `x += ...`) means the initializer is
                // not the value at every use; inlining would be wrong, so bail.
                if is_assignment_target(node) {
                    return IntentResult::default();
                }
                uses.push((node.start_byte(), node.end_byte()));
            }
            let mut c = node.walk();
            for child in node.children(&mut c) {
                stack.push(child);
            }
        }

        // delete the whole declaration line (from its line start through the
        // trailing newline), and replace each use with the value, in
        // parentheses unless it is a primary expression.
        let line_start = state
            .rope
            .line_to_byte(state.rope.byte_to_line(stmt_span.0));
        let mut del_end = stmt_span.1;
        if del_end < state.rope.len_bytes() && state.rope.byte_slice(del_end..del_end + 1) == "\n" {
            del_end += 1;
        }
        let mut edits = vec![RawEdit {
            start: line_start,
            old_end: del_end,
            new_text: String::new(),
        }];
        for (s, e) in &uses {
            edits.push(RawEdit {
                start: *s,
                old_end: *e,
                new_text: if super::inline_value::is_primary_value(value_node.kind(), &value_text) {
                    value_text.clone()
                } else {
                    format!("({value_text})")
                },
            });
        }
        edits.sort_by_key(|e| std::cmp::Reverse(e.start));

        let mut result = self.edit_file(file, edits);
        result.occurrences = uses.len();
        result
    }
}

/// The declaration statement a name belongs to: climb until the parent is a
/// block-like container, so the returned node is the removable statement (a Rust
/// `let_declaration`, a TS `lexical_declaration`, a Python `expression_statement`).
fn enclosing_statement(name: tree_sitter::Node) -> Option<tree_sitter::Node> {
    let mut cur = name;
    while let Some(parent) = cur.parent() {
        if matches!(
            parent.kind(),
            "block" | "statement_block" | "source_file" | "module" | "program"
        ) {
            return Some(cur);
        }
        cur = parent;
    }
    None
}
/// Whether an identifier is the member half of a member access (Python
/// `obj.attr`), which must not be treated as a use of a local variable.
fn is_member_name(node: tree_sitter::Node) -> bool {
    node.parent().is_some_and(|p| {
        p.kind() == "attribute" && p.child_by_field_name("attribute") == Some(node)
    })
}
/// Whether an identifier is the target of an assignment (`x = ...`, `x += ...`),
/// i.e. being written rather than read.
fn is_assignment_target(node: tree_sitter::Node) -> bool {
    node.parent().is_some_and(|p| {
        matches!(
            p.kind(),
            "assignment_expression" | "augmented_assignment_expression" | "augmented_assignment"
        ) && p.child_by_field_name("left") == Some(node)
    })
}

/// The selection's lines with the selection's own indentation taken off, so
/// `wrap_function`'s body indent applies to every line, not just the first.
fn reindent(src: &str, start: usize, end: usize) -> String {
    let line_start = src[..start].rfind('\n').map_or(0, |i| i + 1);
    let base = src[line_start..start]
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .count();
    src[start..end]
        .split('\n')
        .enumerate()
        .map(|(i, line)| {
            if i == 0 {
                return line.to_string();
            }
            let cut = line
                .char_indices()
                .take_while(|(j, c)| *j < base && (*c == ' ' || *c == '\t'))
                .count();
            line[cut..].to_string()
        })
        .collect::<Vec<_>>()
        .join("\n    ")
}
