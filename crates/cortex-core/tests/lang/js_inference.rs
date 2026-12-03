// type-aware resolution for JavaScript. JS has no type annotations, so the only
// inference source is construction: `new Config()` types a value, and a method
// call on it resolves. return-type-driven chains (which need annotations) do not
// apply. reuses the TS node kinds.
use cortex_core::Engine;

#[test]
fn js_resolves_method_on_constructed_value() {
    let src = "class Config {\n\
\x20   level() { return 0; }\n\
}\n\
function f() {\n\
\x20   const c = new Config();\n\
\x20   return c.level();\n\
}\n";
    let mut engine = Engine::new();
    let file = engine.open("t.js", src);
    let at = src.find("c.level()").unwrap();

    // const c = new Config() -> c: Config.
    assert_eq!(engine.type_of(file, "c", at).as_deref(), Some("Config"));

    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].name, "level");
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}

#[test]
fn js_resolves_method_on_direct_construction() {
    let src = "class Config {\n\
\x20   level() { return 0; }\n\
}\n\
function f() { return new Config().level(); }\n";
    let mut engine = Engine::new();
    let file = engine.open("t.js", src);

    let call = src.rfind("level").unwrap() + 1;
    let target = engine.resolve_method_call(file, call);
    assert_eq!(target.len(), 1);
    assert_eq!(target[0].container.as_deref(), Some("Config"));
}
