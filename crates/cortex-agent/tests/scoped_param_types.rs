// a parameter typed through a module path (`entry: &dir_entry::DirEntry`)
// types its receiver like a bare type does, but only when the path head is
// part of the project: `io::Error` must not reach a project `Error`.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const MAIN: &str = "\
mod dir_entry;
mod other;
mod fsx;
";

const DIR_ENTRY: &str = "\
pub struct DirEntry;
impl DirEntry {
    pub fn file_type(&self) -> u8 { 0 }
}
";

const OTHER: &str = "\
pub struct Other;
impl Other {
    pub fn file_type(&self) -> u8 { 1 }
}
pub struct Error;
impl Error {
    pub fn kind(&self) -> u8 { 2 }
}
";

const FSX: &str = "\
use std::io;
use crate::dir_entry;

pub fn a(entry: &dir_entry::DirEntry) -> u8 {
    entry.file_type()
}

pub fn b(ent: &crate::dir_entry::DirEntry) -> u8 {
    ent.file_type()
}

pub fn c(e: &io::Error) -> u8 {
    e.kind()
}
";

fn project() -> Proj {
    Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/main.rs", MAIN),
        ("src/dir_entry.rs", DIR_ENTRY),
        ("src/other.rs", OTHER),
        ("src/fsx.rs", FSX),
    ])
}

#[test]
fn a_module_qualified_param_types_the_receiver() {
    let got = project().goto("src/fsx.rs", "entry.|file_type()");
    assert_eq!(got, vec![("src/dir_entry.rs".to_string(), 3)]);
}

#[test]
fn a_crate_qualified_param_types_the_receiver() {
    let got = project().goto("src/fsx.rs", "ent.|file_type()");
    assert_eq!(got, vec![("src/dir_entry.rs".to_string(), 3)]);
}

#[test]
fn an_outside_crate_path_never_reaches_a_project_type() {
    let got = project().goto("src/fsx.rs", "e.|kind()");
    assert!(got.is_empty(), "{got:?}");
}
