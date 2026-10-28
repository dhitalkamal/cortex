//! A small hand-written .gitignore matcher. Supports bare names, trailing
//! slash (dirs only), leading slash or inner slash (anchored to the owning
//! dir), `*` (no slash), `?`, comments and blank lines. Negation (`!`) is
//! not supported: such lines are skipped. Paths passed to `matches` are
//! relative to the directory that owns the .gitignore, so nested files can
//! later each apply to their own subtree.

#[derive(Debug, Clone)]
struct Rule {
    pattern: Vec<char>,
    // true when the pattern must match the whole relative path
    anchored: bool,
    dir_only: bool,
}

#[derive(Debug, Clone, Default)]
pub struct Gitignore {
    rules: Vec<Rule>,
}

impl Gitignore {
    /// Parse .gitignore text into rules.
    pub fn parse(text: &str) -> Gitignore {
        let mut rules = Vec::new();
        for line in text.lines() {
            let line = line.trim();
            // blank, comment, and negation lines are skipped
            if line.is_empty() || line.starts_with('#') || line.starts_with('!') {
                continue;
            }
            let (body, dir_only) = match line.strip_suffix('/') {
                Some(b) => (b, true),
                None => (line, false),
            };
            let (body, lead) = match body.strip_prefix('/') {
                Some(b) => (b, true),
                None => (body, false),
            };
            if body.is_empty() {
                continue;
            }
            rules.push(Rule {
                anchored: lead || body.contains('/'),
                pattern: body.chars().collect(),
                dir_only,
            });
        }
        Gitignore { rules }
    }

    /// Whether `rel_path` (relative to the owning dir, `/` separated) is ignored.
    pub fn matches(&self, rel_path: &str, is_dir: bool) -> bool {
        let trimmed = rel_path.trim_matches('/');
        let rel: Vec<char> = trimmed.chars().collect();
        let base: Vec<char> = trimmed.rsplit('/').next().unwrap_or("").chars().collect();
        self.rules.iter().any(|r| {
            if r.dir_only && !is_dir {
                return false;
            }
            let target = if r.anchored { &rel } else { &base };
            glob(&r.pattern, target)
        })
    }
}

/// Glob match where `*` spans any run of non-slash chars and `?` one non-slash char.
fn glob(pat: &[char], text: &[char]) -> bool {
    match pat.split_first() {
        None => text.is_empty(),
        Some(('*', rest)) => {
            let mut i = 0;
            loop {
                if glob(rest, &text[i..]) {
                    return true;
                }
                if i >= text.len() || text[i] == '/' {
                    return false;
                }
                i += 1;
            }
        }
        Some((c, rest)) => match text.split_first() {
            Some((t, trest)) if (*c == '?' && *t != '/') || c == t => glob(rest, trest),
            _ => false,
        },
    }
}
