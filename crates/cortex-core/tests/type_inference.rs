// type-aware resolution for Python, TypeScript, and Java: the shallow expression
// typer (typed params, annotated/initializer bindings, call/method return types)
// that was Rust-only now drives method-call resolution and variable typing for
// these as well. mirrors the Rust cases in resolution.rs.
use cortex_core::Engine;

// --- Python ---

#[test]
fn python_resolves_method_calls_by_receiver_type() {
    let src = "class Config:\n\
\x20   def level(self) -> int:\n\
\x20       return 0\n\
def f(c: Config) -> int:\n\
\x20   return c.level()\n";
    let mut engine = Engine::new();
    let file = engine.open("t.py", src);

    // c: Config (typed param) -> c.level() resolves to Config.level.
    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].name, "level");
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}

#[test]
fn python_infers_types_through_call_returns() {
    let src = "class Config:\n\
\x20   def level(self) -> int:\n\
\x20       return 0\n\
def make() -> Config:\n\
\x20   return Config()\n\
def f() -> int:\n\
\x20   x = make()\n\
\x20   return x.level()\n";
    let mut engine = Engine::new();
    let file = engine.open("t.py", src);
    let at = src.find("x.level()").unwrap();

    // x = make() -> x: Config (make's return annotation).
    assert_eq!(engine.type_of(file, "x", at).as_deref(), Some("Config"));
    let call = src.rfind("level").unwrap() + 1;
    assert_eq!(engine.resolve_method_call(file, call).len(), 1);
}

#[test]
fn python_infers_constructor_and_chains() {
    // Config().build() -> Widget; Widget.render() -> Frame.
    let src = "class Widget:\n\
\x20   def render(self) -> Frame:\n\
\x20       return Frame()\n\
class Frame:\n\
\x20   def show(self) -> int:\n\
\x20       return 0\n\
class Config:\n\
\x20   def build(self) -> Widget:\n\
\x20       return Widget()\n\
def f() -> int:\n\
\x20   w = Config().build()\n\
\x20   return w.render().show()\n";
    let mut engine = Engine::new();
    let file = engine.open("t.py", src);

    // w = Config().build() -> w: Widget (constructor Config() -> Config, then build()).
    let at = src.find("w.render()").unwrap();
    assert_eq!(engine.type_of(file, "w", at).as_deref(), Some("Widget"));

    // w.render().show() -> .show resolves on the chain's Frame return type.
    let show = src.find(".show()").unwrap() + 1;
    let s = engine.resolve_method_call(file, show);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].container.as_deref(), Some("Frame"));
}

#[test]
fn method_resolution_never_crosses_languages() {
    // both a python and a typescript file define a `Config` with a `level`
    // method. resolving `c.level()` in the python file must find only the
    // python method, never the same-named one in the other language.
    let py = "class Config:\n\
\x20   def level(self) -> int:\n\
\x20       return 0\n\
def f(c: Config) -> int:\n\
\x20   return c.level()\n";
    let ts = "class Config {\n\
\x20   level(): number { return 0; }\n\
}\n";
    let mut engine = Engine::new();
    let pf = engine.open("t.py", py);
    engine.open("t.ts", ts);

    let call = py.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(pf, call);
    assert_eq!(target.len(), 1, "must not cross into the ts Config.level");
    assert_eq!(target[0].file, pf);
}

// --- TypeScript ---

#[test]
fn ts_resolves_method_calls_by_receiver_type() {
    let src = "class Config {\n\
\x20   level(): number { return 0; }\n\
}\n\
function f(c: Config): number { return c.level(); }\n";
    let mut engine = Engine::new();
    let file = engine.open("t.ts", src);

    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].name, "level");
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}

#[test]
fn ts_infers_types_through_call_returns() {
    let src = "class Config {\n\
\x20   level(): number { return 0; }\n\
}\n\
function make(): Config { return new Config(); }\n\
function f(): number {\n\
\x20   const x = make();\n\
\x20   return x.level();\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.ts", src);
    let at = src.find("x.level()").unwrap();

    // const x = make() -> x: Config (make's return annotation).
    assert_eq!(engine.type_of(file, "x", at).as_deref(), Some("Config"));
    let call = src.rfind("level").unwrap() + 1;
    assert_eq!(engine.resolve_method_call(file, call).len(), 1);
}

#[test]
fn ts_infers_constructor_and_chains() {
    // new Config().build() -> Widget; Widget.render() -> Frame.
    let src = "class Widget {\n\
\x20   render(): Frame { return new Frame(); }\n\
}\n\
class Frame {\n\
\x20   show(): number { return 0; }\n\
}\n\
class Config {\n\
\x20   build(): Widget { return new Widget(); }\n\
}\n\
function f(): number {\n\
\x20   const w = new Config().build();\n\
\x20   return w.render().show();\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.ts", src);

    // const w = new Config().build() -> w: Widget.
    let at = src.find("w.render()").unwrap();
    assert_eq!(engine.type_of(file, "w", at).as_deref(), Some("Widget"));

    let show = src.find(".show()").unwrap() + 1;
    let s = engine.resolve_method_call(file, show);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].container.as_deref(), Some("Frame"));
}

// --- Java ---

#[test]
fn java_resolves_method_calls_by_receiver_type() {
    let src = "class Config {\n\
\x20   int level() { return 0; }\n\
}\n\
class A {\n\
\x20   int f(Config c) { return c.level(); }\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("A.java", src);

    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].name, "level");
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}

#[test]
fn java_infers_typed_local_and_constructor() {
    let src = "class Config {\n\
\x20   int level() { return 0; }\n\
}\n\
class A {\n\
\x20   int f() {\n\
\x20       Config d = new Config();\n\
\x20       return d.level();\n\
\x20   }\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("A.java", src);
    let at = src.find("d.level()").unwrap();

    // Config d = new Config() -> d: Config (explicit type; new is the constructor).
    assert_eq!(engine.type_of(file, "d", at).as_deref(), Some("Config"));
    let call = src.rfind("level").unwrap() + 1;
    assert_eq!(engine.resolve_method_call(file, call).len(), 1);
}

#[test]
fn java_infers_var_and_method_chains() {
    // Config.build() -> Widget; Widget.render() -> Frame; Frame.show() -> int.
    let src = "class Widget {\n\
\x20   Frame render() { return new Frame(); }\n\
}\n\
class Frame {\n\
\x20   int show() { return 0; }\n\
}\n\
class Config {\n\
\x20   Widget build() { return new Widget(); }\n\
}\n\
class A {\n\
\x20   int f(Config c) {\n\
\x20       var w = c.build();\n\
\x20       return w.render().show();\n\
\x20   }\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("A.java", src);

    // var w = c.build() -> w: Widget (var must not be read as a type).
    let at = src.find("w.render()").unwrap();
    assert_eq!(engine.type_of(file, "w", at).as_deref(), Some("Widget"));

    // w.render().show() -> .show resolves on the chain's Frame return type.
    let show = src.find(".show()").unwrap() + 1;
    let s = engine.resolve_method_call(file, show);
    assert_eq!(s.len(), 1);
    assert_eq!(s[0].container.as_deref(), Some("Frame"));
}
