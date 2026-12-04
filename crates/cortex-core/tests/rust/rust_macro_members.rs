// `recv.name` and `recv.name(..)` written inside a macro call's tokens resolve
// through the receiver's type, exactly like the same expression outside a
// macro, instead of by bare name across every same-file definition.
use cortex_core::{Engine, Symbol, SymbolKind};

fn open(src: &str) -> Engine {
    let mut engine = Engine::new();
    engine.open("src/lib.rs", src);
    engine
}

fn defs(engine: &Engine, name: &str) -> Vec<Symbol> {
    engine
        .graph()
        .definitions()
        .into_iter()
        .filter(|d| d.name == name)
        .collect()
}

fn label(d: &Symbol) -> String {
    format!("{:?}:{}", d.kind, d.container.clone().unwrap_or_default())
}

/// "kind:container" of every definition the use of `name` at byte offset `at`
/// is an exact usage of (what goto-definition lands on), sorted.
fn goto(engine: &Engine, name: &str, at: usize) -> Vec<String> {
    let mut out: Vec<String> = defs(engine, name)
        .iter()
        .filter(|d| {
            engine
                .graph()
                .usages(d)
                .iter()
                .any(|u| u.start_byte == at && u.name == name)
        })
        .map(label)
        .collect();
    out.sort();
    out
}

/// "kind:container" of every definition the use at `at` is only a possible
/// usage of, sorted.
fn possible(engine: &Engine, name: &str, at: usize) -> Vec<String> {
    let mut out: Vec<String> = defs(engine, name)
        .iter()
        .filter(|d| {
            engine
                .graph()
                .possible_usages(d)
                .iter()
                .any(|u| u.start_byte == at && u.name == name)
        })
        .map(label)
        .collect();
    out.sort();
    out
}

/// "kind:container" of what goto-definition lands on at `at`, through the same
/// Engine calls cortex-agent's goto_definition makes: the graph's own
/// resolution of the use under the cursor, then the receiver's inferred type.
/// Unlike `goto`, this types receivers that come from inference.
fn goto_engine(engine: &Engine, at: usize) -> Vec<String> {
    let file = engine.id_of("src/lib.rs").unwrap();
    let via_graph: Vec<Symbol> = match engine.graph().symbol_at(file, at) {
        Some(s) => engine.graph().resolve(s),
        None => vec![],
    };
    let found = if via_graph.is_empty() {
        engine.resolve_method_call(file, at)
    } else {
        via_graph
    };
    let mut out: Vec<String> = found.iter().map(label).collect();
    out.sort();
    out
}

fn offset_of(src: &str, needle: &str) -> usize {
    src.find(needle)
        .unwrap_or_else(|| panic!("no {needle:?} in source"))
}

