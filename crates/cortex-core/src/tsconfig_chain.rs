//! walks a tsconfig `extends` chain and returns the effective `paths`, with every
//! target joined to a project-relative path.

use crate::tsconfig::join;
use crate::tsconfig_scan::RawConfig;

const MAX_DEPTH: usize = 16;

type Pairs = Vec<(String, Vec<String>)>;
type Read<'a> = &'a dyn Fn(&str) -> Option<RawConfig>;
type PackageDir<'a> = &'a dyn Fn(&str) -> Option<String>;

/// what a chain contributes so far: the nearest baseUrl (already joined to the dir
/// of the config that wrote it) and the nearest paths with that config's dir.
#[derive(Default)]
struct Effective {
    base_url: Option<String>,
    paths: Option<(String, Pairs)>,
}

fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

fn first_read(cands: &[String], read: Read) -> Option<(String, RawConfig)> {
    cands
        .iter()
        .find_map(|c| read(c).map(|cfg| (c.clone(), cfg)))
}

fn json_candidates(p: String) -> Vec<String> {
    let with_ext = format!("{p}.json");
    vec![p, with_ext]
}

fn resolve_extends(
    from_dir: &str,
    spec: &str,
    read: Read,
    package_dir: PackageDir,
) -> Option<(String, RawConfig)> {
    let cands = if spec.starts_with('/') {
        json_candidates(join("", spec))
    } else if spec.starts_with("./") || spec.starts_with("../") {
        json_candidates(join(from_dir, spec))
    } else {
        let scoped = spec.starts_with('@');
        let mut parts = spec.splitn(if scoped { 3 } else { 2 }, '/');
        let mut name = parts.next()?.to_string();
        if scoped {
            name = format!("{name}/{}", parts.next()?);
        }
        let dir = package_dir(&name)?;
        match parts.next().filter(|r| !r.is_empty()) {
            None => vec![join(&dir, "tsconfig.json")],
            Some(rest) => json_candidates(join(&dir, rest)),
        }
    };
    first_read(&cands, read)
}

fn load(
    path: &str,
    cfg: &RawConfig,
    chain: &mut Vec<String>,
    read: Read,
    package_dir: PackageDir,
) -> Effective {
    let mut eff = Effective::default();
    // chain holds the ancestors only, so a shared base reached twice still applies
    if chain.len() >= MAX_DEPTH || chain.iter().any(|p| p == path) {
        return eff;
    }
    chain.push(path.to_string());
    let dir = dir_of(path);
    for spec in &cfg.extends {
        if let Some((p, c)) = resolve_extends(dir, spec, read, package_dir) {
            let base = load(&p, &c, chain, read, package_dir);
            if base.base_url.is_some() {
                eff.base_url = base.base_url;
            }
            if base.paths.is_some() {
                eff.paths = base.paths;
            }
        }
    }
    chain.pop();
    if let Some(b) = &cfg.base_url {
        eff.base_url = Some(join(dir, b));
    }
    if let Some(p) = &cfg.paths {
        eff.paths = Some((dir.to_string(), p.clone()));
    }
    eff
}

