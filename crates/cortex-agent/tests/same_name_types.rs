// a member use whose receiver type was inferred by name must not reach a
// same-named type the use cannot see. just has `Interpreter<T>` in src and
// an unrelated `Interpreter<'a>` in tests/json.rs: `shell.command` used to
// list both fields.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const LIB: &str = "mod interpreter;\nmod run;\nmod settings;\nmod cmd;\n";

const INTERP: &str = "\
use crate::cmd::Cmd;
pub(crate) struct Interpreter<T> {
    pub(crate) command: Cmd,
    pub(crate) arguments: Vec<T>,
}
";

// methods may live in an impl in another file than the struct
const RUN: &str = "\
use crate::interpreter::Interpreter;
impl<T> Interpreter<T> {
    pub(crate) fn run(&self) {}
}
";

const CMD: &str = "\
pub(crate) struct Cmd;
impl Cmd {
    pub(crate) fn go(&self) {}
}
";

const SETTINGS: &str = "\
use crate::interpreter::Interpreter;
pub(crate) struct Settings {
    pub(crate) shell: Interpreter<String>,
}
fn read(i: &Interpreter<String>, s: &Settings) {
    let _ = &i.command;
    i.run();
    s.shell.command.go();
}
";

// the unrelated test-side type, with the same member names
const JSON: &str = "\
struct Interpreter<'a> {
    arguments: Vec<&'a str>,
    command: Other,
}
struct Other;
impl Other {
    fn go(&self) {}
}
impl<'a> Interpreter<'a> {
    fn run(&self) {}
}
fn local(i: Interpreter) {
    let _ = &i.command;
}
";

fn proj() -> Proj {
    Proj::new(&[
        (
            "Cargo.toml",
            "[package]\nname = \"j\"\nversion = \"0.1.0\"\n",
        ),
        ("src/lib.rs", LIB),
        ("src/interpreter.rs", INTERP),
        ("src/run.rs", RUN),
        ("src/cmd.rs", CMD),
        ("src/settings.rs", SETTINGS),
        ("tests/json.rs", JSON),
    ])
}

fn at(path: &str, line: usize) -> Vec<(String, usize)> {
    vec![(path.to_string(), line)]
}

#[test]
fn a_field_read_skips_a_same_named_type_in_tests() {
    assert_eq!(
        proj().goto("src/settings.rs", "&i.com|mand"),
        at("src/interpreter.rs", 3)
    );
}

#[test]
fn a_method_in_an_impl_in_another_file_is_kept() {
    assert_eq!(
        proj().goto("src/settings.rs", "i.r|un()"),
        at("src/run.rs", 3)
    );
}

#[test]
fn a_field_type_chain_follows_the_visible_type() {
    assert_eq!(
        proj().goto("src/settings.rs", "command.g|o()"),
        at("src/cmd.rs", 3)
    );
}

#[test]
fn the_test_side_type_answers_for_its_own_file() {
    assert_eq!(
        proj().goto("tests/json.rs", "&i.com|mand"),
        at("tests/json.rs", 3)
    );
}

// the use's file has its own `Config`, but the receiver is another module's:
// the visible type lacks the member, so narrowing must not empty the answer
#[test]
fn a_visible_type_without_the_member_does_not_hide_the_real_one() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"k\"\nversion = \"0.1.0\"\n"),
        ("src/lib.rs", "mod a;\nmod b;\n"),
        (
            "src/a.rs",
            "struct Config {\n    depth: u8,\n}\nfn f() {\n    let _ = crate::b::make().wide;\n}\n",
        ),
        (
            "src/b.rs",
            "pub struct Config {\n    pub wide: bool,\n}\npub fn make() -> Config {\n    Config { wide: true }\n}\n",
        ),
    ]);
    assert_eq!(p.goto("src/a.rs", "make().wi|de"), at("src/b.rs", 2));
}
