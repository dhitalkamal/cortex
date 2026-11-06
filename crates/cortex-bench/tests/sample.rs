use cortex_bench::model::{Role, Site};
use cortex_bench::sample::{pick, sites};

fn find<'a>(all: &'a [Site], name: &str, line: usize) -> &'a Site {
    all.iter()
        .find(|s| s.name == name && s.pos.line == line)
        .unwrap_or_else(|| panic!("no site {name} on line {line}"))
}

#[test]
fn fn_decl_and_call_with_exact_positions() {
    let src = "fn foo() {}\nfn main() {\n    foo();\n}\n";
    let all = sites("src/a.rs", src);
    let decl = find(&all, "foo", 1);
    assert_eq!(decl.role, Role::Decl);
    assert_eq!((decl.pos.line, decl.pos.col, decl.byte), (1, 4, 3));
    assert_eq!(decl.pos.path, "src/a.rs");
    let call = find(&all, "foo", 3);
    assert_eq!(call.role, Role::Ref);
    assert_eq!((call.pos.line, call.pos.col, call.byte), (3, 5, 28));
    assert!(!call.in_macro);
}

#[test]
fn struct_and_field_roles() {
    let src = "struct P { f: u32 }\nfn g(p: P) -> u32 { p.f }\n";
    let all = sites("a.rs", src);
    assert_eq!(find(&all, "P", 1).role, Role::Decl);
    assert_eq!(find(&all, "f", 1).role, Role::Decl);
    assert_eq!(find(&all, "P", 2).role, Role::Ref);
    assert_eq!(find(&all, "f", 2).role, Role::Ref);
}

#[test]
fn bindings_are_decl_including_destructured_ones() {
    let src = "fn f(a: u32) {\n    let x = 1;\n    let mut y = 2;\n    let (p, q) = (x, y);\n}\n";
    let all = sites("a.rs", src);
    assert_eq!(find(&all, "a", 1).role, Role::Decl);
    assert_eq!(find(&all, "x", 2).role, Role::Decl);
    assert_eq!(find(&all, "y", 3).role, Role::Decl);
    assert_eq!(find(&all, "p", 4).role, Role::Decl);
    assert_eq!(find(&all, "q", 4).role, Role::Decl);
}

// a lowercase name in any pattern binds a variable (rust-analyzer's goto on
// it lands on itself); a capitalized one names a const or variant
#[test]
fn pattern_bindings_everywhere_are_decl() {
    let src = "fn f(o: Option<u32>, v: Vec<(u32, u32)>) {\n\
\x20   if let Some(s) = o {}\n\
\x20   match o { Some(m) | Some(m) => {} None => {} }\n\
\x20   for (i, (j, k)) in v.iter().enumerate() {}\n\
\x20   let P { r, t: u, .. } = P::new();\n\
\x20   let [first, ref mut rest @ ..] = [1, 2];\n\
\x20   while let Some(w) = o {}\n\
}\n";
    let all = sites("a.rs", src);
    for (n, line) in [
        ("s", 2),
        ("m", 3),
        ("i", 4),
        ("j", 4),
        ("k", 4),
        ("r", 5),
        ("u", 5),
        ("first", 6),
        ("rest", 6),
        ("w", 7),
    ] {
        assert_eq!(find(&all, n, line).role, Role::Decl, "{n}");
    }
    // the variant, the struct path and a field name are not bindings
    assert_eq!(find(&all, "Some", 2).role, Role::Ref);
    assert_eq!(find(&all, "None", 3).role, Role::Ref);
    assert_eq!(find(&all, "t", 5).role, Role::Ref);
}

#[test]
fn closure_and_wrapped_patterns() {
    let src = "fn f(mut a: u32, &b: &u32) { let c = |z, mut w| z; }\n";
    let all = sites("a.rs", src);
    for n in ["a", "b", "z", "w"] {
        let s = all.iter().find(|s| s.name == n).unwrap();
        assert_eq!(s.role, Role::Decl, "{n}");
    }
    let last_z = all.iter().rfind(|s| s.name == "z").unwrap();
    assert_eq!(last_z.role, Role::Ref);
}

#[test]
fn generics_decl_vs_use() {
    let src = "fn f<T>(t: T) {}\n";
    let all = sites("a.rs", src);
    let ts: Vec<_> = all.iter().filter(|s| s.name == "T").collect();
    assert_eq!(ts.len(), 2);
    assert_eq!(ts[0].role, Role::Decl);
    assert_eq!(ts[1].role, Role::Ref);
}

