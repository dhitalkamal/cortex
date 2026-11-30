//! Go entry points: `func main` of package main, `init` funcs, and `Test`
//! funcs of _test.go files.

use crate::entry_points::Ctx;

type Found = (String, usize, &'static str, String, &'static str);

pub(crate) fn detect(ctx: &mut Ctx) {
    let mut found: Vec<Found> = Vec::new();
    for f in ctx.files.iter().filter(|f| f.path.ends_with(".go")) {
        let is_test_file = f.path.ends_with("_test.go");
        let is_main_pkg = f
            .text
            .lines()
            .find_map(|l| l.strip_prefix("package "))
            .is_some_and(|p| p.split_whitespace().next() == Some("main"));
        for (i, l) in f.text.lines().enumerate() {
            let Some((name, args)) = l.strip_prefix("func ").and_then(|r| r.split_once('(')) else {
                continue;
            };
            let name = name.trim().to_string();
            let line = i + 1;
            let (kind, why) = if name == "main" && is_main_pkg && !is_test_file {
                ("main", "func main of package main")
            } else if name == "init" {
                ("framework", "func init runs on package load")
            } else if is_test_file && is_test_name(&name) && args.contains("testing.T") {
                ("test", "Test func in a _test.go file")
            } else {
                continue;
            };
            found.push((f.path.clone(), line, kind, name, why));
        }
    }
    for (p, line, kind, name, why) in found {
        ctx.add(&p, line, kind, &name, why.to_string());
    }
}

// Test followed by nothing or a non-lowercase char, as `go test` requires
fn is_test_name(name: &str) -> bool {
    name.strip_prefix("Test")
        .is_some_and(|r| !r.starts_with(|c: char| c.is_lowercase()))
}
