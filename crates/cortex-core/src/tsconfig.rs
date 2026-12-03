//! Just enough of tsconfig.json to resolve path aliases: `compilerOptions.baseUrl`
//! and `compilerOptions.paths`. The engine has no json crate, so this scans
//! tokens (strings and structural punctuation) and tolerates comments and
//! trailing commas, which tsconfig files commonly contain.

use crate::module::{module_path, raw_path_key};
use crate::tsconfig_scan::{paths_entries, string_after_key, tokenize};

/// Path alias rules gathered from every tsconfig in the loaded program.
#[derive(Default, Clone)]
pub struct PathAliases {
    rules: Vec<Rule>,
}

/// One `paths` entry: a pattern (`@/*`) and its target templates, already
/// joined onto the tsconfig directory and baseUrl (`src/*`).
#[derive(Clone)]
struct Rule {
    /// The tsconfig's directory, normalized like a file's raw directory.
    dir: String,
    /// The tsconfig dir was absolute: file module keys keep that leading
    /// root segment, so the alias-derived key must too.
    absolute: bool,
    pattern: String,
    targets: Vec<String>,
}

impl PathAliases {
    /// Add the rules of one tsconfig. `dir` is the directory holding it, as a
    /// `/` separated path relative to the program root ("" for the root).
    pub fn add_tsconfig(&mut self, dir: &str, text: &str) {
        let toks = tokenize(text);
        let base = string_after_key(&toks, "baseUrl").unwrap_or_else(|| ".".to_string());
        let base = join(dir, &base);
        for (pattern, targets) in paths_entries(&toks) {
            let targets = targets.iter().map(|t| join(&base, t)).collect();
            self.rules.push(Rule {
                dir: raw_path_key(dir),
                absolute: dir.starts_with('/'),
                pattern,
                targets,
            });
        }
    }

    /// The module path an aliased specifier maps to (`@/a/b` -> `["a","b"]`
    /// under `"@/*": ["src/*"]`), or `None` when no rule matches.
    pub fn resolve(&self, spec: &str) -> Option<Vec<String>> {
        self.rules.iter().find_map(|rule| rule.apply(spec))
    }

    /// Like `resolve`, for an importer in `raw_dir`: only configs in that
    /// directory or above count, and the deepest one with a matching rule wins.
    pub fn resolve_for(&self, raw_dir: &str, spec: &str) -> Option<Vec<String>> {
        let (rule, path) = self.nearest_rule(raw_dir, spec)?;
        Some(rule.module_of(&path))
    }

    /// The project-relative path (no extension) `resolve_for` maps `spec` to.
    /// Module paths drop `src/`, so this is what tells `a/src/x` from `src/x`.
    pub fn target_path_for(&self, raw_dir: &str, spec: &str) -> Option<String> {
        self.nearest_rule(raw_dir, spec).map(|(_, path)| path)
    }

    fn nearest_rule(&self, raw_dir: &str, spec: &str) -> Option<(&Rule, String)> {
        self.rules
            .iter()
            .filter(|r| is_ancestor(&r.dir, raw_dir))
            .filter_map(|r| Some((r, r.target_path(spec)?)))
            .reduce(|best, cur| {
                if cur.0.dir.len() > best.0.dir.len() {
                    cur
                } else {
                    best
                }
            })
    }
}

impl Rule {
    fn target_path(&self, spec: &str) -> Option<String> {
        let captured = match_pattern(&self.pattern, spec)?;
        let target = self.targets.first()?;
        Some(target.replacen('*', captured, 1))
    }

    fn apply(&self, spec: &str) -> Option<Vec<String>> {
        Some(self.module_of(&self.target_path(spec)?))
    }

    /// Reuse the file-path rule so `src/` and `index` collapse the same way.
    fn module_of(&self, target: &str) -> Vec<String> {
        let root = if self.absolute { "/" } else { "" };
        module_path(&format!("{root}{target}.ts"))
    }
}

fn is_ancestor(dir: &str, raw_dir: &str) -> bool {
    dir.is_empty()
        || raw_dir == dir
        || raw_dir
            .strip_prefix(dir)
            .is_some_and(|r| r.starts_with('/'))
}

/// Match a `paths` pattern with at most one `*`; returns the text the star
/// captured (empty for an exact pattern).
fn match_pattern<'a>(pattern: &str, spec: &'a str) -> Option<&'a str> {
    match pattern.split_once('*') {
        None => (pattern == spec).then_some(""),
        Some((pre, post)) => spec.strip_prefix(pre)?.strip_suffix(post),
    }
}

/// Join a relative path onto a base directory, dropping `.` segments and
/// resolving `..` where it can.
pub(crate) fn join(base: &str, rel: &str) -> String {
    let mut segs: Vec<&str> = base.split('/').filter(|s| !s.is_empty()).collect();
    for seg in rel.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            s => segs.push(s),
        }
    }
    segs.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn aliases(dir: &str, text: &str) -> PathAliases {
        let mut a = PathAliases::default();
        a.add_tsconfig(dir, text);
        a
    }

    #[test]
    fn maps_star_pattern_onto_src() {
        let a = aliases(
            "",
            r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "@/*": ["src/*"] } } }"#,
        );
        assert_eq!(a.resolve("@/lib/x").unwrap(), ["lib", "x"]);
        assert!(a.resolve("react").is_none());
    }

    #[test]
    fn tolerates_comments_and_trailing_commas() {
        let a = aliases(
            "",
            "{ // note\n \"compilerOptions\": { /* c */ \"paths\": { \"~/*\": [\"./app/*\",], }, }, }",
        );
        assert_eq!(a.resolve("~/a").unwrap(), ["app", "a"]);
    }

    #[test]
    fn nested_tsconfig_joins_its_directory() {
        let a = aliases(
            "web",
            r#"{ "compilerOptions": { "baseUrl": "src", "paths": { "@/*": ["*"] } } }"#,
        );
        assert_eq!(a.resolve("@/a").unwrap(), ["a"]);
    }

    #[test]
    fn no_paths_means_no_rules() {
        let a = aliases("", r#"{ "compilerOptions": {} }"#);
        assert!(a.resolve("@/a").is_none());
    }
}
