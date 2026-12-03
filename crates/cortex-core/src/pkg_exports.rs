//! Workspace packages for js/ts: a bare specifier that names a package of the
//! program (`zod/mini` with a package.json called `zod`) resolves through its
//! `exports` map to a source file, so it is project code, not an npm package.

use crate::module::{module_path, raw_path_key};

/// One package.json: its directory (raw path key), name and `exports` entries
/// as (subpath, candidate source targets).
#[derive(Clone)]
struct Package {
    dir: String,
    name: String,
    exports: Vec<(String, Vec<String>)>,
}

/// The packages declared by every package.json of the program.
#[derive(Default, Clone)]
pub struct Packages {
    packages: Vec<Package>,
}

/// The json values the exports map needs: strings and objects.
enum Json {
    Str(String),
    Obj(Vec<(String, Json)>),
    Other,
}

impl Packages {
    /// Register one package.json; ignored without a `name` and `exports`.
    pub fn add_package_json(&mut self, dir: &str, text: &str) {
        let mut p = Parser {
            s: text.as_bytes(),
            i: 0,
        };
        let Json::Obj(top) = p.value() else { return };
        let mut name = None;
        let mut exports = vec![];
        for (k, v) in top {
            match (k.as_str(), v) {
                ("name", Json::Str(n)) => name = Some(n),
                ("exports", Json::Obj(map)) => {
                    exports = map
                        .into_iter()
                        .map(|(sub, v)| {
                            let mut targets = vec![];
                            collect_sources(&v, &mut targets);
                            (sub, targets)
                        })
                        .collect()
                }
                _ => {}
            }
        }
        if let Some(name) = name {
            self.packages.push(Package {
                dir: raw_path_key(dir),
                name,
                exports,
            });
        }
    }

    /// Whether `spec` names a package of the program (and so is not external).
    pub fn is_workspace(&self, spec: &str) -> bool {
        self.packages.iter().any(|p| split(spec, &p.name).is_some())
    }

    /// The module paths a workspace specifier may point at, source files
    /// first as declared. `None` when no package of the program matches.
    pub fn resolve(&self, spec: &str) -> Option<Vec<Vec<String>>> {
        for p in &self.packages {
            let Some(sub) = split(spec, &p.name) else {
                continue;
            };
            for (pattern, targets) in &p.exports {
                let Some(star) = match_pattern(pattern, &sub) else {
                    continue;
                };
                return Some(
                    targets
                        .iter()
                        .map(|t| {
                            let t = t.replacen('*', star, 1);
                            module_path(&raw_path_key(&format!("{}/{}", p.dir, t)))
                        })
                        .collect(),
                );
            }
        }
        None
    }

    /// The directory of the package called exactly `name`, whether or not it
    /// has exports; the smallest dir when several share the name.
    pub fn dir_of_name(&self, name: &str) -> Option<&str> {
        self.packages
            .iter()
            .filter(|p| p.name == name)
            .map(|p| p.dir.as_str())
            .min()
    }

    /// The directory (raw path key) of the package `resolve` takes `spec`
    /// from: the first one with a matching name and exports entry.
    pub fn package_dir(&self, spec: &str) -> Option<&str> {
        self.packages.iter().find_map(|p| {
            let sub = split(spec, &p.name)?;
            p.exports
                .iter()
                .any(|(pattern, _)| match_pattern(pattern, &sub).is_some())
                .then_some(p.dir.as_str())
        })
    }
}

// the exports subpath of `spec` in package `name`: `zod/mini` -> `./mini`,
// `zod` -> `.`; `None` when the specifier is another package
fn split(spec: &str, name: &str) -> Option<String> {
    let rest = spec.strip_prefix(name)?;
    match rest {
        "" => Some(".".to_string()),
        r if r.starts_with('/') => Some(format!(".{r}")),
        _ => None,
    }
}

// exports patterns hold at most one `*`; returns what it captured
fn match_pattern<'a>(pattern: &str, sub: &'a str) -> Option<&'a str> {
    match pattern.split_once('*') {
        None => (pattern == sub).then_some(""),
        Some((pre, post)) => sub.strip_prefix(pre)?.strip_suffix(post),
    }
}

// every string under an exports entry that is a typescript source path
fn collect_sources(v: &Json, out: &mut Vec<String>) {
    match v {
        Json::Str(s) => {
            // built output under dist maps back to its source: dist/a.js -> src/a.ts
            if let Some(rest) = s.strip_prefix("./dist/") {
                let stem = [".js", ".mjs", ".cjs"]
                    .iter()
                    .find_map(|e| rest.strip_suffix(e));
                if let Some(stem) = stem.filter(|_| !s.ends_with(".d.ts")) {
                    out.push(format!("src/{stem}.ts"));
                }
                return;
            }
            let src = [".ts", ".tsx", ".mts", ".cts"]
                .iter()
                .any(|e| s.ends_with(e))
                || s.ends_with('*');
            if src && !s.ends_with(".d.ts") && !s.ends_with(".d.cts") && !s.ends_with(".d.mts") {
                out.push(s.trim_start_matches("./").to_string());
            }
        }
        Json::Obj(map) => map.iter().for_each(|(_, v)| collect_sources(v, out)),
        Json::Other => {}
    }
}

// a small json reader: enough for package.json, lenient on errors
struct Parser<'a> {
    s: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.s.get(self.i).is_some_and(u8::is_ascii_whitespace) {
            self.i += 1;
        }
    }

    fn string(&mut self) -> String {
        let mut out = Vec::new();
        self.i += 1;
        while let Some(&c) = self.s.get(self.i) {
            self.i += 1;
            match c {
                b'"' => break,
                b'\\' => {
                    if let Some(&n) = self.s.get(self.i) {
                        out.push(n);
                        self.i += 1;
                    }
                }
                _ => out.push(c),
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    fn value(&mut self) -> Json {
        self.ws();
        match self.s.get(self.i) {
            Some(b'"') => Json::Str(self.string()),
            Some(b'{') => {
                self.i += 1;
                let mut map = vec![];
                loop {
                    self.ws();
                    match self.s.get(self.i) {
                        Some(b'"') => {
                            let k = self.string();
                            self.ws();
                            if self.s.get(self.i) == Some(&b':') {
                                self.i += 1;
                            }
                            map.push((k, self.value()));
                        }
                        Some(b',') => self.i += 1,
                        Some(b'}') => {
                            self.i += 1;
                            break;
                        }
                        _ => break,
                    }
                }
                Json::Obj(map)
            }
            Some(_) => {
                // numbers, literals and arrays: skip to the next delimiter,
                // stepping over nested brackets
                let mut depth = 0usize;
                while let Some(&c) = self.s.get(self.i) {
                    match c {
                        b'[' | b'{' => depth += 1,
                        b']' | b'}' if depth == 0 => break,
                        b']' | b'}' => depth -= 1,
                        b',' if depth == 0 => break,
                        b'"' => {
                            self.string();
                            continue;
                        }
                        _ => {}
                    }
                    self.i += 1;
                }
                Json::Other
            }
            None => Json::Other,
        }
    }
}
