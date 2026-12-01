//! ts/js entry points: package.json targets, next.js route files (pages/ and
//! app/), and test or spec files. File-level entries sit on line 1.

use crate::entry_points::Ctx;
use crate::entry_points_scan::file_name;

const EXTS: [&str; 4] = [".ts", ".tsx", ".js", ".jsx"];
const APP_FILES: [&str; 8] = [
    "page",
    "layout",
    "route",
    "loading",
    "error",
    "not-found",
    "template",
    "default",
];
const ROUTE_DIRS: [&str; 4] = ["pages/", "src/pages/", "app/", "src/app/"];

pub(crate) fn detect(ctx: &mut Ctx) {
    let mut found: Vec<(String, &'static str, String, String)> = ctx.manifests.package_targets();
    let bases: Vec<&str> = ctx
        .roots
        .iter()
        .chain(ctx.manifests.package.iter().map(|(d, _)| d))
        .map(String::as_str)
        .collect();
    for f in &ctx.files {
        let Some(stem) = EXTS.iter().find_map(|e| file_name(&f.path).strip_suffix(e)) else {
            continue;
        };
        if stem.ends_with(".test") || stem.ends_with(".spec") {
            let why = "test or spec file name".to_string();
            found.push((f.path.clone(), "test", stem.to_string(), why));
        } else if let Some(why) = route_reason(&bases, &f.path, stem) {
            found.push((f.path.clone(), "route", stem.to_string(), why));
        }
    }
    for (p, kind, name, why) in found {
        ctx.add(&p, 1, kind, &name, why);
    }
}

// why the file is a next.js route, when it sits in a pages/ or app/ dir of a
// root or package. Every base is tried: a monorepo root also prefixes the
// package paths, so the first prefix match may not be the route base.
fn route_reason(bases: &[&str], path: &str, stem: &str) -> Option<String> {
    bases.iter().find_map(|b| {
        let rel = path.strip_prefix(b)?.strip_prefix('/')?;
        let dir = ROUTE_DIRS.iter().find(|d| rel.starts_with(**d))?;
        let ok = if dir.ends_with("pages/") {
            !stem.starts_with('_')
        } else {
            APP_FILES.contains(&stem)
        };
        ok.then(|| format!("next.js route file under {}", dir.trim_end_matches('/')))
    })
}
