//! A lightweight project model: deriving a file's module path from its
//! filesystem path, and resolving a qualified import prefix against it. Follows
//! the common Rust conventions; the flat-file case degrades to a single segment
//! so a bare `a.rs` behaves as module `a`. Python and TypeScript layer their own
//! import grammars (dotted/relative packages, relative specifiers) on the same
//! module-path model via `resolve_import`.

use crate::lang::Lang;

/// A file's module path: `src/foo/bar.rs` -> `["foo","bar"]`, `src/lib.rs` -> `[]`
/// (the crate root), a flat `a.rs` -> `["a"]`. Entry files (`lib`/`main`/`mod`/
/// `index`/`__init__`) collapse to their enclosing directory.
pub fn module_path(path: &str) -> Vec<String> {
    let rel = path.rsplit_once("src/").map(|(_, r)| r).unwrap_or(path);
    let rel = rel.trim_start_matches("./");
    let mut segs: Vec<String> = rel.split('/').map(str::to_string).collect();
    let rust = path.ends_with(".rs");
    let python = path.ends_with(".py");
    if let Some(last) = segs.last_mut() {
        if let Some((stem, _)) = last.rsplit_once('.') {
            *last = stem.to_string();
        }
    }
    // rust has no index/__init__ entry files: src/index.rs is module `index`
    let entry = |l: &String| match l.as_str() {
        // python has no crate roots: lib.py and main.py are plain modules
        "lib" | "main" | "mod" => !python,
        "index" | "__init__" => !rust,
        _ => false,
    };
    if segs.last().is_some_and(entry) {
        segs.pop();
    }
    segs
}

/// The module path of the directory a file lives in: `src/foo/bar.rs` ->
/// `["foo"]`, `pkg/__init__.py` -> `["pkg"]`, a flat `a.ts` -> `[]`. Unlike
/// `module_path` this always drops the final path component (the filename), so
/// it is the base for Python/TS relative imports even when the file is a package
/// entry (`__init__`/`index`).
pub fn dir_path(path: &str) -> Vec<String> {
    let rel = path.rsplit_once("src/").map(|(_, r)| r).unwrap_or(path);
    let rel = rel.trim_start_matches("./");
    let mut segs: Vec<String> = rel.split('/').map(str::to_string).collect();
    segs.pop(); // drop the filename component
    segs
}

/// Normalized parent-directory key for a file path, used to group Go files into
/// a package. Backslashes become `/`, empty and `.` segments are dropped, and the
/// filename is removed, so `./a/x.go`, `a/x.go` and `a\\x.go` all give `a`.
pub fn raw_dir_key(path: &str) -> String {
    let full = raw_path_key(path);
    full.rsplit_once('/')
        .map(|(dir, _)| dir.to_string())
        .unwrap_or_default()
}

/// A file's path normalized the same way: forward slashes, no empty or `.`
/// segments, `..` folded into its parent. Keys a file for `#[path]` lookup.
pub fn raw_path_key(path: &str) -> String {
    let norm = path.replace('\\', "/");
    let mut segs: Vec<&str> = Vec::new();
    for s in norm.split('/') {
        match s {
            "" | "." => {}
            ".." => {
                segs.pop();
            }
            _ => segs.push(s),
        }
    }
    segs.join("/")
}

/// The module path a go.mod declares: its `module` line, unquoted, with
/// `//` comments dropped. `None` when there is no such line.
pub fn go_mod_module(text: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let line = line.split("//").next().unwrap_or("").trim();
        let rest = line.strip_prefix("module")?;
        // `modulefoo` is not a directive: it needs whitespace or a quote after
        if !rest.starts_with(|c: char| c.is_whitespace() || c == '"' || c == '`') {
            return None;
        }
        let path = rest.trim().trim_matches(|c| c == '"' || c == '`');
        (!path.is_empty()).then(|| path.to_string())
    })
}

/// Resolve an import to a target module path, dispatching on language. Rust uses
/// `::` paths (`crate`/`super`/`self`); Python uses dotted and dot-relative
/// packages; TypeScript uses relative specifiers. Languages without a module
/// model return `None`, leaving resolution on its permissive fallback.
pub fn resolve_import(
    current_module: &[String],
    current_dir: &[String],
    prefix: &str,
    lang: Lang,
) -> Option<Vec<String>> {
    match lang {
        Lang::Rust => resolve_prefix(current_module, prefix),
        Lang::Python => resolve_python(current_dir, prefix),
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => resolve_ts(current_dir, prefix),
        _ => None,
    }
}

/// Whether a JS/TS import specifier names an npm package (`react`,
/// `@scope/pkg`) rather than a relative path or a path alias (`@/`, `~/`, `#`).
pub fn is_bare_package_specifier(spec: &str) -> bool {
    !spec.is_empty() && !spec.starts_with(['.', '/', '~', '#']) && !spec.starts_with("@/")
}