#[test]
fn method_call_in_assert_resolves_to_the_inherent_method_not_the_trait() {
    let src = "\
pub struct GlobSet;
impl GlobSet {
    pub fn new() -> GlobSet { GlobSet }
    pub fn matches_all(&self, s: &str) -> bool { true }
}
trait Strategy {
    fn matches_all(&self, s: &str) -> bool;
}
struct Lit;
struct Re;
impl Strategy for Lit {
    fn matches_all(&self, s: &str) -> bool { true }
}
impl Strategy for Re {
    fn matches_all(&self, s: &str) -> bool { false }
}
fn check() {
    let parent = GlobSet::new();
    assert!(!parent.matches_all(\"x\"));
}
";
    let engine = open(src);
    let at = offset_of(src, "matches_all(\"x\")");
    assert_eq!(goto_engine(&engine, at), vec!["Method:GlobSet"]);

    // control: the same call outside a macro lands on the same definition
    let plain = src.replace(
        "assert!(!parent.matches_all(\"x\"));",
        "parent.matches_all(\"x\");",
    );
    let plain_engine = open(&plain);
    let plain_at = offset_of(&plain, "matches_all(\"x\")");
    assert_eq!(goto_engine(&plain_engine, plain_at), vec!["Method:GlobSet"]);
}

#[test]
fn field_read_in_matches_resolves_to_the_field_not_a_same_named_method() {
    let src = "\
enum Mode { A, B }
struct LowArgs { mode: Mode }
struct HiArgs { mode: Mode }
impl HiArgs {
    fn mode(&self) -> Mode { Mode::A }
}
fn f(low: &LowArgs) -> bool {
    matches!(low.mode, Mode::A)
}
";
    let engine = open(src);
    let at = offset_of(src, "mode, Mode::A");
    assert_eq!(goto(&engine, "mode", at), vec!["Field:LowArgs"]);

    let method = defs(&engine, "mode")
        .into_iter()
        .find(|d| d.kind == SymbolKind::Method)
        .unwrap();
    assert_eq!(engine.graph().usages(&method), Vec::<Symbol>::new());
    assert_eq!(
        engine.graph().possible_usages(&method),
        Vec::<Symbol>::new()
    );
}

#[test]
fn call_on_an_unknown_receiver_in_a_macro_is_only_a_possible_usage() {
    let src = "\
struct One;
struct Two;
impl One {
    fn go(&self) {}
}
impl Two {
    fn go(&self) {}
}
fn f(x: Unknown) {
    assert!(x.go());
}
";
    let engine = open(src);
    let at = offset_of(src, "go());");
    assert_eq!(goto(&engine, "go", at), Vec::<String>::new());
    assert_eq!(
        possible(&engine, "go", at),
        vec!["Method:One", "Method:Two"]
    );
}

#[test]
fn field_and_method_of_one_type_stay_apart_inside_one_macro_body() {
    let src = "\
struct S { len: usize }
impl S {
    fn len(&self) -> usize { self.len }
}
fn f(s: &S) {
    assert_eq!(s.len, 1);
    assert_eq!(s.len(), 1);
}
";
    let engine = open(src);
    let field_at = offset_of(src, "len, 1");
    let call_at = offset_of(src, "len(), 1");
    assert_eq!(goto(&engine, "len", field_at), vec!["Field:S"]);
    assert_eq!(goto(&engine, "len", call_at), vec!["Method:S"]);
}

/// Number of exact usages of the one method definition called `name`.
fn method_usage_count(engine: &Engine, name: &str) -> usize {
    let def = defs(engine, name)
        .into_iter()
        .find(|d| d.kind == SymbolKind::Method)
        .unwrap();
    engine.graph().usages(&def).len()
}

#[test]
fn turbofish_method_call_in_assert_resolves_like_outside_a_macro() {
    let src = "\
pub struct S;
impl S { pub fn get<T>(&self) -> bool { true } }
pub fn f(s: S) {
    assert!(s.get::<u8>());
    s.get::<u8>();
}
";
    let engine = open(src);
    let in_macro = offset_of(src, "get::<u8>());");
    let outside = offset_of(src, "get::<u8>();\n}");
    assert_eq!(goto(&engine, "get", outside), vec!["Method:S"]);
    assert_eq!(
        goto(&engine, "get", in_macro),
        goto(&engine, "get", outside)
    );
    assert_eq!(goto(&engine, "get", in_macro), vec!["Method:S"]);
    assert_eq!(method_usage_count(&engine, "get"), 2);
}

#[test]
fn collect_and_parse_turbofish_in_a_macro_resolve_like_outside() {
    let src = "\
pub struct P;
impl P {
    pub fn collect<T>(&self) -> bool { true }
    pub fn parse<T>(&self) -> bool { true }
}
pub fn f(x: P) {
    assert!(x.collect::<Vec<_>>());
    assert!(x.parse::<i32>());
    assert!(x.collect::<Option<Vec<u8>>>());
    x.collect::<Vec<_>>();
    x.parse::<i32>();
    x.collect::<Option<Vec<u8>>>();
}
";
    let engine = open(src);
    for (needle, outside_needle, def) in [
        (
            "collect::<Vec<_>>());",
            "collect::<Vec<_>>();\n    x.parse",
            "collect",
        ),
        (
            "parse::<i32>());",
            "parse::<i32>();\n    x.collect",
            "parse",
        ),
        (
            "collect::<Option<Vec<u8>>>());",
            "collect::<Option<Vec<u8>>>();\n}",
            "collect",
        ),
    ] {
        let a = offset_of(src, needle);
        let b = offset_of(src, outside_needle);
        assert_eq!(goto(&engine, def, b), vec!["Method:P"], "{needle} outside");
        assert_eq!(goto(&engine, def, a), vec!["Method:P"], "{needle} in macro");
        assert_eq!(goto(&engine, def, a), goto(&engine, def, b), "{needle}");
    }
    assert_eq!(method_usage_count(&engine, "collect"), 4);
    assert_eq!(method_usage_count(&engine, "parse"), 2);
}

#[test]
fn field_read_before_a_comparison_in_a_macro_stays_a_field() {
    let src = "\
pub struct S { pub len: usize }
impl S {
    pub fn len(&self) -> usize { 0 }
}
pub fn f(s: S) {
    assert!(s.len < 3);
}
";
    let engine = open(src);
    let at = offset_of(src, "len < 3");
    assert_eq!(goto(&engine, "len", at), vec!["Field:S"]);
}
