use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

use super::Engine;
use crate::incremental;
use crate::intent::{Intent, IntentResult};
use crate::parse::{apply_edit, reparse, RawEdit};
use crate::symbols;
use crate::types::{FileId, Symbol, SymbolRole};

impl Engine {
    pub fn apply(&mut self, intent: Intent) -> IntentResult {
        match intent {
            Intent::Edit {
                file,
                start,
                old_end,
                text,
            } => self.edit_incremental(
                file,
                RawEdit {
                    start,
                    old_end,
                    new_text: text,
                },
            ),
            Intent::Rename { file, byte, to } => self.rename(file, byte, &to),
            Intent::Extract {
                file,
                start,
                end,
                name,
            } => self.extract_function(file, start, end, &name),
            Intent::InlineVariable { file, byte } => self.inline_variable(file, byte),
        }
    }

    /// Extract a selected range into a new function and replace the range with a
    /// call to it. Parameters are the selection's free typed variables; when the
    /// selection is a single inferable expression, its type becomes the return.
    fn extract_function(
        &mut self,
        file: FileId,
        start: usize,
        end: usize,
        name: &str,
    ) -> IntentResult {
        // Validate before touching anything that slices by these offsets.
        // `extract_params`/`infer_selection` below both slice the rope at
        // `start..end` internally - if that range doesn't land on a UTF-8
        // char boundary, ropey panics. Reject invalid offsets here first so
        // callers get a no-op instead of a crashed process.
        let Some(state) = self.files.get(&file) else {
            return IntentResult::default();
        };
        let src = state.rope.to_string();
        if start >= end
            || end > src.len()
            || !src.is_char_boundary(start)
            || !src.is_char_boundary(end)
        {
            return IntentResult::default();
        }

        let params = self.extract_params(file, start, end);
        let ret = self.infer_selection(file, start, end);
        let Some(state) = self.files.get(&file) else {
            return IntentResult::default();
        };
        let wrapped =
            state
                .lang
                .wrap_function(name, &params, ret.as_deref(), src[start..end].trim());
        let args = params
            .iter()
            .map(|(n, _)| n.clone())
            .collect::<Vec<_>>()
            .join(", ");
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
                new_text: format!("{name}({args})"),
            },
        ];
        edits.sort_by(|a, b| b.start.cmp(&a.start));
        self.edit_file(file, edits)
    }

    /// The free variables used in a selection — identifiers whose type is known
    /// at the selection start (so they're bound outside it). These become the
    /// extracted function's parameters, in first-appearance order.
    fn extract_params(&self, file: FileId, start: usize, end: usize) -> Vec<(String, String)> {
        let Some(state) = self.files.get(&file) else {
            return vec![];
        };
        let mut ids: Vec<(usize, String)> = Vec::new();
        let mut stack = vec![state.tree.root_node()];
        while let Some(node) = stack.pop() {
            if node.kind() == "identifier" && node.start_byte() >= start && node.end_byte() <= end {
                ids.push((
                    node.start_byte(),
                    state.rope.byte_slice(node.byte_range()).to_string(),
                ));
            }
            let mut cursor = node.walk();
            for child in node.children(&mut cursor) {
                stack.push(child);
            }
        }
        ids.sort_by_key(|(b, _)| *b);

        let mut params = Vec::new();
        let mut seen = HashSet::new();
        for (_, name) in ids {
            if !seen.insert(name.clone()) {
                continue;
            }
            if let Some(ty) = self.type_of(file, &name, start) {
                params.push((name, ty));
            }
        }
        params
    }

    /// Inline a local variable: replace its in-scope uses with its initializer
    /// and delete the declaration. Conservative by design: it returns a no-op
    /// (empty result) rather than risk a wrong edit whenever the situation isn't
    /// a simple, unshadowed local binding.
    fn inline_variable(&mut self, file: FileId, byte: usize) -> IntentResult {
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
        // trailing newline), and replace each use with the parenthesized value.
        let line_start = state.rope.line_to_byte(state.rope.byte_to_line(stmt_span.0));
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
                new_text: format!("({value_text})"),
            });
        }
        edits.sort_by(|a, b| b.start.cmp(&a.start));

        let mut result = self.edit_file(file, edits);
        result.occurrences = uses.len();
        result
    }

    /// Replace a file's entire contents — used to restore an undo/redo snapshot.
    pub fn set_text(&mut self, file: FileId, text: &str) {
        let len = self
            .files
            .get(&file)
            .map(|f| f.rope.len_bytes())
            .unwrap_or(0);
        self.apply(Intent::Edit {
            file,
            start: 0,
            old_end: len,
            text: text.to_string(),
        });
    }

    /// Apply a single edit and rebuild only the affected region of the graph —
    /// the per-keystroke hot path. Timings split reparse from re-extraction.
    fn edit_incremental(&mut self, file: FileId, edit: RawEdit) -> IntentResult {
        let start = edit.start;
        let old_end = edit.old_end;
        let new_end = edit.start + edit.new_text.len();

        let f = self.files.get_mut(&file).unwrap();
        let input_edit = apply_edit(&mut f.rope, &edit);
        f.tree.edit(&input_edit);
        let old_tree = f.tree.clone();

        self.parser
            .set_language(&self.langs[&f.lang].language)
            .unwrap();
        let t0 = Instant::now();
        let new_tree = reparse(&mut self.parser, &f.rope, Some(&f.tree));
        let parse = t0.elapsed();

        let prev = self.graph.take_file(file);
        let (next, times) = incremental::reindex(
            &self.langs[&f.lang].query,
            &old_tree,
            &new_tree,
            &f.rope,
            file,
            prev,
            start,
            old_end,
            new_end,
            f.lang,
        );
        self.graph.set_file(file, next);

        f.tree = new_tree;
        self.graph
            .set_file_ifaces(file, super::go_iface_methods(f.lang, &f.tree, &f.rope));
        IntentResult {
            files_touched: 1,
            occurrences: 1,
            parse,
            diff: times.diff,
            extract: times.extract,
            shift: times.shift,
        }
    }

    /// Apply edits to one file (must be sorted descending by start so earlier
    /// offsets stay valid), reparse incrementally, and re-index the whole file.
    /// Used by multi-site edits like rename.
    fn edit_file(&mut self, file: FileId, edits: Vec<RawEdit>) -> IntentResult {
        let f = self.files.get_mut(&file).unwrap();
        for e in &edits {
            let input_edit = apply_edit(&mut f.rope, e);
            f.tree.edit(&input_edit);
        }

        self.parser
            .set_language(&self.langs[&f.lang].language)
            .unwrap();

        let t0 = Instant::now();
        let tree = reparse(&mut self.parser, &f.rope, Some(&f.tree));
        let parse = t0.elapsed();
        f.tree = tree;

        let t1 = Instant::now();
        let syms = symbols::extract(&self.langs[&f.lang].query, &f.tree, &f.rope, file, f.lang);
        let extract = t1.elapsed();
        self.graph.set_file(file, syms);
        self.graph.set_file_ifaces(file, super::go_iface_methods(f.lang, &f.tree, &f.rope));

        IntentResult {
            files_touched: 1,
            occurrences: edits.len(),
            parse,
            diff: Duration::ZERO,
            extract,
            shift: Duration::ZERO,
        }
    }

    /// Rename the symbol under a cursor: resolve it through the graph, then
    /// rewrite that definition, the references that resolve to it, and any
    /// imports of the same name — scope- and language-aware.
    fn rename(&mut self, file: FileId, byte: usize, to: &str) -> IntentResult {
        let target = match self.graph.symbol_at(file, byte) {
            Some(s) => s.clone(),
            None => return IntentResult::default(),
        };
        let defs = if target.role == SymbolRole::Def {
            vec![target.clone()]
        } else {
            self.graph.resolve(&target)
        };

        let target_lang = self.files.get(&target.file).map(|f| f.lang);
        let mut occurrences: Vec<Symbol> = Vec::new();
        let mut seen: HashSet<(FileId, usize)> = HashSet::new();
        for def in &defs {
            if seen.insert((def.file, def.start_byte)) {
                occurrences.push(def.clone());
            }
            for u in self.graph.usages(def) {
                if seen.insert((u.file, u.start_byte)) {
                    occurrences.push(u);
                }
            }
        }
        for imp in self.graph.imports_named(&target.name) {
            if self.files.get(&imp.file).map(|f| f.lang) == target_lang
                && seen.insert((imp.file, imp.start_byte))
            {
                occurrences.push(imp);
            }
        }

        let mut by_file: HashMap<FileId, Vec<RawEdit>> = HashMap::new();
        for s in &occurrences {
            // `Point { x }` names both the field and a local: renaming the
            // field must keep the local, `Point { new: x }`
            let shorthand = s.role == SymbolRole::MemberRef
                && s.module.as_deref() == Some(crate::member_refs::SHORTHAND);
            let new_text = if shorthand {
                format!("{to}: {}", s.name)
            } else {
                to.to_string()
            };
            by_file.entry(s.file).or_default().push(RawEdit {
                start: s.start_byte,
                old_end: s.end_byte,
                new_text,
            });
        }

        let mut result = IntentResult {
            occurrences: occurrences.len(),
            ..Default::default()
        };
        for (file, mut edits) in by_file {
            edits.sort_by(|a, b| b.start.cmp(&a.start));
            let r = self.edit_file(file, edits);
            result.files_touched += 1;
            result.parse += r.parse;
            result.extract += r.extract;
        }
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
