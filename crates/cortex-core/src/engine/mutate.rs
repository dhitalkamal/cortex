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
            by_file.entry(s.file).or_default().push(RawEdit {
                start: s.start_byte,
                old_end: s.end_byte,
                new_text: to.to_string(),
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
