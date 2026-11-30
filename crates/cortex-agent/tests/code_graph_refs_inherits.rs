// code_graph references edges (resolved uses that are not calls: type refs,
// value refs) and inherits edges (sub type -> super type, evidence = the super
// name's location in the declaration).
#[path = "common/graph.rs"]
mod graph;

use graph::{graph as build, open_all, pos};

#[test]
fn ts_type_reference_is_a_references_edge() {
    let src = "export interface Opts {\n  n: number;\n}\nexport function make(o: Opts): number {\n  return o.n;\n}\n";
    let agent = open_all(&[("src/o.ts", src)]);
    let g = build(&agent, None);
    let (l, c) = pos(src, "Opts", 1);
    g.expect(
        "src/o.ts#make@4",
        "src/o.ts#Opts@1",
        "references",
        "exact",
        ("src/o.ts", l, c),
    );
    assert!(g
        .between("src/o.ts#make@4", "src/o.ts#Opts@1", "calls")
        .is_empty());
}

#[test]
fn ts_value_reference_across_files() {
    let lib = "export const LIMIT = 20;\n";
    let app = "import { LIMIT } from \"./lib\";\nexport function cap(n: number): number {\n  return n > LIMIT ? LIMIT : n;\n}\n";
    let agent = open_all(&[("src/lib.ts", lib), ("src/app.ts", app)]);
    let g = build(&agent, None);
    let (l1, c1) = pos(app, "LIMIT", 1);
    let (l2, c2) = pos(app, "LIMIT", 2);
    g.expect(
        "src/app.ts#cap@2",
        "src/lib.ts#LIMIT@1",
        "references",
        "exact",
        ("src/app.ts", l1, c1),
    );
    g.expect(
        "src/app.ts#cap@2",
        "src/lib.ts#LIMIT@1",
        "references",
        "exact",
        ("src/app.ts", l2, c2),
    );
}

#[test]
fn rust_type_and_value_references() {
    let src = "pub struct Cfg {\n    pub n: i32,\n}\n\npub const DEFAULT: i32 = 3;\n\npub fn build() -> Cfg {\n    Cfg { n: DEFAULT }\n}\n";
    let agent = open_all(&[("src/cfg.rs", src)]);
    let g = build(&agent, None);
    let (l, c) = pos(src, "DEFAULT", 1);
    g.expect(
        "src/cfg.rs#build@7",
        "src/cfg.rs#DEFAULT@5",
        "references",
        "exact",
        ("src/cfg.rs", l, c),
    );
    let (l, c) = pos(src, "Cfg", 1);
    g.expect(
        "src/cfg.rs#build@7",
        "src/cfg.rs#Cfg@1",
        "references",
        "exact",
        ("src/cfg.rs", l, c),
    );
}

#[test]
fn python_class_reference_from_annotation() {
    let src = "class Cfg:\n    pass\n\ndef build(c: Cfg):\n    return c\n";
    let agent = open_all(&[("cfg.py", src)]);
    let g = build(&agent, None);
    let (l, c) = pos(src, "Cfg", 1);
    g.expect(
        "cfg.py#build@4",
        "cfg.py#Cfg@1",
        "references",
        "exact",
        ("cfg.py", l, c),
    );
}

#[test]
fn ts_extends_and_implements_point_at_the_super_name() {
    let base = "export class Base {}\nexport interface Named {\n  name: string;\n}\n";
    let sub = "import { Base, Named } from \"./base\";\nexport class Sub extends Base implements Named {\n  name = \"x\";\n}\n";
    let agent = open_all(&[("src/base.ts", base), ("src/sub.ts", sub)]);
    let g = build(&agent, None);
    let (l, c) = pos(sub, "Base", 1);
    g.expect(
        "src/sub.ts#Sub@2",
        "src/base.ts#Base@1",
        "inherits",
        "exact",
        ("src/sub.ts", l, c),
    );
    let (l, c) = pos(sub, "Named", 1);
    g.expect(
        "src/sub.ts#Sub@2",
        "src/base.ts#Named@2",
        "inherits",
        "exact",
        ("src/sub.ts", l, c),
    );
}

#[test]
fn python_base_class_is_an_inherits_edge() {
    let base = "class Base:\n    pass\n";
    let sub = "from base import Base\n\nclass Sub(Base):\n    pass\n";
    let agent = open_all(&[("base.py", base), ("sub.py", sub)]);
    let g = build(&agent, None);
    let (l, c) = pos(sub, "Base", 1);
    g.expect(
        "sub.py#Sub@3",
        "base.py#Base@1",
        "inherits",
        "exact",
        ("sub.py", l, c),
    );
}

#[test]
fn rust_impl_trait_for_type_is_inherits_from_type_to_trait() {
    let tr = "pub trait Speak {\n    fn speak(&self) -> i32;\n}\n";
    let ty = "use crate::tr::Speak;\n\npub struct Dog;\n\nimpl Speak for Dog {\n    fn speak(&self) -> i32 { 1 }\n}\n";
    let agent = open_all(&[("src/tr.rs", tr), ("src/ty.rs", ty)]);
    let g = build(&agent, None);
    let (l, c) = pos(ty, "Speak", 1);
    g.expect(
        "src/ty.rs#Dog@3",
        "src/tr.rs#Speak@1",
        "inherits",
        "exact",
        ("src/ty.rs", l, c),
    );
}

#[test]
fn inherits_edges_agree_with_supertypes() {
    let src = "export class Base {}\nexport class Sub extends Base {}\n";
    let agent = open_all(&[("src/h.ts", src)]);
    let g = build(&agent, None);
    let supers: Vec<String> = agent
        .supertypes("Sub")
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(supers, vec!["Base".to_string()]);
    assert_eq!(
        g.between("src/h.ts#Sub@2", "src/h.ts#Base@1", "inherits")
            .len(),
        1
    );
}
