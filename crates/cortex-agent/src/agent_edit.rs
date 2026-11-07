//! The editing half of the agent surface: rename, raw edits, quick fixes,
//! extract-function and inline-variable, each reported as an EditReport.

use std::collections::BTreeSet;

use cortex_core::{FileId, Intent};

use crate::agent::Agent;
use crate::types::EditReport;

impl Agent {
    /// Rename through the engine: the agent supplies a position and a new name,
    /// the engine resolves the symbol and rewrites exactly its occurrences.
    pub fn rename(&mut self, file: FileId, byte: usize, new_name: &str) -> EditReport {
        let mut changed: BTreeSet<String> = BTreeSet::new();
        let mut unverified_uses = vec![];
        // a cursor on a member use renames the def that use reaches
        let (file, byte) = match self.engine.graph().symbol_at(file, byte) {
            None => self
                .member_target(file, byte)
                .map_or((file, byte), |d| (d.file, d.start_byte)),
            Some(_) => (file, byte),
        };
        if let Some(def) = self.def_at(file, byte) {
            unverified_uses = self.unverified_uses(&def);
            self.record_path(&mut changed, def.file);
            for u in self.engine.graph().usages(&def) {
                self.record_path(&mut changed, u.file);
            }
        }
        let r = self.engine.apply(Intent::Rename {
            file,
            byte,
            to: new_name.to_string(),
        });
        EditReport {
            applied: r.occurrences > 0,
            occurrences: r.occurrences,
            changed_files: changed.into_iter().collect(),
            unverified_uses,
        }
    }
    pub fn edit(&mut self, file: FileId, start: usize, old_end: usize, text: &str) -> EditReport {
        let r = self.engine.apply(Intent::Edit {
            file,
            start,
            old_end,
            text: text.to_string(),
        });
        EditReport {
            applied: true,
            occurrences: r.occurrences,
            changed_files: vec![self.engine.path_of(file).unwrap_or_default()],
            unverified_uses: vec![],
        }
    }
    /// Quick-fix titles available for an unresolved reference named `name`.
    pub fn quick_fixes(&self, file: FileId, name: &str) -> Vec<String> {
        match self.unresolved_byte(file, name) {
            Some(byte) => self
                .engine
                .quick_fixes(file, byte)
                .into_iter()
                .map(|f| f.title)
                .collect(),
            None => vec![],
        }
    }
    /// Apply the first available quick-fix for an unresolved reference, through
    /// the intent path.
    pub fn apply_quick_fix(&mut self, file: FileId, name: &str) -> EditReport {
        let none = EditReport::default();
        let Some(byte) = self.unresolved_byte(file, name) else {
            return none;
        };
        match self.engine.quick_fixes(file, byte).into_iter().next() {
            Some(fix) => {
                self.engine.apply(fix.to_intent());
                EditReport {
                    applied: true,
                    occurrences: 1,
                    changed_files: vec![self.engine.path_of(file).unwrap_or_default()],
                    unverified_uses: vec![],
                }
            }
            None => none,
        }
    }
    /// The byte of a symbol a fix can target: an unresolved reference to create,
    /// or a definition to remove.
    fn unresolved_byte(&self, file: FileId, name: &str) -> Option<usize> {
        let unresolved_ref = self
            .engine
            .graph()
            .references()
            .into_iter()
            .find(|r| r.file == file && r.name == name && self.engine.graph().resolve(r).is_empty())
            .map(|r| r.start_byte);
        unresolved_ref
            .or_else(|| {
                self.engine
                    .graph()
                    .definitions()
                    .into_iter()
                    .filter(|d| d.file == file && d.name == name)
                    .min_by_key(|d| d.kind.is_navigation_only())
                    .map(|d| d.start_byte)
            })
            .or_else(|| {
                self.engine
                    .graph()
                    .imports_named(name)
                    .into_iter()
                    .find(|i| i.file == file)
                    .map(|i| i.start_byte)
            })
    }
    /// Why `start..end` cannot be extracted without breaking the code, or
    /// `None` when it can.
    pub fn extract_blocker(&self, file: FileId, start: usize, end: usize) -> Option<String> {
        self.engine.extract_blocker(file, start, end)
    }
    /// Extract a byte range into a new function; replaces the range with a call.
    pub fn extract_function(
        &mut self,
        file: FileId,
        start: usize,
        end: usize,
        name: &str,
    ) -> EditReport {
        let r = self.engine.apply(Intent::Extract {
            file,
            start,
            end,
            name: name.to_string(),
        });
        self.refactor_report(file, r.occurrences)
    }
    fn refactor_report(&self, file: FileId, occurrences: usize) -> EditReport {
        let applied = occurrences > 0;
        EditReport {
            applied,
            occurrences,
            changed_files: if applied {
                vec![self.engine.path_of(file).unwrap_or_default()]
            } else {
                vec![]
            },
            unverified_uses: vec![],
        }
    }
    /// Inline the local variable at a position: its uses become its initializer
    /// and the declaration is removed. A no-op (applied=false) when the variable
    /// is shadowed, reassigned, or not a simple local binding.
    pub fn inline_variable(&mut self, file: FileId, byte: usize) -> EditReport {
        let r = self.engine.apply(Intent::InlineVariable { file, byte });
        self.refactor_report(file, r.occurrences)
    }
}
