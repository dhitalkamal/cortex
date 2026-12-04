use cortex_core::{Engine, Intent};

#[test]
fn unresolved_references_become_diagnostics() {
    let mut engine = Engine::new();
    engine.open(
        "d.rs",
        "fn helper() -> i32 { 0 }\nfn main() { helper(); ghost(); }\n",
    );

    let diags = engine.graph().diagnostics();
    assert_eq!(diags.len(), 1);
    assert!(diags[0].message.contains("ghost"));

    // Defining `ghost` clears the diagnostic — recomputed from the live graph.
    let file = engine.id_of("d.rs").unwrap();
    let end = engine.text(file).len();
    engine.apply(Intent::Edit {
        file,
        start: end,
        old_end: end,
        text: "fn ghost() {}\n".into(),
    });
    assert_eq!(engine.graph().diagnostics().len(), 0);
}

#[test]
fn builtin_names_are_not_flagged_unresolved() {
    let mut engine = Engine::new();
    // `Option`/`Vec` are std/prelude (not indexed); `ghost` is a real problem.
    engine.open("b.rs", "fn f() -> Option<Vec<i32>> { ghost() }\n");
    let diags = engine.graph().diagnostics();
    assert!(!diags.iter().any(|d| d.message.contains("Option")));
    assert!(!diags.iter().any(|d| d.message.contains("Vec")));
    assert!(diags.iter().any(|d| d.message.contains("ghost")));
}

#[test]
fn quick_fix_creates_the_missing_function() {
    let mut engine = Engine::new();
    let f = engine.open("q.rs", "fn main() { ghost(); }\n");
    assert_eq!(engine.graph().diagnostics().len(), 1);

    let byte = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.name == "ghost")
        .unwrap()
        .start_byte;
    let fixes = engine.quick_fixes(f, byte);
    assert_eq!(fixes.len(), 1);
    assert!(fixes[0].title.contains("Create function `ghost`"));

    engine.apply(fixes[0].to_intent());
    assert!(engine.text(f).contains("fn ghost()"));
    assert_eq!(engine.graph().diagnostics().len(), 0);
}

#[test]
fn unused_nested_function_is_flagged_and_removable() {
    let src = "fn main() -> i32 {\n    fn dead() -> i32 { 0 }\n    helper()\n}\nfn helper() -> i32 { 1 }\n";
    let mut engine = Engine::new();
    let f = engine.open("u.rs", src);

    let diags = engine.graph().diagnostics();
    assert!(diags
        .iter()
        .any(|d| d.message.contains("unused") && d.message.contains("dead")));

    let dead = engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.name == "dead")
        .unwrap();
    let fixes = engine.quick_fixes(f, dead.start_byte);
    assert!(fixes
        .iter()
        .any(|x| x.title.contains("Remove unused `dead`")));

    engine.apply(fixes[0].to_intent());
    assert!(!engine.text(f).contains("dead"));
    assert!(!engine
        .graph()
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("dead")));
}

#[test]
fn unused_parameter_is_flagged_in_free_functions() {
    let mut engine = Engine::new();
    engine.open(
        "p.rs",
        "fn f(used: i32, dead: i32) -> i32 { used }\n\
         fn g(_ignored: i32) -> i32 { 0 }\n\
         struct S {}\nimpl S { fn m(&self, unused: i32) -> i32 { 0 } }\n",
    );
    let diags = engine.diagnostics();
    // `dead` is never referenced in f's body -> flagged.
    assert!(diags.iter().any(|d| d.message == "unused parameter `dead`"));
    // `used` is referenced; `_ignored` opts out; a method param is exempt
    // (it may be constrained by a trait signature).
    assert!(!diags.iter().any(|d| d.message.contains("`used`")));
    assert!(!diags.iter().any(|d| d.message.contains("_ignored")));
    assert!(!diags.iter().any(|d| d.message.contains("`unused`")));
}

#[test]
fn duplicate_definition_is_flagged() {
    let mut engine = Engine::new();
    engine.open("d.rs", "fn foo() -> i32 { 0 }\nfn foo() -> i32 { 1 }\n");
    let diags = engine.graph().diagnostics();
    // Exactly one flag (the second `foo`), not both.
    let dups: Vec<_> = diags
        .iter()
        .filter(|d| d.message.contains("duplicate definition") && d.message.contains("foo"))
        .collect();
    assert_eq!(dups.len(), 1);

    // Same method name in two different impls is NOT a duplicate.
    let mut ok = Engine::new();
    ok.open(
        "m.rs",
        "struct A {}\nstruct B {}\nimpl A { fn go(&self) {} }\nimpl B { fn go(&self) {} }\n",
    );
    assert!(!ok
        .graph()
        .diagnostics()
        .iter()
        .any(|d| d.message.contains("duplicate")));
}

#[test]
fn import_shadowed_by_local_definition_is_flagged() {
    let mut engine = Engine::new();
    engine.open("a.rs", "fn helper() -> i32 { 0 }\n");
    engine.open(
        "b.rs",
        "use crate::helper;\nfn helper() -> i32 { 1 }\nfn run() -> i32 { helper() }\n",
    );
    let diags = engine.graph().diagnostics();
    // The import is shadowed by the local `helper`, and reported as such —
    // not (also) as merely "unused".
    assert!(diags
        .iter()
        .any(|d| d.message.contains("shadowed") && d.message.contains("helper")));
    assert!(!diags
        .iter()
        .any(|d| d.message.contains("unused import") && d.message.contains("helper")));
}

#[test]
fn unused_import_is_flagged_and_removable() {
    let mut engine = Engine::new();
    engine.open("a.rs", "fn helper() -> i32 { 0 }\n");
    let b = engine.open(
        "b.rs",
        "use crate::helper;\nuse crate::extra;\nfn compute() -> i32 { helper() }\n",
    );

    let diags = engine.graph().diagnostics();
    assert!(diags
        .iter()
        .any(|d| d.message.contains("unused import") && d.message.contains("extra")));
    // `helper` import is used (compute calls it cross-file), so it is not flagged.
    assert!(!diags.iter().any(|d| d.message.contains("helper")));

    let imp = engine
        .graph()
        .imports_named("extra")
        .into_iter()
        .find(|i| i.file == b)
        .unwrap();
    let fixes = engine.quick_fixes(b, imp.start_byte);
    assert!(fixes
        .iter()
        .any(|f| f.title.contains("Remove unused import `extra`")));

    engine.apply(fixes[0].to_intent());
    assert!(!engine.text(b).contains("extra"));
    assert!(engine.graph().diagnostics().is_empty());
}