/// effective (pattern, targets) pairs for the config at `leaf`; `read` looks up a
/// normalized path, `package_dir` maps a workspace package name to its dir.
// wired in a later task
#[allow(dead_code)]
pub(crate) fn effective_paths(leaf: &str, read: Read, package_dir: PackageDir) -> Pairs {
    let leaf = join("", leaf);
    let Some(cfg) = read(&leaf) else {
        return vec![];
    };
    let eff = load(&leaf, &cfg, &mut Vec::new(), read, package_dir);
    let Some((paths_dir, pairs)) = eff.paths else {
        return vec![];
    };
    let root = eff.base_url.unwrap_or(paths_dir);
    pairs
        .into_iter()
        .map(|(pat, targets)| (pat, targets.iter().map(|t| join(&root, t)).collect()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tsconfig_scan::scan_config;
    use std::collections::HashMap;

    type Pairs = Vec<(String, Vec<String>)>;

    fn run(leaf: &str, files: &[(&str, &str)], pkgs: &[(&str, &str)]) -> Pairs {
        let store: HashMap<String, RawConfig> = files
            .iter()
            .map(|(p, t)| (p.to_string(), scan_config(t)))
            .collect();
        let pkgs: HashMap<String, String> = pkgs
            .iter()
            .map(|(n, d)| (n.to_string(), d.to_string()))
            .collect();
        effective_paths(leaf, &|p| store.get(p).cloned(), &|n| pkgs.get(n).cloned())
    }

    fn want(items: &[(&str, &[&str])]) -> Pairs {
        items
            .iter()
            .map(|(p, t)| (p.to_string(), t.iter().map(|s| s.to_string()).collect()))
            .collect()
    }

    const BASE_AB: &str = r#"{"compilerOptions":{"paths":{"@a/*":["a/*"],"@b/*":["b/*"]}}}"#;
    const WEB: &str = "web/tsconfig.json";

    #[test]
    fn child_paths_replace_base_paths_whole() {
        let child =
            r#"{"extends":"../configs/base.json","compilerOptions":{"paths":{"@c/*":["c/*"]}}}"#;
        let got = run(WEB, &[("configs/base.json", BASE_AB), (WEB, child)], &[]);
        assert_eq!(got, want(&[("@c/*", &["web/c/*"])]));
    }

    #[test]
    fn base_paths_without_base_url_join_to_the_base_dir() {
        let base = r#"{"compilerOptions":{"paths":{"*":["src/*"]}}}"#;
        let child = r#"{"extends":"../configs/base.json"}"#;
        let got = run(WEB, &[("configs/base.json", base), (WEB, child)], &[]);
        assert_eq!(got, want(&[("*", &["configs/src/*"])]));
    }

    #[test]
    fn base_url_is_inherited_and_resolved_against_its_writer() {
        let base = r#"{"compilerOptions":{"baseUrl":"src"}}"#;
        let child = r#"{"extends":"../configs/base.json","compilerOptions":{"paths":{"*":["*"]}}}"#;
        let got = run(WEB, &[("configs/base.json", base), (WEB, child)], &[]);
        assert_eq!(got, want(&[("*", &["configs/src/*"])]));
    }

    #[test]
    fn child_base_url_overrides_the_base_one() {
        let base = r#"{"compilerOptions":{"baseUrl":"src","paths":{"*":["x/*"]}}}"#;
        let child = r#"{"extends":"../configs/base.json","compilerOptions":{"baseUrl":"lib"}}"#;
        let got = run(WEB, &[("configs/base.json", base), (WEB, child)], &[]);
        assert_eq!(got, want(&[("*", &["web/lib/x/*"])]));
    }

    #[test]
    fn later_extends_entry_wins_and_earlier_base_url_survives() {
        let a = r#"{"compilerOptions":{"baseUrl":"src","paths":{"@a/*":["a/*"]}}}"#;
        let b = r#"{"compilerOptions":{"paths":{"@b/*":["b/*"]}}}"#;
        let child = r#"{"extends":["../a.json","../b.json"]}"#;
        let got = run(WEB, &[("a.json", a), ("b.json", b), (WEB, child)], &[]);
        assert_eq!(got, want(&[("@b/*", &["src/b/*"])]));
    }

    #[test]
    fn child_paths_without_any_base_url_join_to_the_child_dir() {
        let child = r#"{"compilerOptions":{"paths":{"@/*":["src/*"]}}}"#;
        let got = run(WEB, &[(WEB, child)], &[]);
        assert_eq!(got, want(&[("@/*", &["web/src/*"])]));
    }

    #[test]
    fn extends_cycle_terminates_with_what_the_chain_defines() {
        let a = r#"{"extends":"./b.json","compilerOptions":{"paths":{"x/*":["x/*"]}}}"#;
        let b = r#"{"extends":"./a.json"}"#;
        let got = run("a.json", &[("a.json", a), ("b.json", b)], &[]);
        assert_eq!(got, want(&[("x/*", &["x/*"])]));
    }

    #[test]
    fn missing_base_file_is_skipped_and_own_paths_stay() {
        let child = r#"{"extends":"./nope.json","compilerOptions":{"paths":{"@/*":["src/*"]}}}"#;
        let got = run("tsconfig.json", &[("tsconfig.json", child)], &[]);
        assert_eq!(got, want(&[("@/*", &["src/*"])]));
    }

    #[test]
    fn extends_without_json_suffix_resolves() {
        let base = r#"{"compilerOptions":{"paths":{"*":["s/*"]}}}"#;
        let child = r#"{"extends":"./base"}"#;
        let got = run(WEB, &[("web/base.json", base), (WEB, child)], &[]);
        assert_eq!(got, want(&[("*", &["web/s/*"])]));
        let child = r#"{"extends":"../tsconfig.base"}"#;
        let got = run(WEB, &[("tsconfig.base.json", base), (WEB, child)], &[]);
        assert_eq!(got, want(&[("*", &["s/*"])]));
    }

    #[test]
    fn long_chain_terminates_and_nearest_definer_within_the_cap_wins() {
        let mut texts: Vec<(String, String)> = Vec::new();
        for i in 0..30 {
            let mut parts: Vec<String> = Vec::new();
            if i < 29 {
                parts.push(format!(r#""extends":"./c{}.json""#, i + 1));
            }
            match i {
                5 => parts.push(r#""compilerOptions":{"paths":{"p/*":["p/*"]}}"#.into()),
                20 => parts.push(r#""compilerOptions":{"paths":{"q/*":["q/*"]}}"#.into()),
                _ => {}
            }
            texts.push((format!("c{i}.json"), format!("{{{}}}", parts.join(","))));
        }
        let files: Vec<(&str, &str)> = texts
            .iter()
            .map(|(p, t)| (p.as_str(), t.as_str()))
            .collect();
        let got = run("c0.json", &files, &[]);
        assert_eq!(got, want(&[("p/*", &["p/*"])]));
    }

    #[test]
    fn workspace_package_extends_resolve_through_package_dir() {
        let pkgs = [("@acme/tsconfig", "packages/tsconfig")];
        let base = r#"{"compilerOptions":{"paths":{"*":["src/*"]}}}"#;
        let child = r#"{"extends":"@acme/tsconfig"}"#;
        let got = run(
            WEB,
            &[("packages/tsconfig/tsconfig.json", base), (WEB, child)],
            &pkgs,
        );
        assert_eq!(got, want(&[("*", &["packages/tsconfig/src/*"])]));
        let child = r#"{"extends":"@acme/tsconfig/base.json"}"#;
        let got = run(
            WEB,
            &[("packages/tsconfig/base.json", base), (WEB, child)],
            &pkgs,
        );
        assert_eq!(got, want(&[("*", &["packages/tsconfig/src/*"])]));
        let child = r#"{"extends":"@tsconfig/node18","compilerOptions":{"paths":{"@/*":["s/*"]}}}"#;
        let got = run(WEB, &[(WEB, child)], &pkgs);
        assert_eq!(got, want(&[("@/*", &["web/s/*"])]));
    }

    #[test]
    fn nested_paths_key_in_a_base_does_not_count() {
        let base = r#"{"other":{"paths":{"x":["y"]}}}"#;
        let child = r#"{"extends":"./base.json"}"#;
        let got = run(
            "tsconfig.json",
            &[("base.json", base), ("tsconfig.json", child)],
            &[],
        );
        assert_eq!(got, want(&[]));
    }
}
