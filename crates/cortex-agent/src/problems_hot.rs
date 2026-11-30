//! Hot spots (many dependents, many lines) and oversized files.

use std::collections::{BTreeMap, BTreeSet};

use cortex_core::index::Resolution;
use cortex_core::FileId;

use crate::agent::Agent;
use crate::dead_code_facts::tongue_of;
use crate::problems::Problem;

const MAX_LINES: usize = 500;
const HOT_LIMIT: usize = 5;

// loaded source files with their path and line count, in file id order
fn source_files(agent: &Agent) -> Vec<(FileId, String, usize)> {
    agent
        .engine
        .open_files()
        .into_iter()
        .filter_map(|f| {
            let path = agent.engine.path_of(f)?;
            tongue_of(&path)?;
            Some((f, path, agent.source(f).lines().count()))
        })
        .collect()
}

/// The top files by distinct dependent files times line count; a file fewer
/// than two files depend on is never a hot spot.
pub(crate) fn hot_spots(
    agent: &Agent,
    res: &Resolution,
    edges: &BTreeMap<(FileId, FileId), usize>,
) -> Vec<Problem> {
    let mut scored: Vec<(usize, String, usize, usize)> = source_files(agent)
        .into_iter()
        .filter_map(|(f, path, lines)| {
            let mut from: BTreeSet<FileId> = res.dependents_of(f).into_iter().collect();
            from.extend(edges.keys().filter(|k| k.1 == f).map(|k| k.0));
            from.remove(&f);
            let fan_in = from.len();
            (fan_in >= 2).then(|| (fan_in * lines, path, fan_in, lines))
        })
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    scored.truncate(HOT_LIMIT);
    scored
        .into_iter()
        .map(|(_, path, fan_in, lines)| Problem {
            line: 1,
            kind: "hot_spot",
            message: format!("{fan_in} files depend on it, {lines} lines"),
            fix: "split by responsibility so fewer files depend on all of it".into(),
            evidence: format!("{path}:1"),
            path,
        })
        .collect()
}

/// Source files with more than 500 lines.
pub(crate) fn oversized(agent: &Agent) -> Vec<Problem> {
    source_files(agent)
        .into_iter()
        .filter(|(_, _, lines)| *lines > MAX_LINES)
        .map(|(_, path, lines)| Problem {
            line: MAX_LINES + 1,
            kind: "oversized",
            message: format!("{lines} lines (limit {MAX_LINES})"),
            fix: "split by responsibility into modules under 300 lines".into(),
            evidence: format!("{path}:{}", MAX_LINES + 1),
            path,
        })
        .collect()
}
