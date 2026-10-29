// jsx intrinsic (lowercase) tags are html elements, never references.
// uppercase tags are components and resolve like any identifier. member
// tags like <Foo.Bar> follow the uppercase rule on the root name.
use cortex_core::Engine;

// open a tsx file and return every diagnostic message
fn messages(src: &str) -> Vec<String> {
    let mut engine = Engine::new();
    engine.open("m.tsx", src);
    engine
        .graph()
        .diagnostics()
        .into_iter()
        .map(|d| d.message)
        .collect()
}

#[test]
fn paired_lowercase_tags_report_nothing() {
    let src = "export function A() { return <div><span>hi</span></div>; }\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn self_closing_lowercase_tags_report_nothing() {
    let src = "export function A() { return <div><input /><p /></div>; }\n";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn lowercase_tags_with_attributes_and_children_report_nothing() {
    let src = "\
export function A() {
  return (
    <div className=\"x\">
      <button disabled>go</button>
      <input type=\"text\" />
    </div>
  );
}
";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn defined_uppercase_component_reports_nothing() {
    let src = "\
function Card() { return <div />; }
export function A() { return <Card />; }
export function B() { return <Card>x</Card>; }
";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn missing_uppercase_component_is_reported_unresolved() {
    let src = "export function A() { return <div><Missing /></div>; }\n";
    let got = messages(src);
    assert_eq!(got.len(), 1, "only Missing is unresolved: {got:?}");
    assert!(got[0].contains("Missing"), "message names Missing: {got:?}");
    assert!(got[0].contains("unresolved"), "unresolved kind: {got:?}");
}

#[test]
fn member_tag_with_defined_root_reports_nothing() {
    let src = "\
const Foo = { Bar: () => <div /> };
export function A() { return <Foo.Bar />; }
";
    assert_eq!(messages(src), Vec::<String>::new());
}

#[test]
fn member_tag_with_missing_root_reports_only_the_root() {
    let src = "export function A() { return <Foo.Bar>hi</Foo.Bar>; }\n";
    let got = messages(src);
    assert!(!got.is_empty(), "missing root Foo must be reported");
    assert!(
        got.iter().all(|m| m.contains("`Foo`")),
        "only the root Foo is named, never Bar or a lowercase tag: {got:?}"
    );
}
