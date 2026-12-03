// callers must find calls made through typed receivers (params, locals,
// constructor-assigned locals), matching what callees reports, and the
// callees -> callers invariant must hold over a multi-function fixture.
use cortex_core::{Engine, Symbol};

fn names(v: Vec<Symbol>) -> Vec<String> {
    let mut out: Vec<String> = v.into_iter().map(|s| s.name).collect();
    out.sort();
    out
}

fn open(path: &str, src: &str) -> (Engine, u32) {
    let mut engine = Engine::new();
    let f = engine.open(path, src);
    (engine, f)
}

const RS: &str = "struct Config;\nimpl Config {\n    fn validate(&self) {}\n    fn new() -> Config { Config }\n}\nstruct Other;\nimpl Other {\n    fn validate(&self) {}\n}\nfn run(cfg: &Config) {\n    cfg.validate();\n}\nfn local() {\n    let c = Config::new();\n    c.validate();\n}\nfn unrelated(o: &Other) {\n    o.validate();\n}\n";

#[test]
fn rust_param_and_local_receivers() {
    let (e, f) = open("a.rs", RS);
    let line = RS.lines().position(|l| l.contains("fn validate")).unwrap() + 1;
    let got = names(e.callers_at(f, "validate", Some(line)));
    assert_eq!(got, vec!["local", "run"]);
}

#[test]
fn go_param_receiver() {
    let src = "package main\n\ntype Server struct{}\n\nfunc (s *Server) Start() {}\n\nfunc handle(s *Server) {\n\ts.Start()\n}\n";
    let (e, f) = open("m.go", src);
    assert_eq!(names(e.callers(f, "Start")), vec!["handle"]);
}

#[test]
fn ts_param_receiver() {
    let src = "class Client {\n  send() {}\n}\nfunction f(c: Client) {\n  c.send();\n}\n";
    let (e, f) = open("a.ts", src);
    assert_eq!(names(e.callers(f, "send")), vec!["f"]);
}

#[test]
fn python_constructor_local_receiver() {
    let src = "class Parser:\n    def parse(self):\n        pass\n\ndef go():\n    p = Parser()\n    p.parse()\n";
    let (e, f) = open("a.py", src);
    assert_eq!(names(e.callers(f, "parse")), vec!["go"]);
}

// for every function F and every callee M it lists, callers(M) lists F
fn check_invariant(path: &str, src: &str) {
    let (e, f) = open(path, src);
    let mut defs: Vec<Symbol> = e
        .graph()
        .definitions()
        .into_iter()
        .filter(|d| d.file == f)
        .collect();
    defs.sort_by_key(|d| d.start_byte);
    let mut checked = 0;
    for d in &defs {
        let line = e.line_of(f, d.start_byte).map(|(l, _, _)| l + 1);
        for m in e.callees_at(f, &d.name, line) {
            let mline = e.line_of(m.file, m.start_byte).map(|(l, _, _)| l + 1);
            let callers = e.callers_at(m.file, &m.name, mline);
            assert!(
                callers.iter().any(|c| c.start_byte == d.start_byte),
                "{path}: callees({}) lists {} but callers misses it",
                d.name,
                m.name
            );
            checked += 1;
        }
    }
    assert!(checked >= 2, "{path}: fixture too thin ({checked})");
}

#[test]
fn callees_imply_callers_rust() {
    check_invariant("a.rs", RS);
}

#[test]
fn callees_imply_callers_go() {
    let src = "package main\n\ntype Server struct{}\n\nfunc (s *Server) Start() {}\nfunc (s *Server) Stop() {}\n\nfunc handle(s *Server) {\n\ts.Start()\n\ts.Stop()\n}\n\nfunc boot() {\n\tsv := &Server{}\n\tsv.Start()\n}\n";
    check_invariant("m.go", src);
}

#[test]
fn callees_imply_callers_ts_and_py() {
    let ts = "class Client {\n  send() {}\n  close() {}\n}\nfunction f(c: Client) {\n  c.send();\n  c.close();\n}\nfunction g() {\n  const c = new Client();\n  c.send();\n}\n";
    check_invariant("a.ts", ts);
    let py = "class Parser:\n    def parse(self):\n        pass\n    def done(self):\n        pass\n\ndef go():\n    p = Parser()\n    p.parse()\n    p.done()\n\ndef two(q: Parser):\n    q.parse()\n";
    check_invariant("a.py", py);
}
