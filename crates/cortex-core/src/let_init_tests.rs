//! the `module` markers a rust receiver gets from its let initializer, read
//! off the real tags extraction of inline source.

use ropey::Rope;

use crate::lang::Lang;
use crate::let_init::{parse_init, recv_name, InitSpec};
use crate::symbols::{extract, TagsQuery};
use crate::types::SymbolRole;

/// The `module` of every member ref in `src`, in source order.
fn marks(src: &str) -> Vec<Option<String>> {
    let lang = Lang::Rust;
    let language = lang.ts_language();
    let tags = format!(
        "{}{}",
        lang.tags_query(),
        crate::member_refs::extra_patterns(lang)
    );
    let query = TagsQuery::new(&language, &tags).unwrap();
    let mut parser = tree_sitter::Parser::new();
    parser.set_language(&language).unwrap();
    let tree = parser.parse(src, None).unwrap();
    let mut syms = extract(&query, &tree, &Rope::from_str(src), 0, lang);
    syms.retain(|s| s.role == SymbolRole::MemberRef && s.name == "go");
    syms.sort_by_key(|s| s.start_byte);
    syms.into_iter().map(|s| s.module).collect()
}

/// The marker of the only member ref in `body`, written inside `fn f() { }`.
fn one(body: &str) -> Option<String> {
    let got = marks(&format!("fn f() {{ {body} }}"));
    assert_eq!(got.len(), 1, "{got:?}");
    got.into_iter().next().unwrap()
}

fn some(s: &str) -> Option<String> {
    Some(s.to_string())
}

#[test]
fn assoc_call_gets_a_marker() {
    assert_eq!(
        one("let x = Foo::new(); x.go();"),
        some("recv:x init:a:Foo::new|")
    );
    assert_eq!(
        one("let x = a::b::Foo::new(); x.go();"),
        some("recv:x init:a:a::b::Foo::new|")
    );
}

#[test]
fn unwrap_expect_and_try_are_layers() {
    assert_eq!(
        one("let x = Foo::new().unwrap(); x.go();"),
        some("recv:x init:a:Foo::new|u")
    );
    assert_eq!(
        one("let x = Foo::new().expect(\"no\"); x.go();"),
        some("recv:x init:a:Foo::new|u")
    );
    assert_eq!(
        one("let x = Foo::new()?; x.go();"),
        some("recv:x init:a:Foo::new|?")
    );
    assert_eq!(
        one("let x = Foo::new()?.unwrap(); x.go();"),
        some("recv:x init:a:Foo::new|u?")
    );
}

#[test]
fn references_and_parens_leave_no_layer() {
    assert_eq!(
        one("let x = &mut Foo::new(); x.go();"),
        some("recv:x init:a:Foo::new|")
    );
    assert_eq!(
        one("let x = (&Foo::new()); x.go();"),
        some("recv:x init:a:Foo::new|")
    );
}

#[test]
fn free_call_gets_a_marker() {
    assert_eq!(one("let x = make(); x.go();"), some("recv:x init:f:make|"));
}

#[test]
fn struct_literals_stay_with_the_binding_typer() {
    // the bindings query already types `let x = Foo { .. }`, and a declared
    // or inferred type wins, so no init marker is produced
    assert_eq!(one("let x = Foo { a: 1 }; x.go();"), None);
}

#[test]
fn self_head_is_the_impl_type() {
    let got = marks("impl Foo { fn mk() { let x = Self::new(); x.go(); } }");
    assert_eq!(got, vec![some("recv:x init:a:Foo::new|")]);
    assert_eq!(one("let x = Self::new(); x.go();"), some("recv:x"));
}

#[test]
fn rebinds_follow_two_links() {
    let two = "let a = Foo::new(); let b = a; let c = b; c.go();";
    assert_eq!(one(two), some("recv:c init:a:Foo::new|"));
    let three = "let a = Foo::new(); let b = a; let c = b; let d = c; d.go();";
    assert_eq!(one(three), some("recv:d"));
    assert_eq!(
        one("let a = Foo::new(); let b = a.unwrap(); b.go();"),
        some("recv:b init:a:Foo::new|u")
    );
    assert_eq!(one("let b = a; b.go();"), some("recv:b"));
    assert_eq!(one("let a = 5; let b = a; b.go();"), some("recv:b"));
}

