// MAP_REPORT dead code policy: the section lists exact findings only, ends
// with one "N possible not shown" line when there are possible findings, and
// the summary counts equal the listed exact findings.
#[path = "common/report.rs"]
mod report;

use report::{owned, section, summary_count, RepProj};

const PKG: &str = "{ \"name\": \"x\", \"main\": \"src/index.ts\" }\n";
const INDEX: &str =
    "import { live } from \"./live\";\n\nexport function api() {\n  return live();\n}\n";
// outer is exact dead, inner is only possibly dead (called by dead outer)
const LIVE: &str = "export function live() {\n  return 1;\n}\n\nfunction outer() {\n  return inner();\n}\n\nfunction inner() {\n  return 2;\n}\n";
const ORPHAN: &str = "function outer() {\n  return inner();\n}\n\nfunction inner() {\n  return 2;\n}\n\nfunction unused() {\n  return 3;\n}\n";

fn policy_project() -> RepProj {
    RepProj::new(&owned(&[
        ("package.json", PKG),
        ("src/index.ts", INDEX),
        ("src/live.ts", LIVE),
        ("src/orphan.ts", ORPHAN),
    ]))
}

#[test]
fn dead_section_lists_exact_findings_then_the_possible_count() {
    let text = policy_project().report();
    assert_eq!(
        section(&text, "## Dead code"),
        vec![
            "src/live.ts:5 def outer (exact)",
            "src/orphan.ts:1 def outer (exact)",
            "src/orphan.ts:1 file orphan.ts (exact)",
            "src/orphan.ts:9 def unused (exact)",
            "1 possible not shown",
        ],
        "{text}"
    );
}

#[test]
fn summary_dead_counts_equal_the_listed_exact_findings() {
    let text = policy_project().report();
    assert_eq!(summary_count(&text, "dead files"), 1, "{text}");
    assert_eq!(summary_count(&text, "dead defs"), 3, "{text}");
}

#[test]
fn no_possible_line_when_every_finding_is_exact() {
    let p = RepProj::new(&owned(&[
        ("package.json", PKG),
        ("src/index.ts", "export function api() {\n  return 1;\n}\n"),
        ("src/orphan.ts", "export const lonely = 1;\n"),
    ]));
    let text = p.report();
    let lines = section(&text, "## Dead code");
    assert!(!lines.is_empty(), "{text}");
    assert!(!lines.iter().any(|l| l.contains("possible")), "{lines:?}");
}

#[test]
fn a_capped_exact_list_still_ends_with_the_possible_line() {
    let mut files = owned(&[
        ("package.json", PKG),
        ("src/index.ts", INDEX),
        ("src/live.ts", LIVE),
    ]);
    for i in 0..3000 {
        files.push((
            format!("src/o{i}.ts"),
            format!("export const o{i} = {i};\n"),
        ));
    }
    let p = RepProj::new(&files);
    let text = p.report();
    let lines = section(&text, "## Dead code");
    let n = lines.len();
    assert_eq!(lines[n - 1], "1 possible not shown", "{text}");
    assert!(
        lines[n - 2].starts_with("... and ") && lines[n - 2].ends_with(" more"),
        "{}",
        lines[n - 2]
    );
    let exact = p
        .agent
        .dead_code(None)
        .iter()
        .filter(|d| d.confidence == "exact")
        .count();
    let more: usize = lines[n - 2]
        .strip_prefix("... and ")
        .and_then(|r| r.strip_suffix(" more"))
        .unwrap()
        .parse()
        .unwrap();
    assert_eq!(n - 2 + more, exact);
    assert_eq!(summary_count(&text, "dead files"), 3000);
}
