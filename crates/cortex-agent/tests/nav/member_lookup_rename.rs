// name lookup accepts a name the file only uses as a member (`self.x`,
// `obj.m()`, `pkg.F`), and rename never touches a member use that resolves to
// a different def; receiver calls it cannot verify are reported, not renamed.
use cortex_agent::{Agent, EditReport};

const RUST: &str = "struct Counter { n: u32 }\nimpl Counter {\n    fn bump(&mut self) -> u32 { self.n += 1; self.n }\n    fn twice(&mut self) -> u32 { self.bump(); self.bump() }\n}\nstruct Other;\nimpl Other { fn bump(&self) -> u32 { 7 } }\nfn main() {\n    let mut c = Counter { n: 0 };\n    c.bump();\n    let o: Other = Other;\n    o.bump();\n}\n";
const PY: &str = "class Counter:\n    def bump(self):\n        return 1\n\nclass Other:\n    def bump(self):\n        return 7\n\ndef main():\n    c = Counter()\n    c.bump()\n    o = Other()\n    o.bump()\n    make().bump()\n";
const TS: &str = "class Counter {\n  bump(): number { return 1; }\n}\nclass Other {\n  bump(): number { return 7; }\n}\nfunction main(): void {\n  const c: Counter = new Counter();\n  c.bump();\n  const o: Other = new Other();\n  o.bump();\n}\nfunction loose(x) {\n  x.bump();\n}\n";
const GO: &str = "package main\n\ntype Counter struct{}\n\nfunc (c *Counter) Bump() int { return 1 }\n\ntype Other struct{}\n\nfunc (o *Other) Bump() int { return 7 }\n\nfunc main() {\n\tc := &Counter{}\n\tc.Bump()\n\to := &Other{}\n\to.Bump()\n}\n";

fn line_of(src: &str, needle: &str) -> usize {
    src.lines().position(|l| l.contains(needle)).unwrap() + 1
}

#[test]
fn locate_use_finds_a_self_member_use() {
    let mut agent = Agent::new();
    let f = agent.open("t.rs", RUST);
    let line = line_of(RUST, "fn twice");
    let byte = agent.locate_use(f, "bump", Some(line)).unwrap();
    assert!(RUST[byte..].starts_with("bump"), "{byte}");
}

#[test]
fn goto_find_usages_context_work_from_a_member_use() {
    let mut agent = Agent::new();
    let f = agent.open("t.rs", RUST);
    let byte = agent
        .locate_use(f, "bump", Some(line_of(RUST, "fn twice")))
        .unwrap();
    // goto lands on Counter::bump, not Other::bump
    let goto = agent.goto_definition(f, byte);
    assert_eq!(goto.len(), 1, "{goto:?}");
    assert_eq!(goto[0].line, line_of(RUST, "fn bump(&mut"));
    let uses = agent.find_usages(f, byte);
    assert!(uses
        .iter()
        .any(|u| u.line == line_of(RUST, "let mut c") + 1));
    assert!(agent.context(f, byte).is_some());
}

#[test]
fn locate_use_finds_a_receiver_call_in_python_and_go() {
    let mut agent = Agent::new();
    let py = agent.open("a.py", PY);
    assert!(agent
        .locate_use(py, "bump", Some(line_of(PY, "make()")))
        .is_some());
    let go = agent.open("a.go", GO);
    assert!(agent
        .locate_use(go, "Bump", Some(line_of(GO, "c.Bump")))
        .is_some());
}

fn rename_def(src: &str, path: &str, def: &str, name: &str) -> (Agent, EditReport) {
    let mut agent = Agent::new();
    let f = agent.open(path, src);
    let byte = agent.locate_use(f, name, Some(line_of(src, def))).unwrap();
    let report = agent.rename(f, byte, "renamed");
    (agent, report)
}

#[test]
fn rename_leaves_a_same_named_method_on_another_type() {
    let cases = [
        (RUST, "t.rs", "fn bump(&mut", "bump", "o.bump()"),
        (PY, "a.py", "def bump", "bump", "o.bump()"),
        (TS, "a.ts", "bump(): number { return 1", "bump", "o.bump()"),
        (GO, "a.go", "func (c *Counter) Bump", "Bump", "o.Bump()"),
    ];
    for (src, path, def, name, decoy) in cases {
        let (agent, r) = rename_def(src, path, def, name);
        assert!(r.applied, "{path}");
        let f = agent.id_of(path).unwrap();
        assert!(agent.source(f).contains(decoy), "{path}");
    }
}

#[test]
fn rename_reports_unverified_receiver_calls() {
    let cases = [
        (PY, "a.py", "def bump", "bump", "make().bump()"),
        (TS, "a.ts", "bump(): number { return 1", "bump", "x.bump()"),
    ];
    for (src, path, def, name, call) in cases {
        let (agent, r) = rename_def(src, path, def, name);
        assert!(r.applied, "{path}");
        let u = r
            .unverified_uses
            .iter()
            .find(|u| u.snippet.contains(call))
            .unwrap_or_else(|| panic!("{path}: {:?}", r.unverified_uses));
        assert_eq!(u.path, path);
        assert_eq!(u.line, line_of(src, call));
        let f = agent.id_of(path).unwrap();
        assert!(agent.source(f).contains(call), "left unchanged");
    }
}

#[test]
fn rename_with_no_unverified_uses_reports_none() {
    let (_, r) = rename_def(RUST, "t.rs", "fn bump(&mut", "bump");
    assert!(r.unverified_uses.is_empty(), "{:?}", r.unverified_uses);
}

#[test]
fn rename_from_a_member_use_renames_the_target() {
    let mut agent = Agent::new();
    let f = agent.open("t.rs", RUST);
    let byte = agent
        .locate_use(f, "bump", Some(line_of(RUST, "fn twice")))
        .unwrap();
    let r = agent.rename(f, byte, "renamed");
    assert!(r.applied);
    let src = agent.source(f);
    assert!(src.contains("fn renamed(&mut"), "{src}");
    assert!(src.contains("o.bump()"), "{src}");
}