#[test]
fn untypable_initializers_get_no_marker() {
    for body in [
        "let x = 5; x.go();",
        "let x = foo.bar(); x.go();",
        "let x = Foo::new().build(); x.go();",
        "let x = Foo::<T>::new(); x.go();",
        "let x = util::make(); x.go();",
        "let x = || 1; x.go();",
        "let x = a.b; x.go();",
        "let x = vec![1]; x.go();",
        "let x = Foo::new(); let x = 5; x.go();",
    ] {
        assert_eq!(one(body), some("recv:x"), "{body}");
    }
}

#[test]
fn a_declared_type_wins() {
    assert_eq!(one("let x: Foo = Foo::new(); x.go();"), None);
}

#[test]
fn later_binders_shadow_the_let() {
    for body in [
        "let x = Foo::new(); let x = 5; x.go();",
        "let x = Foo::new(); let (x, y) = t; x.go();",
        "let x = Foo::new(); let x; x.go();",
        "let x = Foo::new(); for x in v { x.go(); }",
        "let x = Foo::new(); match t { Some(x) => x.go(), None => {} }",
        "let x = Foo::new(); if let Some(x) = t { x.go(); }",
        "let x = Foo::new(); let c = |x| x.go();",
    ] {
        let got = marks(&format!("fn f() {{ {body} }}"));
        assert!(
            got.iter().all(|m| m.as_deref() == Some("recv:x")),
            "{body}: {got:?}"
        );
    }
    let param = marks("fn f(x: u8) { let g = |x| 1; let y = Foo::new(); y.go(); }");
    assert_eq!(param, vec![some("recv:y init:a:Foo::new|")]);
}

#[test]
fn a_shadowing_binder_in_a_finished_scope_does_not_leak() {
    assert_eq!(
        one("let x = Foo::new(); { let x = Bar::new(); } x.go();"),
        some("recv:x init:a:Foo::new|")
    );
    assert_eq!(
        one("let x = Foo::new(); for x in v {} x.go();"),
        some("recv:x init:a:Foo::new|")
    );
}

#[test]
fn rebind_chain_checks_shadows_between_its_lets() {
    assert_eq!(
        one("let a = Foo::new(); let a = 5; let b = a; b.go();"),
        some("recv:b")
    );
    assert_eq!(
        one("let a = Foo::new(); let b = a; let a = 5; b.go();"),
        some("recv:b init:a:Foo::new|")
    );
}

#[test]
fn inner_let_wins_in_its_block() {
    assert_eq!(
        one("let x = Foo::new(); { let x = Bar::new(); x.go(); }"),
        some("recv:x init:a:Bar::new|")
    );
}

#[test]
fn macro_token_receivers_are_typed() {
    assert_eq!(
        one("let x = Foo::new(); println!(\"{}\", x.go());"),
        some("recv:x init:a:Foo::new|")
    );
}

#[test]
fn an_outer_fns_let_is_not_seen_in_a_nested_fn() {
    assert_eq!(
        one("let x = Foo::new(); fn inner() { x.go(); }"),
        some("recv:x")
    );
}

#[test]
fn recv_name_cuts_at_the_first_space() {
    assert_eq!(recv_name(Some("recv:x init:a:Foo::new|")), Some("x"));
    assert_eq!(recv_name(Some("recv:x")), Some("x"));
    assert_eq!(recv_name(Some("self")), None);
    assert_eq!(recv_name(None), None);
}

#[test]
fn parse_init_reads_the_marker_back() {
    assert_eq!(
        parse_init(Some("recv:x init:a:a::Foo::new|u?")),
        Some(InitSpec {
            kind: 'a',
            path: "a::Foo::new".to_string(),
            layers: "u?".to_string()
        })
    );
    assert_eq!(parse_init(Some("recv:x")), None);
    assert_eq!(parse_init(None), None);
}
