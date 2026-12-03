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
        self.graph.set_file_crate_aliases(
            file,
            crate::crate_alias::crate_aliases(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_default_export(
            file,
            crate::ts_default::default_export(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_rust_blocks(
            file,
            crate::rust_blocks::rust_blocks(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_rust_returns(
            file,
            crate::rust_returns::rust_returns(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_py_classes(
            file,
            crate::python_classes::py_classes(f.lang, &f.tree, &f.rope),
        );
        IntentResult {
            files_touched: 1,
            occurrences: 1,
            parse,
            diff: times.diff,
            extract: times.extract,
            shift: times.shift,
            ..Default::default()
        }
    }

    /// Apply edits to one file (must be sorted descending by start so earlier
    /// offsets stay valid), reparse incrementally, and re-index the whole file.
    /// Used by multi-site edits like rename.
    pub(super) fn edit_file(&mut self, file: FileId, edits: Vec<RawEdit>) -> IntentResult {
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
        self.graph
            .set_file_ifaces(file, super::go_iface_methods(f.lang, &f.tree, &f.rope));
        self.graph.set_file_crate_aliases(
            file,
            crate::crate_alias::crate_aliases(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_default_export(
            file,
            crate::ts_default::default_export(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_rust_blocks(
            file,
            crate::rust_blocks::rust_blocks(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_rust_returns(
            file,
            crate::rust_returns::rust_returns(f.lang, &f.tree, &f.rope),
        );
        self.graph.set_file_py_classes(
            file,
            crate::python_classes::py_classes(f.lang, &f.tree, &f.rope),
        );

        IntentResult {
            files_touched: 1,
            occurrences: edits.len(),
            parse,
            diff: Duration::ZERO,
            extract,
            shift: Duration::ZERO,
            ..Default::default()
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
                // a use under a renamed dynamic binding keeps its local name
                if u.name == def.name && seen.insert((u.file, u.start_byte)) {
                    occurrences.push(u);
                }
            }
        }
        let index = crate::index::Index::new(&self.graph);
        for imp in self.graph.imports_named(&target.name) {
            // `use a::b::{self}` is an import named `b` spelled `self`:
            // rewriting it would replace the keyword
            let spelled = imp.end_byte - imp.start_byte == imp.name.len();
            if spelled
                && self.files.get(&imp.file).map(|f| f.lang) == target_lang
                && self.import_names_defs(&index, &imp, &defs)
                && seen.insert((imp.file, imp.start_byte))
            {
                occurrences.push(imp);
            }
        }
        let mut aliased = Vec::new();
        for def in &defs {
            aliased.extend(self.aliased_import_names(&index, def));
        }

        let mut by_file: HashMap<FileId, Vec<RawEdit>> = HashMap::new();
        for (file, start, end) in aliased {
            if seen.insert((file, start)) {
                by_file.entry(file).or_default().push(RawEdit {
                    start,
                    old_end: end,
                    new_text: to.to_string(),
                });
            }
        }
        for s in &occurrences {
            // `Point { x }` names both the field and a local: renaming the
            // field must keep the local, `Point { new: x }`
            let shorthand = s.role == SymbolRole::MemberRef
                && crate::member_refs::is_shorthand(s.module.as_deref());
            // TS/JS `{ a }` keeps the property name: `{ a: new }`
            let js_shorthand = self.is_js_shorthand(s);
            let new_text = if shorthand {
                format!("{to}: {}", s.name)
            } else if js_shorthand {
                format!("{}: {to}", s.name)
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
            occurrences: by_file.values().map(Vec::len).sum(),
            ..Default::default()
        };
        for (file, mut edits) in by_file {
            edits.sort_by_key(|e| std::cmp::Reverse(e.start));
            let r = self.edit_file(file, edits);
            result.files_touched += 1;
            result.touched.push(file);
            result.parse += r.parse;
            result.extract += r.extract;
        }
        result
    }
}