/// Python: `from foo.bar import x` is absolute (`["foo","bar"]`); a leading-dot
/// import is relative to the file's package (`current_dir`), one dot for the
/// package itself and each further dot climbing a parent. `None` above the root.
fn resolve_python(current_dir: &[String], prefix: &str) -> Option<Vec<String>> {
    let dots = prefix.chars().take_while(|c| *c == '.').count();
    let rest = &prefix[dots..];
    let rest_segs: Vec<String> = if rest.is_empty() {
        vec![]
    } else {
        rest.split('.').map(str::to_string).collect()
    };
    if dots == 0 {
        return Some(rest_segs);
    }
    let mut base = current_dir.to_vec();
    for _ in 0..(dots - 1) {
        base.pop()?;
    }
    base.extend(rest_segs);
    Some(base)
}

/// TypeScript: a relative specifier (`./foo`, `../a/b`) resolves against the
/// file's directory, `.` staying put and `..` climbing; a file extension on the
/// last segment is dropped. Bare specifiers (node_modules) are not local files,
/// so they return `None`.
fn resolve_ts(current_dir: &[String], prefix: &str) -> Option<Vec<String>> {
    if !prefix.starts_with('.') {
        return None;
    }
    let mut base = current_dir.to_vec();
    for seg in prefix.split('/') {
        match seg {
            "." | "" => {}
            ".." => {
                base.pop()?;
            }
            s => {
                let stem = s.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(s);
                base.push(stem.to_string());
            }
        }
    }
    // `./core/index.js` names the same module as `./core`: an index file's
    // module path is its directory (see module_path)
    if prefix
        .rsplit('/')
        .next()
        .is_some_and(|l| l.split('.').next() == Some("index"))
        && base.last().map(String::as_str) == Some("index")
    {
        base.pop();
    }
    Some(base)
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
    #[test]
    fn raw_dir_key_normalizes() {
        use super::raw_dir_key as k;
        assert_eq!(k("./a/x.go"), "a");
        assert_eq!(k("a/./y.go"), "a");
        assert_eq!(k("a\\x.go"), "a");
        assert_eq!(k("./x.go"), "");
        assert_eq!(k("x.go"), "");
        assert_eq!(k("a/b/x.go"), "a/b");
    }

    #[test]
    fn bare_package_specifiers() {
        use super::is_bare_package_specifier as b;
        assert!(b("react") && b("@testing-library/react") && b("some-pkg"));
        for s in ["", ".", "./x", "../x", "/x", "@/x", "~/x", "#x"] {
            assert!(!b(s), "{s}");
        }
    }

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
        // only lib/main/mod are entry files in rust; index.rs is module `index`
        assert_eq!(mp("src/index.rs"), ["index"]);
        assert_eq!(mp("src/index/rust_mods.rs"), ["index", "rust_mods"]);
        assert!(mp("src/web/index.ts").eq(&["web"]));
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

    #[test]
    fn derives_directory_paths() {
        assert!(dir_path("a.ts").is_empty());
        assert!(dir_path("src/app.ts").is_empty());
        assert_eq!(dir_path("src/sub/bar.ts"), ["sub"]);
        assert_eq!(dir_path("pkg/foo.py"), ["pkg"]);
        // an entry file's directory is the package itself, not its parent.
        assert_eq!(dir_path("pkg/__init__.py"), ["pkg"]);
    }

    #[test]
    fn resolves_python_imports() {
        // absolute: from foo.bar import x
        assert_eq!(
            resolve_import(&[], &[], "foo.bar", Lang::Python).unwrap(),
            ["foo", "bar"]
        );
        // relative one dot: current package.
        assert_eq!(
            resolve_import(&[], &["pkg".into()], ".foo", Lang::Python).unwrap(),
            ["pkg", "foo"]
        );
        // bare `from . import x` -> the package itself.
        assert_eq!(
            resolve_import(&[], &["pkg".into()], ".", Lang::Python).unwrap(),
            ["pkg"]
        );
        // parent-relative climbs: from ..a import x in package a/b.
        assert_eq!(
            resolve_import(&[], &["a".into(), "b".into()], "..a", Lang::Python).unwrap(),
            ["a", "a"]
        );
    }

    #[test]
    fn resolves_ts_imports() {
        assert_eq!(
            resolve_import(&[], &[], "./foo", Lang::TypeScript).unwrap(),
            ["foo"]
        );
        assert_eq!(
            resolve_import(&[], &["lib".into(), "sub".into()], "../a", Lang::TypeScript).unwrap(),
            ["lib", "a"]
        );
        // a trailing extension on the specifier is dropped.
        assert_eq!(
            resolve_import(&[], &[], "./foo.js", Lang::TypeScript).unwrap(),
            ["foo"]
        );
        // bare (node_modules) specifiers are not local files.
        assert!(resolve_import(&[], &[], "react", Lang::TypeScript).is_none());
    }
}
