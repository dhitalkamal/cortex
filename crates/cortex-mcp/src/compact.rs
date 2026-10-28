//! Compact text renderers for tool output: one line per hit, no json framing.
//! Pure functions so later tools can reuse `relativize` and the line shape.

use cortex_agent::{DefInfo, DiagnosticInfo, Location};

/// Reply for an empty result, so an agent never sees an empty string.
const NO_RESULTS: &str = "no results";

/// Strip the project root (and its separator) from `path`. A path not under
/// the root, or no root at all, comes back unchanged.
pub(crate) fn relativize(root: Option<&str>, path: &str) -> String {
    let Some(root) = root else {
        return path.to_string();
    };
    // tolerate a trailing slash on the root
    let root = root.trim_end_matches(['/', '\\']);
    // require a separator right after the root so "/proj2/x" is not under "/proj"
    match path.strip_prefix(root) {
        Some(rest) if rest.starts_with(['/', '\\']) => rest[1..].to_string(),
        _ => path.to_string(),
    }
}

/// Collapse a snippet to one trimmed line (inner newlines become spaces).
pub(crate) fn single_line(snippet: &str) -> String {
    snippet.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn line(root: Option<&str>, loc: &Location) -> String {
    format!(
        "{}:{}:{}: {}",
        relativize(root, &loc.path),
        loc.line,
        loc.column,
        single_line(&loc.snippet)
    )
}

/// Join rendered lines with '\n' (no trailing newline), or "no results".
fn join(lines: Vec<String>) -> String {
    if lines.is_empty() {
        NO_RESULTS.to_string()
    } else {
        lines.join("\n")
    }
}

/// One `path:line:col: snippet` line per location.
pub(crate) fn render_locations(root: Option<&str>, locs: &[Location]) -> String {
    join(locs.iter().map(|l| line(root, l)).collect())
}

/// One line per definition, using its `location`.
pub(crate) fn render_defs(root: Option<&str>, defs: &[DefInfo]) -> String {
    join(defs.iter().map(|d| line(root, &d.location)).collect())
}

/// One `path:line:col: severity: message` line per diagnostic.
pub(crate) fn render_diagnostics(root: Option<&str>, diags: &[DiagnosticInfo]) -> String {
    join(
        diags
            .iter()
            .map(|d| {
                format!(
                    "{}:{}:{}: {}: {}",
                    relativize(root, &d.location.path),
                    d.location.line,
                    d.location.column,
                    d.severity,
                    single_line(&d.message)
                )
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relativize_cases() {
        assert_eq!(relativize(Some("/p"), "/p/a/b.rs"), "a/b.rs");
        assert_eq!(relativize(Some("/p/"), "/p/a/b.rs"), "a/b.rs");
        assert_eq!(relativize(Some("/p"), "/p2/b.rs"), "/p2/b.rs");
        assert_eq!(relativize(Some("/p"), "/other/b.rs"), "/other/b.rs");
        assert_eq!(relativize(None, "/p/b.rs"), "/p/b.rs");
    }

    #[test]
    fn single_line_trims_and_joins() {
        assert_eq!(single_line("  fn a()\n    { 1 }\n"), "fn a() { 1 }");
    }

    #[test]
    fn empty_is_no_results() {
        assert_eq!(render_locations(None, &[]), "no results");
        assert_eq!(render_defs(None, &[]), "no results");
        assert_eq!(render_diagnostics(None, &[]), "no results");
    }
}
