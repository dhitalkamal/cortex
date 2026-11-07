// the shared binding memo must never change an answer
use super::Engine;
use crate::types::{FileId, Symbol, SymbolRole};

// every member use resolves the same with and without the memo
fn same_either_way(path: &str, src: &str) {
    let mut e = Engine::new();
    e.open(path, src);
    let mut uses: Vec<(FileId, usize)> = e
        .graph
        .symbols()
        .filter(|s| s.role == SymbolRole::MemberRef)
        .map(|s| (s.file, s.start_byte))
        .collect();
    uses.sort();
    assert!(uses.len() >= 3, "{path}: fixture too thin");
    let key = |v: Vec<Symbol>| -> Vec<(FileId, usize)> {
        v.iter().map(|s| (s.file, s.start_byte)).collect()
    };
    let plain: Vec<_> = uses
        .iter()
        .map(|&(f, b)| key(e.resolve_method_call(f, b)))
        .collect();
    e.memo_begin();
    let memo: Vec<_> = uses
        .iter()
        .map(|&(f, b)| key(e.resolve_method_call(f, b)))
        .collect();
    e.memo_end();
    assert_eq!(plain, memo, "{path}");
    assert!(
        plain.iter().any(|v| !v.is_empty()),
        "{path}: nothing resolved"
    );
}

#[test]
fn memo_matches_plain_resolution() {
    same_either_way(
        "a.rs",
        "struct C;\nimpl C {\n    fn new() -> C { C }\n    fn go(&self) -> C { C }\n    fn run(&self) {}\n}\nfn f(c: &C) {\n    c.go().run();\n    let d = C::new();\n    d.run();\n}\n",
    );
    same_either_way(
        "a.py",
        "class P:\n    def a(self):\n        pass\n\ndef g(q: P):\n    q.a()\n    p = P()\n    p.a()\n    p.a()\n",
    );
    same_either_way(
        "a.ts",
        "class K {\n  s() {}\n}\nfunction h(k: K) {\n  k.s();\n  const j = new K();\n  j.s();\n  j.s();\n}\n",
    );
    same_either_way(
        "a.go",
        "package main\n\ntype S struct{}\n\nfunc (s *S) Go() {}\n\nfunc h(s *S) {\n\ts.Go()\n\tvar t *S\n\tt.Go()\n\tt.Go()\n}\n",
    );
}

#[test]
fn memo_is_off_after_callers() {
    let mut e = Engine::new();
    let f = e.open(
        "a.rs",
        "struct C;\nimpl C { fn run(&self) {} }\nfn f(c: &C) { c.run(); }\n",
    );
    e.callers(f, "run");
    assert!(e.binds_memo.lock().unwrap().is_none());
}
