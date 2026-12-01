//! Maps package.json targets that point at build output (dist/, lib/,
//! build/) back to the source files they are built from, since the build
//! output is usually not on disk when the project is analyzed.

use std::path::Path;

const BUILD_DIRS: [&str; 3] = ["dist", "lib", "build"];
// sub-folders builds add under the output dir (dist/cjs/, dist/types/)
const VARIANT_DIRS: [&str; 6] = ["cjs", "esm", "es", "umd", "mjs", "types"];
const SOURCE_EXTS: [&str; 4] = ["ts", "tsx", "js", "jsx"];
// longest first so `.d.ts` is not read as `.ts`
const TARGET_EXTS: [&str; 6] = [".d.ts", ".d.cts", ".d.mts", ".js", ".cjs", ".mjs"];

/// Source files (full paths under `dir`) a package.json target stands for.
/// `rel` has no leading `./`. Empty when nothing on disk matches.
pub(crate) fn sources_for(dir: &str, rel: &str) -> Vec<String> {
    match rel.split_once('*') {
        Some((prefix, _)) => wildcard_sources(dir, prefix),
        None => file_source(dir, rel).into_iter().collect(),
    }
}

// the part of a build-output path below its build dir ("cjs/index.js" for
// "dist/cjs/index.js"), plus the same with a cjs/types style folder removed
fn build_relatives(rel: &str) -> Vec<String> {
    let Some((first, rest)) = rel.split_once('/') else {
        return Vec::new();
    };
    if !BUILD_DIRS.contains(&first) {
        return Vec::new();
    }
    let mut out = vec![rest.to_string()];
    if let Some((v, tail)) = rest.split_once('/') {
        if VARIANT_DIRS.contains(&v) {
            out.push(tail.to_string());
        }
    }
    out
}

fn file_source(dir: &str, rel: &str) -> Option<String> {
    let ext = TARGET_EXTS.iter().find(|e| rel.ends_with(**e))?;
    for r in build_relatives(rel) {
        let Some(stem) = r.strip_suffix(ext) else {
            continue;
        };
        for se in SOURCE_EXTS {
            let path = format!("{dir}/src/{stem}.{se}");
            if Path::new(&path).is_file() {
                return Some(path);
            }
        }
    }
    None
}

// every source file under the directory a wildcard prefix names: src/<x>
// for a build-output prefix, the prefix itself otherwise
fn wildcard_sources(dir: &str, prefix: &str) -> Vec<String> {
    let prefix = prefix.trim_end_matches(|c: char| c != '/');
    let rels = build_relatives(prefix);
    let roots: Vec<String> = if rels.is_empty() {
        vec![format!("{dir}/{prefix}")]
    } else {
        rels.iter().map(|r| format!("{dir}/src/{r}")).collect()
    };
    let mut out = Vec::new();
    for root in roots {
        collect(Path::new(root.trim_end_matches('/')), &mut out);
    }
    out.sort();
    out.dedup();
    out
}

fn collect(dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, out);
            continue;
        }
        let is_source = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| SOURCE_EXTS.contains(&e));
        let name = path.to_string_lossy();
        if is_source && !name.ends_with(".d.ts") {
            out.push(name.into_owned());
        }
    }
}
