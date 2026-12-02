// dead code findings in the problems report map 1:1 from Agent::dead_code.
#[path = "common/dead.rs"]
mod dead;
#[path = "common/problems.rs"]
mod probs;

use dead::DeadProj;
use probs::{all, prob};

fn project() -> DeadProj {
    DeadProj::new(&[
        (
            "app.py",
            "def dead_top():\n    inner()\n\ndef inner():\n    pass\n\ndef live():\n    pass\n\nif __name__ == \"__main__\":\n    live()\n",
        ),
        ("orphan.py", "def stray():\n    pass\n"),
    ])
}

#[test]
fn dead_findings_map_one_to_one_with_fix_and_evidence() {
    let p = project();
    let got: Vec<_> = all(&p, None)
        .into_iter()
        .filter(|f| f.kind.starts_with("dead_"))
        .collect();
    let shape: Vec<_> = got
        .iter()
        .map(|f| {
            (
                f.path.as_str(),
                f.line,
                f.kind,
                f.fix.as_str(),
                f.evidence.as_str(),
            )
        })
        .collect();
    assert_eq!(
        shape,
        vec![
            ("app.py", 1, "dead_def", "remove", "app.py:1"),
            (
                "app.py",
                4,
                "dead_def",
                "remove after checking the maybe-use at app.py:2",
                "app.py:2"
            ),
            ("orphan.py", 1, "dead_def", "remove", "orphan.py:1"),
            ("orphan.py", 1, "dead_file", "remove", "orphan.py:1"),
        ]
    );
    // messages say what is dead and the confidence
    assert!(got[0].message.contains("dead_top") && got[0].message.contains("exact"));
    assert!(got[1].message.contains("inner") && got[1].message.contains("possible"));
    assert!(got[2].message.contains("stray") && got[2].message.contains("exact"));
    assert!(got[3].message.contains("unreferenced file") && got[3].message.contains("orphan.py"));
}

#[test]
fn problem_count_equals_dead_code_count_when_nothing_else_fires() {
    let p = project();
    assert!(!p.raw(None).is_empty());
    assert_eq!(all(&p, None).len(), p.raw(None).len());
}

#[test]
fn exact_unused_def_has_the_plain_remove_fix() {
    let p = DeadProj::new(&[(
        "app.py",
        "def live():\n    pass\n\ndef unused():\n    pass\n\nif __name__ == \"__main__\":\n    live()\n",
    )]);
    let got = all(&p, None);
    assert_eq!(got.len(), 1);
    let want = prob(
        "app.py",
        4,
        "dead_def",
        &got[0].message,
        "remove",
        "app.py:4",
    );
    assert_eq!(got[0], want);
    assert!(got[0].message.contains("unused") && got[0].message.contains("exact"));
}
