//! A lightweight project model: deriving a file's module path from its
//! filesystem path, and resolving a qualified import prefix against it. Follows
//! the common Rust conventions; the flat-file case degrades to a single segment
//! so a bare `a.rs` behaves as module `a`.

/// A file's module path: `src/foo/bar.rs` -> `["foo","bar"]`, `src/lib.rs` -> `[]`
/// (the crate root), a flat `a.rs` -> `["a"]`. Entry files (`lib`/`main`/`mod`/
/// `index`/`__init__`) collapse to their enclosing directory.
pub fn module_path(path: &str) -> Vec<String> {
    let rel = path.rsplit_once("src/").map(|(_, r)| r).unwrap_or(path);
    let rel = rel.trim_start_matches("./");
    let mut segs: Vec<String> = rel.split('/').map(str::to_string).collect();
    if let Some(last) = segs.last_mut() {
        if let Some((stem, _)) = last.rsplit_once('.') {
            *last = stem.to_string();
        }
    }
    if segs
        .last()
        .is_some_and(|l| matches!(l.as_str(), "lib" | "main" | "mod" | "index" | "__init__"))
    {
        segs.pop();
    }
    segs
}

/// Resolve an import prefix (`crate::foo`, `super`, `a::b`, …) relative to the
/// referencing file's module path, into the target module path. `None` when a
/// `super` chain walks above the crate root.
pub fn resolve_prefix(current: &[String], prefix: &str) -> Option<Vec<String>> {
    let segs: Vec<&str> = prefix.split("::").collect();
    match segs.first().copied()? {
        "crate" => Some(segs[1..].iter().map(|s| s.to_string()).collect()),
        "self" => {
            let mut m = current.to_vec();
            m.extend(segs[1..].iter().map(|s| s.to_string()));
            Some(m)
        }
        "super" => {
            let mut m = current.to_vec();
            let mut i = 0;
            while segs.get(i) == Some(&"super") {
                m.pop()?;
                i += 1;
            }
            m.extend(segs[i..].iter().map(|s| s.to_string()));
            Some(m)
        }
        _ => Some(segs.iter().map(|s| s.to_string()).collect()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mp(p: &str) -> Vec<String> {
        module_path(p)
    }

    #[test]
    fn derives_module_paths() {
        assert_eq!(mp("a.rs"), ["a"]);
        assert_eq!(mp("src/foo.rs"), ["foo"]);
        assert_eq!(mp("src/foo/bar.rs"), ["foo", "bar"]);
        assert_eq!(mp("src/foo/mod.rs"), ["foo"]);
        assert!(mp("src/lib.rs").is_empty());
        assert!(mp("crates/x/src/main.rs").is_empty());
        assert_eq!(mp("pkg/__init__.py"), ["pkg"]);
    }

    #[test]
    fn resolves_prefixes() {
        assert_eq!(resolve_prefix(&[], "crate::foo").unwrap(), ["foo"]);
        assert!(resolve_prefix(&[], "crate").unwrap().is_empty());
        assert_eq!(
            resolve_prefix(&["app".into(), "sub".into()], "super").unwrap(),
            ["app"]
        );
        assert_eq!(
            resolve_prefix(&["a".into()], "self::x").unwrap(),
            ["a", "x"]
        );
        assert_eq!(resolve_prefix(&["a".into()], "b::c").unwrap(), ["b", "c"]);
        // `super` above the root has no answer.
        assert!(resolve_prefix(&[], "super").is_none());
    }
}
