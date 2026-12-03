//! TS/JS aliased named imports: `import { render as renderHono } from
//! "./hono"`. The engine binds a use of `renderHono` to the import, not to
//! the def `render`, so the def looks unused. Here the specifier is resolved
//! to its module file and each textual use of the alias counts as a use of
//! the top-level def with the original name. Matching is by text, so a
//! mention in a comment also counts: over-reading uses only hides a dead
//! def, never reports a live one.

use std::collections::{HashMap, HashSet};

use cortex_core::{FileId, Symbol};

use crate::dead_code_facts::{tongue_of, Tongue};
use crate::dead_code_py_alias::alias_uses;
use crate::dead_code_reach::{Graph, Scan};
use crate::dead_code_reexports::resolve;

impl Scan<'_, '_> {
    pub(crate) fn link_ts_aliases(&self, defs: &[Symbol], g: &mut Graph) {
        let engine = &self.agent.engine;
        let paths: HashMap<String, FileId> = engine
            .open_files()
            .into_iter()
            .filter_map(|f| engine.path_of(f).map(|p| (p, f)))
            .collect();
        for imp in engine.graph().imports() {
            let Some(from) = engine.path_of(imp.file) else {
                continue;
            };
            if tongue_of(&from) != Some(Tongue::Script) {
                continue;
            }
            let src = self.agent.source(imp.file);
            let Some((orig, spec)) = aliased_import(&src, &imp) else {
                continue;
            };
            let mut files: HashSet<FileId> = self.index.import_files(&imp).into_iter().collect();
            if let Some(t) = resolve(&from, &spec, |t| paths.contains_key(t)) {
                files.insert(paths[&t]);
            }
            let mut files: Vec<FileId> = files.into_iter().collect();
            files.sort();
            for at in alias_uses(&src, &imp) {
                self.use_top_def(defs, g, &files, &orig, imp.file, at);
            }
        }
    }
}

// (original name, module specifier) when the import symbol is the alias of
// `orig as alias` inside `import { .. } from "spec"`; None otherwise
fn aliased_import(src: &str, imp: &Symbol) -> Option<(String, String)> {
    let before = src.get(..imp.start_byte)?.trim_end();
    let head = before.strip_suffix("as")?;
    // `as` must be a word of its own
    if head.chars().next_back().is_some_and(|c| !c.is_whitespace()) {
        return None;
    }
    let head = head.trim_end();
    let orig: String = head
        .chars()
        .rev()
        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    if orig.is_empty() || orig == "default" {
        return None;
    }
    // the braces close, then `from "spec"`
    let after = src.get(imp.end_byte..)?;
    let (_, tail) = after.split_once('}')?;
    let tail = tail.trim_start().strip_prefix("from")?.trim_start();
    let quote = tail.chars().next().filter(|c| matches!(c, '"' | '\''))?;
    let spec = tail.get(1..)?.split(quote).next()?;
    Some((orig, spec.to_string()))
}
