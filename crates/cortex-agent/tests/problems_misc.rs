// problems report as a whole: order, repeatability, root filter, clean project.
#[path = "common/dead.rs"]
mod dead;
#[path = "common/problems.rs"]
mod probs;

use dead::DeadProj;
use probs::{all, padded};

fn messy() -> DeadProj {
    DeadProj::new(&[
        (
            "a/x.ts",
            "import { y } from \"./y\";\nexport const x = () => y();\n",
        ),
        (
            "a/y.ts",
            "import { x } from \"./x\";\nexport const y = () => x();\n",
        ),
        ("b/huge.py", &padded("def f():\n    pass\n", "# pad", 520)),
        (
            "b/late.py",
            "def late():\n    pass\n\ndef early():\n    pass\n",
        ),
        ("app.py", "if __name__ == \"__main__\":\n    pass\n"),
    ])
}

#[test]
fn findings_are_sorted_and_repeatable() {
    let p = messy();
    let first = all(&p, None);
    let kinds: std::collections::BTreeSet<_> = first.iter().map(|f| f.kind).collect();
    assert!(kinds.contains("cycle") && kinds.contains("oversized") && kinds.contains("dead_def"));
    let mut sorted = first.clone();
    sorted.sort_by(|a, b| {
        (&a.path, a.line, a.kind, &a.message).cmp(&(&b.path, b.line, b.kind, &b.message))
    });
    assert_eq!(first, sorted);
    assert_eq!(all(&p, None), first);
}

#[test]
fn root_filter_keeps_only_problems_under_it() {
    let p = messy();
    let under_a = all(&p, Some("a"));
    assert!(under_a.iter().all(|f| f.path.starts_with("a/")));
    assert!(under_a.iter().any(|f| f.kind == "cycle"));
    let under_b = all(&p, Some("b"));
    assert!(under_b.iter().all(|f| f.path.starts_with("b/")));
    assert!(under_b.iter().any(|f| f.kind == "oversized"));
    assert!(under_b.iter().all(|f| f.kind != "cycle"));
    let whole: Vec<_> = all(&p, None)
        .into_iter()
        .filter(|f| f.path.starts_with("b/"))
        .collect();
    assert_eq!(under_b, whole);
}

#[test]
fn clean_project_has_no_problems() {
    let p = DeadProj::new(&[
        (
            "app.py",
            "from lib import run\n\ndef main():\n    run()\n\nif __name__ == \"__main__\":\n    main()\n",
        ),
        ("lib.py", "def run():\n    pass\n"),
    ]);
    assert_eq!(p.raw(None), vec![], "fixture must have no dead code");
    assert_eq!(all(&p, None), vec![]);
}
