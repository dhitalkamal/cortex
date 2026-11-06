// variables bound by patterns take the type the matched value gives them:
// `Some(x)` / `Ok(x)` unwrap an Option / Result, `(a, b)` splits a tuple,
// `for x in &v` binds the element, closure parameters take the item of the
// receiver they are passed to. Anything not provably typed answers nothing.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const LIB: &str = "\
pub struct Builder;
impl Builder {
    pub fn build(&self) -> u8 { 0 }
}
pub struct App;
impl App {
    pub fn config(&self) -> u8 { 0 }
}
pub fn build() -> u8 { 0 }
pub fn config() -> u8 { 0 }
fn find() -> Option<Builder> { todo!() }
fn make() -> Result<Builder, String> { todo!() }
fn pair() -> (Builder, App) { todo!() }
fn unknown() -> Option<u8> { todo!() }
fn if_let() -> u8 {
    if let Some(b) = find() { b.build() } else { 0 }
}
fn while_let() {
    while let Some(w) = find() {
        w.build();
    }
}
fn let_else() -> u8 {
    let Some(l) = find() else { return 0 };
    l.build()
}
fn matched() -> u8 {
    match make() {
        Ok(m) => m.build(),
        Err(_) => 0,
    }
}
fn chain_let() -> u8 {
    if let Some(c) = find()
        && c.build() > 0
    {
        c.build()
    } else {
        0
    }
}
fn destructure() -> u8 {
    let (a, p) = pair();
    a.build();
    p.config()
}
fn for_ref(bs: Vec<Builder>) {
    for f in &bs {
        f.build();
    }
}
fn for_iter(bs: Vec<Builder>) {
    for g in bs.iter() {
        g.build();
    }
}
fn for_enum(bs: Vec<Builder>) {
    for (i, e) in bs.iter().enumerate() {
        e.build();
    }
}
fn closures(bs: Vec<Builder>) {
    bs.iter().map(|cc| cc.build());
    find().map(|oo| oo.build());
}
fn not_provable() {
    if let Some(u) = unknown() { u.build(); }
    if let Err(x) = make() { x.build(); }
    let (q, _) = pair();
    for z in unknown_list() { z.build(); }
}
";

fn lines(at: &str) -> Vec<usize> {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", LIB),
    ]);
    p.goto("src/lib.rs", at)
        .into_iter()
        .map(|(_, l)| l)
        .collect()
}

fn build() -> Vec<usize> {
    vec![3]
}

#[test]
fn some_and_ok_patterns() {
    assert_eq!(lines("Some(b) = find() { b.|build() }"), build());
    assert_eq!(lines("        w.|build();"), build());
    assert_eq!(lines("    l.|build()\n"), build());
    assert_eq!(lines("Ok(m) => m.|build()"), build());
    assert_eq!(lines("        c.|build()\n"), build());
}

#[test]
fn tuple_destructuring() {
    assert_eq!(lines("    a.|build();"), build());
    assert_eq!(lines("    p.|config()"), vec![7]);
}

#[test]
fn for_loops_bind_the_element() {
    assert_eq!(lines("        f.|build();"), build());
    assert_eq!(lines("        g.|build();"), build());
    assert_eq!(lines("        e.|build();"), build());
}

#[test]
fn closure_params_take_the_item() {
    assert_eq!(lines("cc.|build()"), build());
    assert_eq!(lines("oo.|build()"), build());
}

#[test]
fn unprovable_bindings_answer_nothing() {
    assert!(lines("Some(u) = unknown() { u.|build(); }").is_empty());
    assert!(lines("Err(x) = make() { x.|build(); }").is_empty());
    assert!(lines("for z in unknown_list() { z.|build(); }").is_empty());
}
