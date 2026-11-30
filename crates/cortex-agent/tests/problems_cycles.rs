// import cycles in the problems report: one shortest representative cycle per
// strongly connected component, found from its smallest file.
#[path = "common/dead.rs"]
mod dead;
#[path = "common/problems.rs"]
mod probs;

use dead::DeadProj;
use probs::{of_kind, prob};

const FIX_TAIL: &str = "by moving the shared code into a new module";

#[test]
fn two_file_cycle_reports_one_finding_naming_the_closing_edge() {
    let p = DeadProj::new(&[
        (
            "a.ts",
            "import { b } from \"./b\";\nexport const a = () => b();\n",
        ),
        (
            "b.ts",
            "import { a } from \"./a\";\nexport const b = () => a();\n",
        ),
    ]);
    assert_eq!(
        of_kind(&p, "cycle"),
        vec![prob(
            "a.ts",
            1,
            "cycle",
            "import cycle: a.ts -> b.ts -> a.ts",
            &format!("break the cycle at b.ts -> a.ts {FIX_TAIL}"),
            "b.ts:1",
        )]
    );
}

#[test]
fn three_file_cycle_starts_at_the_smallest_file_and_closes_with_the_last() {
    let p = DeadProj::new(&[
        (
            "a.ts",
            "// start\nimport { b } from \"./b\";\nexport const a = () => b();\n",
        ),
        (
            "b.ts",
            "import { c } from \"./c\";\nexport const b = () => c();\n",
        ),
        (
            "c.ts",
            "\nimport { a } from \"./a\";\nexport const c = () => a();\n",
        ),
    ]);
    assert_eq!(
        of_kind(&p, "cycle"),
        vec![prob(
            "a.ts",
            2,
            "cycle",
            "import cycle: a.ts -> b.ts -> c.ts -> a.ts",
            &format!("break the cycle at c.ts -> a.ts {FIX_TAIL}"),
            "c.ts:2",
        )]
    );
}

#[test]
fn python_cycle_is_found_too() {
    let p = DeadProj::new(&[
        ("a.py", "from b import fb\n\ndef fa():\n    fb()\n"),
        ("b.py", "from a import fa\n\ndef fb():\n    fa()\n"),
    ]);
    assert_eq!(
        of_kind(&p, "cycle"),
        vec![prob(
            "a.py",
            1,
            "cycle",
            "import cycle: a.py -> b.py -> a.py",
            &format!("break the cycle at b.py -> a.py {FIX_TAIL}"),
            "b.py:1",
        )]
    );
}

#[test]
fn two_independent_cycles_give_two_findings() {
    let p = DeadProj::new(&[
        (
            "a.ts",
            "import { b } from \"./b\";\nexport const a = () => b();\n",
        ),
        (
            "b.ts",
            "import { a } from \"./a\";\nexport const b = () => a();\n",
        ),
        (
            "sub/x.ts",
            "import { y } from \"./y\";\nexport const x = () => y();\n",
        ),
        (
            "sub/y.ts",
            "import { x } from \"./x\";\nexport const y = () => x();\n",
        ),
    ]);
    assert_eq!(
        of_kind(&p, "cycle"),
        vec![
            prob(
                "a.ts",
                1,
                "cycle",
                "import cycle: a.ts -> b.ts -> a.ts",
                &format!("break the cycle at b.ts -> a.ts {FIX_TAIL}"),
                "b.ts:1",
            ),
            prob(
                "sub/x.ts",
                1,
                "cycle",
                "import cycle: sub/x.ts -> sub/y.ts -> sub/x.ts",
                &format!("break the cycle at sub/y.ts -> sub/x.ts {FIX_TAIL}"),
                "sub/y.ts:1",
            ),
        ]
    );
}

#[test]
fn scc_with_a_chord_reports_the_shortest_cycle_not_the_longest() {
    // a -> b -> c -> a is the long loop; the chord a -> c gives a -> c -> a.
    let p = DeadProj::new(&[
        (
            "a.ts",
            "import { b } from \"./b\";\nimport { c } from \"./c\";\nexport const a = () => b() + c();\n",
        ),
        (
            "b.ts",
            "import { c } from \"./c\";\nexport const b = () => c();\n",
        ),
        (
            "c.ts",
            "import { a } from \"./a\";\nexport const c = () => a();\n",
        ),
    ]);
    assert_eq!(
        of_kind(&p, "cycle"),
        vec![prob(
            "a.ts",
            2,
            "cycle",
            "import cycle: a.ts -> c.ts -> a.ts",
            &format!("break the cycle at c.ts -> a.ts {FIX_TAIL}"),
            "c.ts:1",
        )]
    );
}

#[test]
fn acyclic_imports_have_no_cycle_finding() {
    let p = DeadProj::new(&[
        (
            "a.ts",
            "import { b } from \"./b\";\nimport { c } from \"./c\";\nexport const a = () => b() + c();\n",
        ),
        (
            "b.ts",
            "import { c } from \"./c\";\nexport const b = () => c();\n",
        ),
        ("c.ts", "export const c = () => 1;\n"),
    ]);
    assert_eq!(of_kind(&p, "cycle"), vec![]);
}
