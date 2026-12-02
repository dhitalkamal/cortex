//! Helpers for the map report: root stripping and budgeted item lists.

/// Removes the project root from text, so paths embedded in messages are
/// root relative like the path fields.
pub(crate) struct Stripper {
    root: String,
    prefix: String,
}

impl Stripper {
    pub(crate) fn new(root: &str) -> Stripper {
        let root = root.trim_end_matches('/').to_string();
        let prefix = format!("{root}/");
        Stripper { root, prefix }
    }

    pub(crate) fn strip(&self, text: &str) -> String {
        if self.root.is_empty() {
            return text.to_string();
        }
        text.replace(&self.prefix, "").replace(&self.root, ".")
    }
}

// room kept for the "... and N more" line and its newline
const MORE_RESERVE: usize = 30;

/// The lines that fit `budget` chars, then a `... and N more` line when some
/// were left out; `none` for an empty list. Whole lines only.
pub(crate) fn capped(lines: &[String], budget: usize) -> Vec<String> {
    if lines.is_empty() {
        return vec!["none".to_string()];
    }
    let mut used = 0;
    let mut kept = 0;
    for l in lines {
        used += l.len() + 1;
        if used + MORE_RESERVE > budget {
            break;
        }
        kept += 1;
    }
    let mut out: Vec<String> = lines[..kept].to_vec();
    if kept < lines.len() {
        out.push(format!("... and {} more", lines.len() - kept));
    }
    out
}

/// The dead code section: exact findings capped to `budget`, then one
/// `N possible not shown` line when `possible` > 0. With no exact findings
/// the possible line stands alone, and with neither it is `none`.
pub(crate) fn dead_section(exact: &[String], possible: usize, budget: usize) -> Vec<String> {
    if exact.is_empty() && possible > 0 {
        return vec![format!("{possible} possible not shown")];
    }
    let mut out = capped(exact, budget);
    if possible > 0 {
        out.push(format!("{possible} possible not shown"));
    }
    out
}
