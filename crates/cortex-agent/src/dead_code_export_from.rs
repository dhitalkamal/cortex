//! TS/JS module re-exports (`export { a } from "./x"`, `export type { T }
//! from`, `export * from`, `export * as ns from`): the named file is imported
//! by the statement even when no def is referenced, but only while the
//! re-exporting file is itself alive.

use std::collections::{BTreeSet, HashMap};

use cortex_core::FileId;

use crate::agent::Agent;
use crate::dead_code_facts::{tongue_of, Tongue};
use crate::dead_code_reexports::resolve;

/// Removes from `dead` every file a live file re-exports. A rescued file is
/// live too, so its own re-exports are followed until nothing changes.
pub(crate) fn rescue_export_from(agent: &Agent, dead: &mut BTreeSet<FileId>) {
    let ids: HashMap<String, FileId> = agent
        .engine
        .open_files()
        .into_iter()
        .filter_map(|f| agent.engine.path_of(f).map(|p| (p, f)))
        .collect();
    let mut edges: Vec<(FileId, FileId)> = Vec::new();
    for (path, id) in &ids {
        if tongue_of(path) != Some(Tongue::Script) {
            continue;
        }
        for spec in export_from_specifiers(&agent.source(*id)) {
            if let Some(target) = resolve(path, &spec, |t| ids.contains_key(t)) {
                edges.push((*id, ids[&target]));
            }
        }
    }
    loop {
        let before = dead.len();
        for (from, to) in &edges {
            if !dead.contains(from) {
                dead.remove(to);
            }
        }
        if dead.len() == before {
            return;
        }
    }
}

// the module specifier of every `export {..} from` / `export * from` statement
fn export_from_specifiers(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (at, _) in text.match_indices("export") {
        let line_start = text[..at].rfind('\n').map_or(0, |i| i + 1);
        if !text[line_start..at].trim().is_empty() {
            continue;
        }
        let rest = text[at + "export".len()..].trim_start();
        let rest = rest.strip_prefix("type").map_or(rest, str::trim_start);
        let after = if let Some(star) = rest.strip_prefix('*') {
            let star = star.trim_start();
            // `* as ns from`: skip the alias
            match star.strip_prefix("as ") {
                Some(alias) => alias.trim_start().trim_start_matches(is_ident),
                None => star,
            }
        } else if let Some(braced) = rest.strip_prefix('{') {
            match braced.split_once('}') {
                Some((_, after)) => after,
                None => continue,
            }
        } else {
            continue;
        };
        let Some(after) = after.trim_start().strip_prefix("from") else {
            continue;
        };
        let after = after.trim_start();
        let Some(quote) = after.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            continue;
        };
        if let Some(spec) = after[1..].split(quote).next() {
            out.push(spec.to_string());
        }
    }
    out
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_' || c == '$'
}
