//! Optional `path` prefix filter and `limit` line cap for the listing tools
//! (overview, outline, diagnostics). Filtering happens on the data before
//! rendering so json output is scoped too; limit only trims compact text.

use cortex_agent::{DefInfo, DiagnosticInfo, ProjectOverview};
use serde::Serialize;
use serde_json::Value;

use crate::compact::{
    normalize_rel, relativize, render_diagnostics, render_outline, render_overview,
};
use crate::format::{pretty, Format};

/// Default line cap for compact output.
const DEFAULT_LIMIT: usize = 200;

/// Parsed `path` and `limit` arguments.
struct Scope {
    /// root-relative prefix, empty means no filter
    prefix: String,
    /// the path climbed above the root: matches nothing
    escaped: bool,
    limit: usize,
}

/// Rooted paths (unix, backslash, drive letter) are not root-relative, so
/// folding them would turn them into bogus relative ones.
pub(crate) fn is_rooted(p: &str) -> bool {
    p.starts_with(['/', '\\']) || p.as_bytes().get(1) == Some(&b':')
}

impl Scope {
    fn parse(args: &Value, root: Option<&str>) -> Result<Scope, String> {
        let prefix = match args.get("path") {
            None => String::new(),
            Some(Value::String(s)) => relativize(root, s),
            Some(_) => return Err("path must be a string".to_string()),
        };
        // an absolute path equal to the root itself means the whole project
        let prefix = match root {
            Some(r) if prefix == r.trim_end_matches(['/', '\\']) => String::new(),
            _ => prefix,
        };
        // fold ./.. segments but keep a trailing '/' so `src/` stays a
        // directory-only prefix; an escape past the root matches nothing
        let (prefix, escaped) = if is_rooted(&prefix) {
            (prefix, false)
        } else {
            match normalize_rel(&prefix) {
                Some(n) if n.is_empty() => (n, false),
                Some(n) if prefix.ends_with(['/', '\\']) => (format!("{n}/"), false),
                Some(n) => (n, false),
                None => (String::new(), true),
            }
        };
        let limit = match args.get("limit") {
            None => DEFAULT_LIMIT,
            Some(v) => v
                .as_u64()
                .filter(|n| *n > 0)
                .map(|n| usize::try_from(n).unwrap_or(usize::MAX))
                .ok_or_else(|| "limit must be a positive integer".to_string())?,
        };
        Ok(Scope {
            prefix,
            escaped,
            limit,
        })
    }

    fn filtered(&self) -> bool {
        self.escaped || !self.prefix.is_empty()
    }

    fn keep(&self, root: Option<&str>, path: &str) -> bool {
        !self.escaped && relativize(root, path).starts_with(&self.prefix)
    }

    /// Keep the first `limit` lines and note how many were dropped.
    fn truncate(&self, text: String) -> String {
        let total = text.lines().count();
        if total <= self.limit {
            return text;
        }
        let mut kept: Vec<&str> = text.lines().take(self.limit).collect();
        let note = format!("{} more lines, narrow with path=...", total - self.limit);
        kept.push(&note);
        kept.join("\n")
    }

    /// Compact text: a filter that matched nothing is "", else truncate.
    fn finish<T>(&self, items: &[T], text: String) -> String {
        if self.filtered() && items.is_empty() {
            return String::new();
        }
        self.truncate(text)
    }
}

/// Filter a list of items by path, then render (compact) or serialize (json).
fn list<T: Serialize>(
    args: &Value,
    root: Option<&str>,
    items: Vec<T>,
    path_of: impl Fn(&T) -> &str,
    render: impl Fn(&[T]) -> String,
) -> Result<String, String> {
    let fmt = Format::parse(args)?;
    let scope = Scope::parse(args, root)?;
    let items: Vec<T> = items
        .into_iter()
        .filter(|i| scope.keep(root, path_of(i)))
        .collect();
    Ok(match fmt {
        Format::Json => pretty(&items),
        Format::Compact => scope.finish(&items, render(&items)),
    })
}

pub(crate) fn outline(
    args: &Value,
    root: Option<&str>,
    defs: Vec<DefInfo>,
) -> Result<String, String> {
    list(
        args,
        root,
        defs,
        |d| &d.location.path,
        |v| render_outline(root, v),
    )
}

pub(crate) fn diagnostics(
    args: &Value,
    root: Option<&str>,
    diags: Vec<DiagnosticInfo>,
) -> Result<String, String> {
    list(
        args,
        root,
        diags,
        |d| &d.location.path,
        |v| render_diagnostics(root, v),
    )
}

pub(crate) fn overview(
    args: &Value,
    root: Option<&str>,
    mut ov: ProjectOverview,
) -> Result<String, String> {
    let fmt = Format::parse(args)?;
    let scope = Scope::parse(args, root)?;
    ov.files.retain(|f| scope.keep(root, &f.path));
    Ok(match fmt {
        Format::Json => pretty(&ov),
        Format::Compact => {
            let text = render_overview(root, &ov);
            if !scope.filtered() {
                return Ok(scope.truncate(text));
            }
            // a filtered view has no project-wide problems line
            let files = text.rsplit_once('\n').map(|(f, _)| f).unwrap_or("");
            scope.finish(&ov.files, files.to_string())
        }
    })
}
