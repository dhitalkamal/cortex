// typing rust field reads, so chains resolve through a field's declared type:
// `self.config.hyperlink` goes to Config's `hyperlink`. Auto-deref follows
// rust: `&T`, `Box<T>`, `Rc<T>`, `Arc<T>` reach `T`; `Option<T>` does not.
use cortex_core::{Engine, Symbol, SymbolKind};

const SRC: &str = "pub struct Config { pub hyperlink: Link, pub shared: Arc<Link>, pub boxed: Box<Link>, pub maybe: Option<Link>, pub named: geo::Link, pub list: Vec<Link>, pub pair: (Link, Link) }\n\
pub struct Link { pub url: String }\n\
impl Link { pub fn open(&self) {} }\n\
pub struct Printer { config: Config, by_ref: &'static Config }\n\
impl Printer {\n\
\x20   fn run(&self) {\n\
\x20       let a = &self.config.hyperlink;\n\
\x20       self.config.hyperlink.open();\n\
\x20       let b = &self.config.shared.url;\n\
\x20       let c = &self.config.boxed.url;\n\
\x20       let d = &self.by_ref.hyperlink.url;\n\
\x20       let e = &self.config.named.url;\n\
\x20       let f = self.config.maybe.url;\n\
\x20       let g = self.config.list.url;\n\
\x20       let h = &self.config.pair.0;\n\
\x20   }\n\
}\n";

fn at(needle: &str, member: &str) -> Vec<Symbol> {
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", SRC);
    let start = SRC.find(needle).unwrap_or_else(|| panic!("{needle}"));
    let byte = start + needle.rfind(member).unwrap();
    e.resolve_method_call(file, byte)
}

fn one(found: Vec<Symbol>, kind: SymbolKind, container: &str) {
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(found[0].kind, kind);
    assert_eq!(found[0].container.as_deref(), Some(container));
}

#[test]
fn a_field_of_a_field_resolves() {
    one(
        at("&self.config.hyperlink;", "hyperlink"),
        SymbolKind::Field,
        "Config",
    );
}

#[test]
fn a_method_on_a_fields_type_resolves() {
    one(
        at("self.config.hyperlink.open()", "open"),
        SymbolKind::Method,
        "Link",
    );
}

#[test]
fn arc_and_box_deref_to_the_inner_type() {
    one(
        at("self.config.shared.url", "url"),
        SymbolKind::Field,
        "Link",
    );
    one(
        at("self.config.boxed.url", "url"),
        SymbolKind::Field,
        "Link",
    );
}

#[test]
fn a_reference_field_derefs() {
    one(
        at("self.by_ref.hyperlink.url", "url"),
        SymbolKind::Field,
        "Link",
    );
}

#[test]
fn a_qualified_field_type_resolves_only_through_a_project_path() {
    // `geo` is no module of this project: `geo::Link` is some other crate's
    // Link, even though this file has its own `Link`
    assert!(at("self.config.named.url", "url").is_empty());
    let mut e = Engine::new();
    let src = "pub struct Link { pub url: String }\n\
pub struct Holder { pub link: crate::Link }\n\
fn f(h: Holder) { let _ = h.link.url; }\n";
    let file = e.open("src/lib.rs", src);
    let found = e.resolve_method_call(file, src.find("url;").unwrap());
    assert_eq!(
        found.first().map(|s| s.kind),
        Some(SymbolKind::Field),
        "{found:?}"
    );
}

// axum: `builder: reqwest::RequestBuilder` inside axum's own RequestBuilder;
// `.body()` on it is reqwest's, not axum's same-named method
#[test]
fn an_external_crate_type_does_not_match_a_local_namesake() {
    let src = "pub struct RequestBuilder { builder: reqwest::RequestBuilder }\n\
impl RequestBuilder {\n\
\x20   pub fn body(self) -> Self { self.builder.body(); self }\n\
}\n";
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", src);
    let found = e.resolve_method_call(file, src.find("body();").unwrap());
    assert!(found.is_empty(), "{found:?}");
}

// ripgrep: with the cursor on `std` in `self.std.path()`, the answer is the
// field `std`, not the method `path` further up the chain
#[test]
fn the_member_under_the_cursor_is_the_one_resolved() {
    let src = "pub struct Imp;\n\
impl Imp { pub fn path(&self) {} }\n\
pub struct Sink { std: Imp }\n\
impl Sink { fn go(&self) { self.std.path(); } }\n";
    let mut e = Engine::new();
    let file = e.open("src/lib.rs", src);
    let on_std = e.resolve_method_call(file, src.find("std.path").unwrap());
    assert_eq!(on_std.len(), 1, "{on_std:?}");
    assert_eq!(
        (on_std[0].kind, on_std[0].name.as_str()),
        (SymbolKind::Field, "std")
    );
    let on_path = e.resolve_method_call(file, src.find("path();").unwrap());
    assert_eq!(
        on_path.first().map(|s| s.kind),
        Some(SymbolKind::Method),
        "{on_path:?}"
    );
    // on `self` there is no member under the cursor at all
    let on_self = e.resolve_method_call(file, src.find("self.std").unwrap());
    assert!(on_self.is_empty(), "{on_self:?}");
}

#[test]
fn option_and_vec_do_not_deref() {
    // `maybe.url` and `list.url` do not compile in rust; inventing a target
    // would be a wrong answer, so these stay unresolved
    assert!(at("self.config.maybe.url", "url").is_empty());
    assert!(at("self.config.list.url", "url").is_empty());
}

#[test]
fn tuple_fields_have_no_definition() {
    assert!(at("self.config.pair.0", "0").is_empty());
}

// two modules each with their own `Config.link`, of different types: a read
// in a third file must not pick one by luck; a read in a's own file uses a's
#[test]
fn same_named_structs_with_different_field_types_are_not_guessed() {
    let a = "struct Link; impl Link { fn open(&self) {} }\n\
struct Config { link: Link }\n\
fn f(c: Config) { c.link.open(); }\n";
    let b = "struct Other; impl Other { fn open(&self) {} }\n\
struct Config { link: Other }\n";
    let c = "fn g(c: Config) { c.link.open(); }\n";
    let mut e = Engine::new();
    e.load_files(vec![
        ("src/a.rs".into(), a.into()),
        ("src/b.rs".into(), b.into()),
        ("src/c.rs".into(), c.into()),
    ]);
    let fa = e.id_of("src/a.rs").unwrap();
    let in_a = e.resolve_method_call(fa, a.find("open();").unwrap());
    assert_eq!(in_a.len(), 1, "{in_a:?}");
    assert_eq!(in_a[0].container.as_deref(), Some("Link"));
    let fc = e.id_of("src/c.rs").unwrap();
    let in_c = e.resolve_method_call(fc, c.find("open();").unwrap());
    assert!(in_c.is_empty(), "ambiguous, no guess: {in_c:?}");
}
