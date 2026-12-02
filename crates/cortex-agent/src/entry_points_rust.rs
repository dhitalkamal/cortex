//! Rust entry points: `fn main` of cargo bin targets, `#[tokio::main]`
//! functions, and `#[test]` functions.

use crate::entry_points::Ctx;
use crate::entry_points_scan::{def_name, next_def};

const MAIN_ATTRS: [&str; 2] = ["#[tokio::main", "#[async_std::main"];
const TEST_ATTRS: [&str; 3] = ["#[test]", "#[tokio::test", "#[async_std::test"];

type Found = (String, usize, &'static str, String, String);

pub(crate) fn detect(ctx: &mut Ctx) {
    let mut found: Vec<Found> = Vec::new();
    for f in ctx.files.iter().filter(|f| f.path.ends_with(".rs")) {
        let lines: Vec<&str> = f.text.lines().collect();
        let bin = ctx.manifests.is_cargo_bin(&f.path);
        for (i, l) in lines.iter().enumerate() {
            if bin && !l.starts_with(' ') && def_name(l, "fn").as_deref() == Some("main") {
                let why = "fn main of a cargo bin target (Cargo.toml)".to_string();
                found.push((f.path.clone(), i + 1, "main", "main".to_string(), why));
            }
            if let Some(hit) = attributed(&lines, i) {
                found.push((f.path.clone(), hit.0, hit.1, hit.2, hit.3));
            }
        }
    }
    for (p, line, kind, name, why) in found {
        ctx.add(&p, line, kind, &name, why);
    }
}

// a main or test attribute on line i and the fn it applies to
fn attributed(lines: &[&str], i: usize) -> Option<(usize, &'static str, String, String)> {
    let t = lines[i].trim();
    let attr = |set: &[&'static str]| set.iter().find(|a| t.starts_with(**a)).copied();
    let (kind, tag) = match (attr(&MAIN_ATTRS), attr(&TEST_ATTRS)) {
        (Some(a), _) => ("main", a),
        (_, Some(a)) => ("test", a),
        _ => return None,
    };
    let (j, name) = next_def(lines, i + 1, &["fn"], |s| {
        s.starts_with("#[") || s.starts_with("//")
    })?;
    let tag = if tag.ends_with(']') {
        tag.to_string()
    } else {
        format!("{tag}]")
    };
    Some((j + 1, kind, name, format!("{tag} attribute")))
}