#[test]
fn other_decl_kinds() {
    let src = "enum E { A }\ntrait Tr { type At; fn g(); }\nconst C: u8 = 1;\nstatic S: u8 = 1;\nmod m {}\ntype Al = u8;\nunion U { a: u8 }\nmacro_rules! mm { () => {} }\n";
    let all = sites("a.rs", src);
    for (n, l) in [
        ("E", 1),
        ("A", 1),
        ("Tr", 2),
        ("At", 2),
        ("g", 2),
        ("C", 3),
        ("S", 4),
        ("m", 5),
        ("Al", 6),
        ("U", 7),
        ("a", 7),
        ("mm", 8),
    ] {
        assert_eq!(find(&all, n, l).role, Role::Decl, "{n}");
    }
}

#[test]
fn macro_and_attribute_sites_flagged() {
    let src = "#[derive(Debug)]\nstruct S;\nfn f(x: u32) { println!(\"{}\", x); }\n";
    let all = sites("a.rs", src);
    assert!(find(&all, "derive", 1).in_macro);
    assert!(find(&all, "Debug", 1).in_macro);
    let macro_x = all.iter().rfind(|s| s.name == "x").unwrap();
    assert!(macro_x.in_macro);
    let param_x = all.iter().find(|s| s.name == "x").unwrap();
    assert!(!param_x.in_macro);
    assert!(!find(&all, "S", 2).in_macro);
}

#[test]
fn underscore_skipped() {
    let all = sites("a.rs", "fn f() { let _ = 1; let _y = 2; }\n");
    assert!(all.iter().all(|s| s.name != "_"));
    assert!(all.iter().any(|s| s.name == "_y"));
}

#[test]
fn col_counts_bytes() {
    let src = "fn f() { let s = \"\u{e9}\"; let zed = 1; }\n";
    let all = sites("a.rs", src);
    let z = all.iter().find(|s| s.name == "zed").unwrap();
    let off = src.find("zed").unwrap();
    assert_eq!(z.byte, off);
    assert_eq!(z.pos.col, off + 1);
    assert!(z.pos.col > src.chars().position(|c| c == 'z').unwrap() + 1);
}

fn many(n: usize) -> Vec<Site> {
    let src: String = (0..n).map(|i| format!("fn f{i}() {{}}\n")).collect();
    sites("a.rs", &src)
}

#[test]
fn pick_deterministic_and_seed_sensitive() {
    let all = many(80);
    let a = pick(&all, 10, 7);
    assert_eq!(a, pick(&all, 10, 7));
    assert_eq!(a.len(), 10);
    assert_ne!(a, pick(&all, 10, 8));
}

// a site's draw depends on itself only: taking one candidate out of the pool
// changes at most one pick, so reclassifying a few sites does not reshuffle
// the whole sample and before/after numbers stay comparable
#[test]
fn pick_is_stable_when_the_pool_changes() {
    let all = many(200);
    let a = pick(&all, 40, 3);
    for drop in [0, 57, 150, 199] {
        let fewer: Vec<_> = all
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != drop)
            .map(|(_, s)| s.clone())
            .collect();
        let b = pick(&fewer, 40, 3);
        let lost = a.iter().filter(|s| !b.contains(s)).count();
        assert!(lost <= 1, "dropping {drop} changed {lost} picks");
    }
}

#[test]
fn pick_sorted_unique_and_saturates() {
    let all = many(60);
    let a = pick(&all, 25, 1);
    let keys: Vec<_> = a.iter().map(|s| s.pos.clone()).collect();
    let mut sorted = keys.clone();
    sorted.sort();
    sorted.dedup();
    assert_eq!(keys, sorted);
    let every = pick(&all, 1000, 1);
    assert_eq!(every.len(), all.len());
    assert_eq!(every, pick(&all, all.len(), 99));
    assert!(pick(&all, 0, 1).is_empty());
}

#[test]
fn imports_name_at_accepts_explicit_imports_even_multi_line() {
    use cortex_bench::sample::imports_name_at;
    let src = "use termcolor::{\n    ColorSpec, NoColor,\n};\npub(crate) use a::Thing as Alias;\n";
    // NoColor on line 2, inside a multi-line use group
    assert!(imports_name_at(src, 2, 16, "NoColor"));
    assert!(imports_name_at(src, 4, 28, "Alias"));
    // right place, wrong name
    assert!(!imports_name_at(src, 2, 5, "NoColor"));
}

#[test]
fn imports_name_at_rejects_globs_and_non_imports() {
    use cortex_bench::sample::imports_name_at;
    let src = "use self::SummaryKind::*;\nfn f() { let NoColor = 1; }\n";
    // a glob answer points at `self`, never at the queried name
    assert!(!imports_name_at(src, 1, 5, "Ok"));
    assert!(!imports_name_at(src, 2, 14, "NoColor"));
    // out of range is false, not a panic
    assert!(!imports_name_at(src, 99, 1, "x"));
}
