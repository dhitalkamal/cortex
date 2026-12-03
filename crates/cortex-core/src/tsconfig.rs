//! Just enough of tsconfig.json to resolve path aliases: `compilerOptions.baseUrl`
//! and `compilerOptions.paths`. The engine has no json crate, so this scans
//! tokens (strings and structural punctuation) and tolerates comments and
//! trailing commas, which tsconfig files commonly contain.

use crate::module::{module_path, raw_path_key};
use crate::tsconfig_chain::effective_paths;
use crate::tsconfig_scan::{scan_config, RawConfig};
use std::cell::RefCell;
use std::collections::BTreeMap;

/// Path alias rules gathered from every tsconfig in the loaded program.
#[derive(Default, Clone)]
pub struct PathAliases {
    /// rules in sorted config-path order (see `finalize`)
    rules: Vec<Rule>,
    /// directory (as `Rule.dir`) of every leaf config, pathless ones included,
    /// in sorted finalize order: a pathless nested config still owns its files
    owners: Vec<String>,
    configs: BTreeMap<String, Stored>,
    dirty: bool,
}

/// A config's directory as given, and its raw text.
#[derive(Clone)]
struct Stored {
    dir: String,
    text: String,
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
    /// Add the rules of one tsconfig, eagerly. `dir` is the directory holding
    /// it, as a `/` separated path relative to the program root ("" for the
    /// root). No workspace package lookup: use `add_config` + `finalize` for that.
    pub fn add_tsconfig(&mut self, dir: &str, text: &str) {
        self.add_config(dir, "tsconfig.json", text);
        self.finalize(&|_| None);
    }

    /// Store a config file's text; rules are built later by `finalize`, once
    /// every config (and package.json) of the program is known.
    pub fn add_config(&mut self, dir: &str, file_name: &str, text: &str) {
        let key = join(dir, file_name);
        let config = Stored {
            dir: dir.to_string(),
            text: text.to_string(),
        };
        self.configs.insert(key, config);
        self.dirty = true;
    }

    /// Rebuild the rules from every stored config, following `extends`. Does
    /// nothing unless a config was added since the last call.
    pub fn finalize(&mut self, package_dir: &dyn Fn(&str) -> Option<String>) {
        if !self.dirty {
            return;
        }
        self.dirty = false;
        // parse on demand: only leaves and the bases they reach are scanned
        let parsed: RefCell<BTreeMap<String, Option<RawConfig>>> = RefCell::default();
        let read = |p: &str| {
            let mut cache = parsed.borrow_mut();
            let entry = cache
                .entry(p.to_string())
                .or_insert_with(|| self.configs.get(p).map(|c| scan_config(&c.text)));
            entry.clone()
        };
        let mut rules = Vec::new();
        let mut owners = Vec::new();
        for (key, config) in self
            .configs
            .iter()
            .filter(|(k, _)| is_leaf(k, &self.configs))
        {
            owners.push(raw_path_key(&config.dir));
            for (pattern, targets) in effective_paths(key, &read, package_dir) {
                rules.push(Rule {
                    dir: raw_path_key(&config.dir),
                    absolute: config.dir.starts_with('/'),
                    pattern,
                    targets,
                });
            }
        }
        self.rules = rules;
        self.owners = owners;
    }

    /// The module path an aliased specifier maps to (`@/a/b` -> `["a","b"]`
    /// under `"@/*": ["src/*"]`), or `None` when no rule matches.
    pub fn resolve(&self, spec: &str) -> Option<Vec<String>> {
        self.rules.iter().find_map(|rule| rule.apply(spec))
    }

    /// Like `resolve`, for an importer in `raw_dir`: only the rules of its
    /// owning config count (see `nearest_rule`).
    pub fn resolve_for(&self, raw_dir: &str, spec: &str) -> Option<Vec<String>> {
        let (rule, path) = self.nearest_rule(raw_dir, spec)?;
        Some(rule.module_of(&path))
    }

    /// The project-relative path (no extension) `resolve_for` maps `spec` to.
    /// Module paths drop `src/`, so this is what tells `a/src/x` from `src/x`.
    pub fn target_path_for(&self, raw_dir: &str, spec: &str) -> Option<String> {
        self.nearest_rule(raw_dir, spec).map(|(_, path)| path)
    }

