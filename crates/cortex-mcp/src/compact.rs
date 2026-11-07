//! Compact text renderers for tool output: one line per hit, no json framing.
//! Pure functions so later tools can reuse `relativize` and the line shape.

use cortex_agent::{
    DefInfo, DependencyReport, DiagnosticInfo, FileSummary, Location, ProjectOverview,
    SymbolContext,
};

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

/// Lexically fold `.` and `..` out of a relative path and join with '/'.
/// `None` when a `..` would climb above the start. No filesystem access, so
/// it is safe on paths that do not exist.
pub(crate) fn normalize_rel(path: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            p => parts.push(p),
        }
    }
    Some(parts.join("/"))
}

/// An absolute path with `.` and `..` folded out lexically. `None` for a
/// relative path or one that climbs above the filesystem root.
pub(crate) fn normalize_abs(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;
    Some(format!("/{}", normalize_rel(rest)?))
}

/// Collapse a snippet to one trimmed line (inner newlines become spaces).
pub(crate) fn single_line(snippet: &str) -> String {
    snippet.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn line(root: Option<&str>, loc: &Location) -> String {
    // a tagged hit (find_usages import lines) shows its kind before the snippet
    let tag = loc.kind.map(|k| format!("[{k}] ")).unwrap_or_default();
    format!(
        "{}:{}:{}: {tag}{}",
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

/// Card: signature line, `defined at path:line:col`, then one line per usage.
/// Never "no results": a card always has its two header lines.
pub(crate) fn render_context(root: Option<&str>, c: &SymbolContext) -> String {
    let d = &c.defined_at;
    let mut lines = vec![
        single_line(&c.signature),
        format!(
            "defined at {}:{}:{}",
            relativize(root, &d.path),
            d.line,
            d.column
        ),
    ];
    lines.extend(c.usages.iter().map(|u| line(root, u)));
    if let (0, Some(why)) = (c.usage_count, c.reached) {
        lines.push(format!("no visible uses: {why}"));
    }
    lines.join("\n")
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

/// One `path:line: kind name (N uses)` line per definition; a zero-use def
/// that is reached implicitly reads `(0 uses, why)`.
pub(crate) fn render_outline(root: Option<&str>, defs: &[DefInfo]) -> String {
    join(
        defs.iter()
            .map(|d| {
                // a zero count on a def something else reaches is not dead code
                let why = match (d.usage_count, d.reached) {
                    (0, Some(r)) => format!(", {r}"),
                    _ => String::new(),
                };
                format!(
                    "{}:{}: {} {} ({} uses{why})",
                    relativize(root, &d.location.path),
                    d.location.line,
                    d.kind,
                    d.name,
                    d.usage_count
                )
            })
            .collect(),
    )
}

fn file_line(root: Option<&str>, f: &FileSummary) -> String {
    let path = relativize(root, &f.path);
    let mut out = if f.symbols.is_empty() {
        format!("{path}: (no definitions)")
    } else {
        let syms: Vec<String> = f
            .symbols
            .iter()
            .map(|s| format!("{} {}", s.kind, s.name))
            .collect();
        format!("{path}: {}", syms.join(", "))
    };
    // deps segment only when there are any
    if !f.depends_on.is_empty() {
        let deps: Vec<String> = f.depends_on.iter().map(|d| relativize(root, d)).collect();
        out.push_str(&format!(" | deps: {}", deps.join(", ")));
    }
    out
}

/// One line per file, then a final `problems: N` line (never "no results").
pub(crate) fn render_overview(root: Option<&str>, ov: &ProjectOverview) -> String {
    let mut lines: Vec<String> = ov.files.iter().map(|f| file_line(root, f)).collect();
    lines.push(format!("problems: {}", ov.problem_count));
    lines.join("\n")
}

/// `depends on:` and `used by:` sections, one relative path per line, `none`
/// for an empty list. Never "no results": both headers are always present.
pub(crate) fn render_dependencies(root: Option<&str>, d: &DependencyReport) -> String {
    let section = |header: &str, paths: &[String]| {
        let mut lines = vec![header.to_string()];
        if paths.is_empty() {
            lines.push("none".to_string());
        } else {
            lines.extend(paths.iter().map(|p| relativize(root, p)));
        }
        lines
    };
    let mut out = section("depends on:", &d.depends_on);
    out.extend(section("used by:", &d.depended_by));
    out.join("\n")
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
    fn empty_overview_is_problems_zero() {
        let ov = ProjectOverview {
            files: vec![],
            problem_count: 0,
        };
        assert_eq!(render_overview(None, &ov), "problems: 0");
        assert_eq!(render_outline(None, &[]), "no results");
    }

    #[test]
    fn empty_is_no_results() {
        assert_eq!(render_locations(None, &[]), "no results");
        assert_eq!(render_defs(None, &[]), "no results");
        assert_eq!(render_diagnostics(None, &[]), "no results");
    }
}
