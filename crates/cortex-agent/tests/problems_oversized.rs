// oversized files: more than 500 lines; exactly 500 is fine.
#[path = "common/dead.rs"]
mod dead;
#[path = "common/problems.rs"]
mod probs;

use cortex_agent::Problem;
use dead::DeadProj;
use probs::{of_kind, padded, prob};

fn big(path: &str, lines: usize) -> Problem {
    prob(
        path,
        501,
        "oversized",
        &format!("{lines} lines (limit 500)"),
        "split by responsibility into modules under 300 lines",
        &format!("{path}:501"),
    )
}

#[test]
fn only_files_past_five_hundred_lines_are_reported() {
    let p = DeadProj::new(&[
        ("exact.ts", &padded("export const a = 1;\n", "// pad", 500)),
        ("over.py", &padded("def f():\n    pass\n", "# pad", 501)),
        ("huge.rs", &padded("pub fn g() {}\n", "// pad", 700)),
        ("small.ts", "export const s = 1;\n"),
    ]);
    assert_eq!(
        of_kind(&p, "oversized"),
        vec![big("huge.rs", 700), big("over.py", 501)]
    );
}

#[test]
fn five_hundred_lines_exactly_is_not_oversized() {
    let p = DeadProj::new(&[("exact.ts", &padded("export const a = 1;\n", "// pad", 500))]);
    assert_eq!(of_kind(&p, "oversized"), vec![]);
    assert!(p.agent.problems(None).iter().all(|f| f.kind != "oversized"));
}
