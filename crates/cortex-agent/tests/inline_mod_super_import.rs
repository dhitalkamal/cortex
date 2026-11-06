// `use super::x` inside an inline `mod tests { .. }` names the file's own
// module, not the file's parent: a non-root file's tests must reach its items
// (fd: `use super::strip_current_dir;` in filesystem.rs).
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const FS: &str = "\
pub fn strip(p: u8) -> u8 { p }

#[cfg(test)]
mod tests {
    use super::strip;

    #[test]
    fn t() { strip(1); }
}
";

fn project() -> Proj {
    Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/main.rs", "mod filesystem;\nfn main() {}\n"),
        ("src/filesystem.rs", FS),
    ])
}

#[test]
fn the_import_itself_reaches_the_parent_item() {
    let got = project().goto("src/filesystem.rs", "use super::|strip;");
    assert_eq!(got, vec![("src/filesystem.rs".to_string(), 1)]);
}

#[test]
fn a_call_through_the_import_reaches_the_parent_item() {
    let got = project().goto("src/filesystem.rs", "fn t() { |strip(1); }");
    assert_eq!(got, vec![("src/filesystem.rs".to_string(), 1)]);
}

#[test]
fn a_super_path_in_the_body_reaches_the_parent_item() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/main.rs", "mod filesystem;\nfn main() {}\n"),
        (
            "src/filesystem.rs",
            "pub fn strip() {}\nmod tests {\n    fn t() { super::strip(); }\n}\n",
        ),
    ]);
    let got = p.goto("src/filesystem.rs", "super::|strip();");
    assert_eq!(got, vec![("src/filesystem.rs".to_string(), 1)]);
}
