// `self` / `this` as a method-call receiver: typed as the enclosing impl or
// class, so `self.write()` resolves like `p.write()` with `p: Printer` does.
// cortex-bench on ripgrep: 7 `self.method()` misses had this one cause.
use cortex_core::Engine;

fn container_at(file_name: &str, src: &str, call: &str) -> Vec<Option<String>> {
    let mut e = Engine::new();
    let file = e.open(file_name, src);
    let at = src.find(call).unwrap() + call.find('.').unwrap() + 1;
    e.resolve_method_call(file, at)
        .into_iter()
        .map(|s| s.container)
        .collect()
}

#[test]
fn rust_self_is_the_impl_type() {
    let src = "struct Printer;\n\
impl Printer {\n\
\x20   fn write(&self) {}\n\
\x20   fn run(&self) { self.write(); }\n\
}\n";
    assert_eq!(
        container_at("lib.rs", src, "self.write()"),
        vec![Some("Printer".into())]
    );
}

#[test]
fn rust_self_in_a_trait_default_method_is_the_trait() {
    let src = "trait Sink {\n\
\x20   fn put(&self);\n\
\x20   fn put_twice(&self) { self.put(); }\n\
}\n";
    assert_eq!(
        container_at("lib.rs", src, "self.put()"),
        vec![Some("Sink".into())]
    );
}

#[test]
fn rust_self_inside_a_closure_is_still_the_impl_type() {
    let src = "struct Printer;\n\
impl Printer {\n\
\x20   fn write(&self) {}\n\
\x20   fn run(&self) { let f = || self.write(); f(); }\n\
}\n";
    assert_eq!(
        container_at("lib.rs", src, "self.write()"),
        vec![Some("Printer".into())]
    );
}

#[test]
fn rust_self_does_not_leak_into_another_impl() {
    // two types with the same method name: each self picks its own
    let src = "struct A;\n\
struct B;\n\
impl A { fn go(&self) {} fn run(&self) { self.go(); } }\n\
impl B { fn go(&self) {} }\n";
    assert_eq!(
        container_at("lib.rs", src, "self.go()"),
        vec![Some("A".into())]
    );
}

#[test]
fn python_self_is_the_class() {
    let src = "class Printer:\n\
\x20   def write(self):\n\
\x20       pass\n\
\x20   def run(self):\n\
\x20       self.write()\n";
    assert_eq!(
        container_at("t.py", src, "self.write()"),
        vec![Some("Printer".into())]
    );
}

#[test]
fn typescript_this_is_the_class() {
    let src = "class Printer {\n\
\x20 write() {}\n\
\x20 run() { this.write(); }\n\
}\n";
    assert_eq!(
        container_at("t.ts", src, "this.write()"),
        vec![Some("Printer".into())]
    );
}

// trait required methods (`fn put(&self);`) are definitions: that is where
// goto-definition on a call through the trait lands
#[test]
fn rust_trait_signature_is_a_definition_without_false_diagnostics() {
    let src = "trait Sink {\n\
\x20   fn put(&self);\n\
}\n\
struct File;\n\
impl Sink for File {\n\
\x20   fn put(&self) {}\n\
}\n";
    let mut e = Engine::new();
    e.open("lib.rs", src);
    let defs: Vec<_> = e
        .graph()
        .definitions()
        .into_iter()
        .filter(|d| d.name == "put")
        .map(|d| d.container.clone())
        .collect();
    assert!(defs.contains(&Some("Sink".into())), "{defs:?}");
    assert!(defs.contains(&Some("File".into())), "{defs:?}");
    // the declaration and its impl are not a duplicate definition
    let diags: Vec<_> = e.diagnostics().into_iter().map(|d| d.message).collect();
    assert!(diags.iter().all(|m| !m.contains("put")), "{diags:?}");
}
