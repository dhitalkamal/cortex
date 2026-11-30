// type arguments, bounds and keyword arguments inside heritage clauses are not
// supertypes: only the plain base names count, in supertypes, subtypes and the
// code_graph inherits edges alike.
#[path = "common/graph.rs"]
mod graph;

use cortex_agent::{Agent, DefInfo};
use graph::{graph as build, open_all};

fn names(defs: Vec<DefInfo>) -> Vec<String> {
    let mut v: Vec<String> = defs.into_iter().map(|d| d.name).collect();
    v.sort();
    v
}

fn strs(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn supers(agent: &Agent, name: &str) -> Vec<String> {
    names(agent.supertypes(name))
}

fn subs(agent: &Agent, name: &str) -> Vec<String> {
    names(agent.subtypes(name))
}

// the bare name of a node id like `src/m.ts#Base@3`.
fn node_name(id: &str) -> String {
    let after = id.split_once('#').map_or(id, |(_, n)| n);
    after.split('@').next().unwrap().to_string()
}

// every (from, to) inherits edge in the graph, as bare names, sorted.
fn inherits(agent: &Agent) -> Vec<(String, String)> {
    let g = build(agent, None);
    let mut v: Vec<(String, String)> = g
        .of_kind("inherits")
        .iter()
        .map(|e| (node_name(&e.from), node_name(&e.to)))
        .collect();
    v.sort();
    v
}

fn pairs(v: &[(&str, &str)]) -> Vec<(String, String)> {
    v.iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect()
}

const DECLS: &str = "export class Base {}\nexport class Arg {}\nexport class Arg2 {}\nexport interface I {}\nexport interface J {}\n";

#[test]
fn ts_extends_generic_base_has_only_the_base() {
    let src = format!("{DECLS}class A extends Base<Arg> {{}}\n");
    let agent = open_all(&[("m.ts", &src)]);
    assert_eq!(supers(&agent, "A"), strs(&["Base"]));
    assert_eq!(subs(&agent, "Base"), strs(&["A"]));
    assert_eq!(subs(&agent, "Arg"), Vec::<String>::new());
    assert_eq!(inherits(&agent), pairs(&[("A", "Base")]));
}

#[test]
fn ts_extends_and_implements_generics_have_only_base_names() {
    let src = format!("{DECLS}class A extends Base<Arg> implements I<Arg2>, J {{}}\n");
    let agent = open_all(&[("m.ts", &src)]);
    assert_eq!(supers(&agent, "A"), strs(&["Base", "I", "J"]));
    assert_eq!(subs(&agent, "Arg"), Vec::<String>::new());
    assert_eq!(subs(&agent, "Arg2"), Vec::<String>::new());
    assert_eq!(
        inherits(&agent),
        pairs(&[("A", "Base"), ("A", "I"), ("A", "J")])
    );
}

#[test]
fn ts_qualified_generic_base_has_only_the_base() {
    let a = "import * as ns from \"./m\";\nimport { Arg } from \"./m\";\nclass A extends ns.Base<Arg> {}\n";
    let agent = open_all(&[("m.ts", DECLS), ("a.ts", a)]);
    assert_eq!(supers(&agent, "A"), strs(&["Base"]));
    assert_eq!(subs(&agent, "Arg"), Vec::<String>::new());
    assert_eq!(inherits(&agent), pairs(&[("A", "Base")]));
}

#[test]
fn ts_nested_type_arguments_are_not_supertypes() {
    let src = format!("{DECLS}class A extends Base<Map<Arg, Arg2>> {{}}\n");
    let agent = open_all(&[("m.ts", &src)]);
    assert_eq!(supers(&agent, "A"), strs(&["Base"]));
    assert_eq!(subs(&agent, "Arg"), Vec::<String>::new());
    assert_eq!(subs(&agent, "Arg2"), Vec::<String>::new());
    assert_eq!(inherits(&agent), pairs(&[("A", "Base")]));
}

// interface heritage is not modeled today; pinned so type args never leak in.
#[test]
fn ts_interface_extends_generic_never_yields_type_args() {
    let src = "export interface A2 {}\nexport interface B {}\nexport interface C {}\ninterface Sub extends A2<B>, C {}\n";
    let agent = open_all(&[("m.ts", src)]);
    assert!(!supers(&agent, "Sub").contains(&"B".to_string()));
    assert_eq!(subs(&agent, "B"), Vec::<String>::new());
    assert!(inherits(&agent).iter().all(|(_, to)| to != "B"));
}

// pins the current behavior of a call-expression base (see the report).
#[test]
fn ts_mixin_call_base_current_behavior() {
    let src = "export class Base {}\nexport function Mixin(b: any): any { return b; }\nclass A extends Mixin(Base) {}\n";
    let agent = open_all(&[("m.ts", src)]);
    assert_eq!(supers(&agent, "A"), strs(&["Base", "Mixin"]));
}

#[test]
fn rust_impl_generic_trait_for_generic_type_has_only_trait() {
    let src = "pub struct T;\npub struct U;\npub trait Trait<X> {}\npub struct Type<Y>(Y);\nimpl Trait<T> for Type<U> {}\n";
    let agent = open_all(&[("lib.rs", src)]);
    assert_eq!(supers(&agent, "Type"), strs(&["Trait"]));
    assert_eq!(subs(&agent, "Trait"), strs(&["Type"]));
    assert_eq!(subs(&agent, "U"), Vec::<String>::new());
    assert_eq!(subs(&agent, "T"), Vec::<String>::new());
    assert_eq!(inherits(&agent), pairs(&[("Type", "Trait")]));
}

#[test]
fn rust_impl_bound_is_not_a_supertype() {
    let src =
        "pub trait Bound {}\npub trait Trait {}\npub struct X;\nimpl<T: Bound> Trait for X {}\n";
    let agent = open_all(&[("lib.rs", src)]);
    assert_eq!(supers(&agent, "X"), strs(&["Trait"]));
    assert_eq!(subs(&agent, "Bound"), Vec::<String>::new());
    assert_eq!(inherits(&agent), pairs(&[("X", "Trait")]));
}

// supertrait bounds are not modeled today; only the non-regression is pinned.
#[test]
fn rust_supertrait_type_args_are_never_supertypes() {
    let src = "pub trait B {}\npub trait C<D> {}\npub struct D;\npub trait A: B + C<D> {}\n";
    let agent = open_all(&[("lib.rs", src)]);
    assert!(!supers(&agent, "A").contains(&"D".to_string()));
    assert_eq!(subs(&agent, "D"), Vec::<String>::new());
}

#[test]
fn python_subscripted_bases_and_metaclass_are_not_bases() {
    let src = "class Base:\n    pass\n\nclass M:\n    pass\n\nclass A(Base[T], Generic[T], metaclass=M):\n    pass\n\nclass B(Base, metaclass=M):\n    pass\n";
    let agent = open_all(&[("m.py", src)]);
    assert_eq!(supers(&agent, "B"), strs(&["Base"]));
    // subscripted bases are not modeled today, so A has no bases at all
    assert_eq!(supers(&agent, "A"), Vec::<String>::new());
    assert_eq!(subs(&agent, "M"), Vec::<String>::new());
    assert_eq!(subs(&agent, "T"), Vec::<String>::new());
    assert_eq!(inherits(&agent), pairs(&[("B", "Base")]));
}
