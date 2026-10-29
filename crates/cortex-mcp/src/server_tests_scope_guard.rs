// guard tests: with no path and no limit, overview, outline and diagnostics
// output is exactly the first 200 lines of the unlimited output plus the
// truncation line, in the same order. reuses the helpers from scope tests.
use super::scope_tests::{body, load, run};
use super::*;

const TOOLS: [&str; 3] = ["overview", "outline", "diagnostics"];
const UNLIMITED: i64 = 1_000_000;

// n files, each with several defs and unresolved calls, spread over dirs
fn files(n: usize) -> Vec<(String, String)> {
    (0..n)
        .map(|i| {
            let text = format!(
                "{}fn extra_{i}() {{ gone_{i}(); }}\nstruct S{i};\n",
                body(&format!("n{i}"))
            );
            (format!("src/g{}/f{i}.rs", i % 7), text)
        })
        .collect()
}

// one def and one unresolved call per file: the finest-grained fixture, so
// exact line counts at the 200 boundary are reachable
fn lean(n: usize) -> Vec<(String, String)> {
    (0..n)
        .map(|i| (format!("src/g{}/f{i}.rs", i % 7), body(&format!("n{i}"))))
        .collect()
}

fn total(tag: &str, tool: &str, n: usize) -> usize {
    let (mut s, _) = load(tag, &lean(n));
    run(&mut s, tool, json!({ "limit": UNLIMITED }))
        .unwrap()
        .lines()
        .count()
}

// fixture whose `tool` output is exactly `target` lines: lean files give
// `slope` lines each, single-line pad files (an unused def, no calls) fill the rest
fn exact(tool: &str, target: usize) -> Vec<(String, String)> {
    let t10 = total(&format!("cf10-{tool}-{target}"), tool, 10);
    let t20 = total(&format!("cf20-{tool}-{target}"), tool, 20);
    let slope = (t20 - t10) / 10;
    assert!(
        slope > 0 && (t20 - t10).is_multiple_of(10),
        "{tool}: not linear"
    );
    let konst = t10 - slope * 10;
    let body_lines = target - konst;
    let mut f = lean(body_lines / slope);
    for i in 0..body_lines % slope {
        f.push((format!("pad{i}.rs"), format!("fn pad_{i}() {{}}\n")));
    }
    f
}

fn expect_default(full: &str) -> String {
    let total = full.lines().count();
    let head: Vec<&str> = full.lines().take(200).collect();
    format!(
        "{}\n{} more lines, narrow with path=...",
        head.join("\n"),
        total - 200
    )
}

#[test]
fn default_is_first_200_lines_of_full_plus_note_byte_for_byte() {
    let (mut server, _) = load("g-big", &files(320));
    for tool in TOOLS {
        let full = run(&mut server, tool, json!({ "limit": UNLIMITED })).unwrap();
        assert!(full.lines().count() > 250, "{tool}: fixture too small");
        let got = run(&mut server, tool, json!({})).unwrap();
        assert_eq!(got, expect_default(&full), "{tool}");
    }
}

#[test]
fn exactly_200_lines_has_no_truncation_line() {
    for tool in TOOLS {
        let fx = exact(tool, 200);
        let (mut server, _) = load(&format!("g-200-{tool}"), &fx);
        let full = run(&mut server, tool, json!({ "limit": UNLIMITED })).unwrap();
        assert_eq!(full.lines().count(), 200, "{tool}");
        let got = run(&mut server, tool, json!({})).unwrap();
        assert_eq!(got, full, "{tool}");
        assert!(!got.contains("more lines"), "{tool}");
    }
}

#[test]
fn exactly_201_lines_keeps_200_plus_one_more_note() {
    for tool in TOOLS {
        let fx = exact(tool, 201);
        let (mut server, _) = load(&format!("g-201-{tool}"), &fx);
        let full = run(&mut server, tool, json!({ "limit": UNLIMITED })).unwrap();
        assert_eq!(full.lines().count(), 201, "{tool}");
        let got = run(&mut server, tool, json!({})).unwrap();
        assert!(
            got.ends_with("\n1 more lines, narrow with path=..."),
            "{tool}"
        );
        assert_eq!(got, expect_default(&full), "{tool}");
    }
}

#[test]
fn default_calls_are_stable_on_one_server() {
    let (mut server, _) = load("g-stable", &files(320));
    for tool in TOOLS {
        let a = run(&mut server, tool, json!({})).unwrap();
        let b = run(&mut server, tool, json!({})).unwrap();
        assert_eq!(a, b, "{tool}");
        let fa = run(&mut server, tool, json!({ "limit": UNLIMITED })).unwrap();
        let fb = run(&mut server, tool, json!({ "limit": UNLIMITED })).unwrap();
        assert_eq!(fa, fb, "{tool}");
    }
}

// compares fresh instances as sorted line sets and, separately, as sequences,
// so an engine ordering difference shows up as a distinct failure message
#[test]
fn fresh_servers_agree_on_unlimited_output() {
    let fx = files(320);
    let (mut s1, r1) = load("g-fresh1", &fx);
    let (mut s2, r2) = load("g-fresh2", &fx);
    for tool in TOOLS {
        let a = run(&mut s1, tool, json!({ "limit": UNLIMITED })).unwrap();
        let b = run(&mut s2, tool, json!({ "limit": UNLIMITED })).unwrap();
        // roots differ per server, so strip them before comparing
        let (a, b) = (a.replace(&r1, ""), b.replace(&r2, ""));
        let mut sa: Vec<&str> = a.lines().collect();
        let mut sb: Vec<&str> = b.lines().collect();
        let same_seq = sa == sb;
        sa.sort_unstable();
        sb.sort_unstable();
        assert_eq!(sa, sb, "{tool}: different content between fresh servers");
        assert!(same_seq, "{tool}: same lines but engine order varies");
    }
}
