//! Just enough of tsconfig.json to resolve path aliases: `compilerOptions.baseUrl`
//! and `compilerOptions.paths`. The engine has no json crate, so this scans
//! tokens (strings and structural punctuation) and tolerates comments and
//! trailing commas, which tsconfig files commonly contain.

use crate::module::{module_path, raw_path_key};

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

#[derive(Debug, PartialEq)]
enum Tok {
    Str(String),
    Punct(char),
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
fn join(base: &str, rel: &str) -> String {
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

fn tokenize(text: &str) -> Vec<Tok> {
    let chars: Vec<char> = text.chars().collect();
    let mut toks = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '"' => {
                let mut s = String::new();
                i += 1;
                while i < chars.len() && chars[i] != '"' {
                    // keep the escaped char as-is; paths rarely need more
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 1;
                    }
                    s.push(chars[i]);
                    i += 1;
                }
                toks.push(Tok::Str(s));
            }
            '/' if chars.get(i + 1) == Some(&'/') => {
                while i < chars.len() && chars[i] != '\n' {
                    i += 1;
                }
            }
            '/' if chars.get(i + 1) == Some(&'*') => {
                i += 2;
                while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                    i += 1;
                }
                i += 1;
            }
            c @ ('{' | '}' | '[' | ']' | ':' | ',') => toks.push(Tok::Punct(c)),
            _ => {}
        }
        i += 1;
    }
    toks
}

/// The string value of the first `"key": "value"` pair.
fn string_after_key(toks: &[Tok], key: &str) -> Option<String> {
    toks.windows(3).find_map(|w| match w {
        [Tok::Str(k), Tok::Punct(':'), Tok::Str(v)] if k == key => Some(v.clone()),
        _ => None,
    })
}

/// The `(pattern, targets)` pairs of the `"paths": { ... }` object.
fn paths_entries(toks: &[Tok]) -> Vec<(String, Vec<String>)> {
    let start = toks
        .windows(3)
        .position(|w| matches!(w, [Tok::Str(k), Tok::Punct(':'), Tok::Punct('{')] if k == "paths"));
    let Some(start) = start else {
        return vec![];
    };
    let mut out = Vec::new();
    let mut i = start + 3;
    while i < toks.len() && toks[i] != Tok::Punct('}') {
        // expect: "pattern" : [ "target" , ... ]
        if let (Tok::Str(pattern), Some(Tok::Punct(':')), Some(Tok::Punct('['))) =
            (&toks[i], toks.get(i + 1), toks.get(i + 2))
        {
            let mut targets = Vec::new();
            i += 3;
            while i < toks.len() && toks[i] != Tok::Punct(']') {
                if let Tok::Str(t) = &toks[i] {
                    targets.push(t.clone());
                }
                i += 1;
            }
            out.push((pattern.clone(), targets));
        }
        i += 1;
    }
    out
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
