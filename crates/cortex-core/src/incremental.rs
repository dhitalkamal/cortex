use std::time::{Duration, Instant};

use ropey::Rope;
use tree_sitter::Tree;

use crate::symbols;
use crate::types::{FileId, Symbol};

/// Where re-index time goes, so the spike can see which step (if any) still
/// scales with file size.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReindexTimes {
    pub diff: Duration,
    pub extract: Duration,
    pub shift: Duration,
}

/// Widen a changed byte span to the smallest top-level item that fully contains
/// it, so the window's edges fall on item boundaries no symbol can straddle. If
/// the span isn't inside a single item, this returns the whole file — a correct
/// (if non-incremental) fallback.
fn snap_to_item(tree: &Tree, lo: usize, hi: usize) -> (usize, usize) {
    let root = tree.root_node();
    let mut node = root.descendant_for_byte_range(lo, hi).unwrap_or(root);
    while let Some(parent) = node.parent() {
        if parent == root {
            break;
        }
        node = parent;
    }
    (node.start_byte(), node.end_byte())
}

/// Rebuild one file's symbols after a single edit without rescanning the whole
/// tree: re-extract only the changed item's window, keep symbols before it,
/// and shift symbols after it by the edit's byte delta.
#[allow(clippy::too_many_arguments)]
pub fn reindex(
    query: &symbols::TagsQuery,
    old_tree: &Tree,
    new_tree: &Tree,
    rope: &Rope,
    file: FileId,
    prev: Vec<Symbol>,
    start: usize,
    old_end: usize,
    new_end: usize,
    lang: crate::lang::Lang,
) -> (Vec<Symbol>, ReindexTimes) {
    // The changed window must cover the *full* extent the reparse touched, not
    // just the edited item: one edit can restructure how downstream text parses
    // (e.g. an unbalanced brace). `changed_ranges` reports that extent; snapping
    // the edit position alone silently drops symbols outside it.
    let td = Instant::now();
    let mut lo = start;
    let mut hi = new_end;
    for r in old_tree.changed_ranges(new_tree) {
        lo = lo.min(r.start_byte);
        hi = hi.max(r.end_byte);
    }
    let (lo, hi) = snap_to_item(new_tree, lo, hi);
    let diff = td.elapsed();

    let te = Instant::now();
    let fresh = symbols::extract_range(query, new_tree, rope, file, lo, hi, lang);
    let extract = te.elapsed();

    let ts = Instant::now();
    let delta = new_end as isize - old_end as isize;
    let old_window_end = (hi as isize - delta) as usize;
    let mut next = Vec::with_capacity(prev.len());
    for mut s in prev {
        if s.end_byte <= lo {
            next.push(s);
        } else if s.start_byte >= old_window_end {
            // Safe because the window is a whole top-level item: a symbol after
            // it has its scope entirely after it too, so both shift by `delta`.
            s.start_byte = (s.start_byte as isize + delta) as usize;
            s.end_byte = (s.end_byte as isize + delta) as usize;
            if let Some((lo, hi)) = s.scope.as_mut() {
                *lo = (*lo as isize + delta) as usize;
                *hi = (*hi as isize + delta) as usize;
            }
            if let Some(m) = s.inline_mod.as_mut() {
                *m = (*m as isize + delta) as usize;
            }
            next.push(s);
        }
        // Otherwise the symbol is inside the edited window; drop it and let the
        // fresh extraction replace it.
    }
    next.extend(fresh);
    let shift = ts.elapsed();

    (
        next,
        ReindexTimes {
            diff,
            extract,
            shift,
        },
    )
}