    /// Only the owning config's rules count: the deepest leaf config whose
    /// directory contains the importer. A nested config without the alias
    /// does not borrow an outer one.
    fn nearest_rule(&self, raw_dir: &str, spec: &str) -> Option<(&Rule, String)> {
        // sorted finalize order and `>=` (the earlier of two equal-length dirs
        // wins) keep an equal-dir pick stable
        let owner = self
            .owners
            .iter()
            .filter(|d| is_ancestor(d, raw_dir))
            .fold(None::<&String>, |best, cur| match best {
                Some(b) if b.len() >= cur.len() => Some(b),
                _ => Some(cur),
            })?;
        self.rules
            .iter()
            .filter(|r| r.dir == *owner)
            .find_map(|r| Some((r, r.target_path(spec)?)))
    }
}

impl Rule {
    fn target_path(&self, spec: &str) -> Option<String> {
        let captured = match_pattern(&self.pattern, spec)?;
        let target = self.targets.first()?;
        Some(strip_ts_extension(&target.replacen('*', captured, 1)).to_string())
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

/// `paths` targets may name the file itself; module paths want it bare.
/// `.d.ts` is listed first so it is not mistaken for a plain `.ts`.
fn strip_ts_extension(target: &str) -> &str {
    const EXTENSIONS: [&str; 9] = [
        ".d.ts", ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs",
    ];
    EXTENSIONS
        .iter()
        .find_map(|ext| target.strip_suffix(ext))
        .unwrap_or(target)
}

/// A tsconfig.json covers its directory, and so does a jsconfig.json unless a
/// tsconfig.json sits in the same directory (tsconfig wins entirely). Other
/// json files are bases that `extends` may pull in.
fn is_leaf(key: &str, configs: &BTreeMap<String, Stored>) -> bool {
    if is_named(key, "tsconfig.json") {
        return true;
    }
    match key.strip_suffix("jsconfig.json") {
        Some(dir) if dir.is_empty() || dir.ends_with('/') => {
            !configs.contains_key(&format!("{dir}tsconfig.json"))
        }
        _ => false,
    }
}

fn is_named(key: &str, name: &str) -> bool {
    key == name || key.strip_suffix(name).is_some_and(|d| d.ends_with('/'))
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

    fn alias_to(target: &str) -> PathAliases {
        aliases(
            "",
            &format!(
                r#"{{ "compilerOptions": {{ "baseUrl": ".", "paths": {{ "~ui": ["{target}"] }} }} }}"#
            ),
        )
    }

    #[test]
    fn target_with_ts_extension_resolves_like_the_extensionless_target() {
        let control = alias_to("libs/ui/index").resolve("~ui").unwrap();
        assert_eq!(control, ["libs", "ui"]);
        let with_ext = alias_to("libs/ui/index.ts").resolve("~ui").unwrap();
        assert_eq!(with_ext, control);
    }

    #[test]
    fn every_known_extension_resolves_like_the_extensionless_target() {
        let control = alias_to("libs/ui/index").resolve("~ui").unwrap();
        for ext in [
            ".d.ts", ".ts", ".tsx", ".mts", ".cts", ".js", ".jsx", ".mjs", ".cjs",
        ] {
            let a = alias_to(&format!("libs/ui/index{ext}"));
            assert_eq!(a.resolve("~ui").unwrap(), control, "extension {ext}");
        }
    }

    #[test]
    fn d_ts_is_stripped_as_one_unit() {
        let control = alias_to("types/index").resolve("~ui").unwrap();
        let a = alias_to("types/index.d.ts");
        assert_eq!(a.resolve("~ui").unwrap(), control);
        assert_eq!(a.target_path_for("", "~ui").unwrap(), "types/index");
    }

    #[test]
    fn target_path_for_drops_the_extension() {
        let a = alias_to("libs/ui/src/index.ts");
        assert_eq!(a.target_path_for("", "~ui").unwrap(), "libs/ui/src/index");
    }

    #[test]
    fn wildcard_target_with_extension_gives_the_extensionless_path() {
        let a = aliases(
            "",
            r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "~l/*": ["libs/*/src/index.tsx"] } } }"#,
        );
        assert_eq!(a.target_path_for("", "~l/ui").unwrap(), "libs/ui/src/index");
        assert_eq!(a.resolve("~l/ui").unwrap(), Vec::<String>::new());
    }

    #[test]
    fn unknown_extension_in_the_filename_is_not_stripped() {
        let a = alias_to("lib/foo.config");
        assert_eq!(a.target_path_for("", "~ui").unwrap(), "lib/foo.config");
        let b = aliases(
            "",
            r#"{ "compilerOptions": { "baseUrl": ".", "paths": { "~x/*": ["src/*"] } } }"#,
        );
        assert_eq!(b.target_path_for("", "~x/a.b").unwrap(), "src/a.b");
    }
}
