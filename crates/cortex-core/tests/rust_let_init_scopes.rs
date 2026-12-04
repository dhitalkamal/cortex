//! scope guards for let-initializer receivers: a same-named type in another
//! module, or a return path that leaves the project (std, an outside crate, an
//! associated-type path), must never produce a wrong exact edge.
use cortex_core::{Engine, FileId, Symbol};

// (exact labels, possible labels) of the member use under test
type Probe = (Vec<String>, Vec<String>);

struct Project {
    engine: Engine,
    files: Vec<(FileId, &'static str)>,
}

impl Project {
    fn new(sources: &[(&'static str, &str)]) -> Project {
        let mut engine = Engine::new();
        let files = sources
            .iter()
            .map(|(path, src)| (engine.open(path, src), *path))
            .collect();
        Project { engine, files }
    }

    fn label(&self, d: &Symbol) -> String {
        let path = self.files.iter().find(|(id, _)| *id == d.file).unwrap().1;
        format!(
            "{path}:{:?}:{}",
            d.kind,
            d.container.clone().unwrap_or_default()
        )
    }

    // the use is the first "recv.name" in the first file
    fn probe(&self, text: &str, src: &str) -> Probe {
        let dot = text.find('.').unwrap();
        let name = &text[dot + 1..];
        let pos = src.find(text).unwrap() + dot + 1;
        let lib = self.files[0].0;
        let pick = |possible: bool| {
            let mut out: Vec<String> = self
                .engine
                .graph()
                .definitions()
                .iter()
                .filter(|d| d.name == name)
                .filter(|d| {
                    let uses = if possible {
                        self.engine.graph().possible_usages(d)
                    } else {
                        self.engine.graph().usages(d)
                    };
                    uses.iter()
                        .any(|u| u.file == lib && u.start_byte == pos && u.name == name)
                })
                .map(|d| self.label(d))
                .collect();
            out.sort();
            out
        };
        (pick(false), pick(true))
    }
}

fn lib_probe(lib: &str, use_text: &str) -> Probe {
    Project::new(&[("src/lib.rs", lib)]).probe(use_text, lib)
}

fn lib_alpha() -> Probe {
    (vec!["src/lib.rs:Method:Alpha".into()], vec![])
}

#[test]
fn same_name_type_in_another_module_is_not_reached() {
    let lib = "\
pub mod other;
pub struct Alpha;
impl Alpha { pub fn new() -> Alpha { Alpha } pub fn go(&self) {} }
pub fn f4() { let z = Alpha::new(); z.go(); }
";
    let other = "pub struct Alpha;\nimpl Alpha { pub fn go(&self) {} }\n";
    let two = Project::new(&[("src/lib.rs", lib), ("src/other.rs", other)]);
    let (exact, _) = two.probe("z.go", lib);
    assert_eq!(exact, vec!["src/lib.rs:Method:Alpha".to_string()]);
}

#[test]
fn single_type_named_alpha_stays_exact() {
    let lib = "\
pub struct Alpha;
impl Alpha { pub fn new() -> Alpha { Alpha } pub fn go(&self) {} }
pub fn f4() { let z = Alpha::new(); z.go(); }
";
    assert_eq!(lib_probe(lib, "z.go"), lib_alpha());
}

#[test]
fn external_return_path_does_not_reach_project_type() {
    let std_io = "\
pub struct Error;
impl Error { pub fn kind(&self) {} }
pub fn mk_err() -> std::io::Error { todo!() }
pub fn f3() { let e = mk_err(); e.kind(); }
";
    let outside = std_io.replace("std::io::Error", "serde_json::Error");
    let exact = |src: &str| lib_probe(src, "e.kind").0;
    assert_eq!(
        (exact(std_io), exact(&outside)),
        (Vec::<String>::new(), Vec::<String>::new())
    );
}

#[test]
fn assoc_type_return_path_stays_without_exact_edge() {
    let lib = "\
pub struct Alpha;
impl Alpha {
    pub fn make() -> Self::Output { todo!() }
    pub fn go(&self) {}
}
pub fn f() { let a = Alpha::make(); a.go(); }
";
    let qualified = lib.replace("Self::Output", "<Self as Tr>::Out");
    let exact = |src: &str| lib_probe(src, "a.go").0;
    assert_eq!(
        (exact(lib), exact(&qualified)),
        (Vec::<String>::new(), Vec::<String>::new())
    );
}

#[test]
fn project_path_return_stays_exact() {
    let lib = "\
pub struct Alpha;
impl Alpha { pub fn go(&self) {} }
pub fn mk() -> crate::Alpha { Alpha }
pub fn f() { let a = mk(); a.go(); }
";
    assert_eq!(lib_probe(lib, "a.go"), lib_alpha());
}
