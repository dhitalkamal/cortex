// tree-sitter error recovery can leave an impl block open to the end of
// the file (bat's build/syntax_mapping.rs), so every later free fn carries
// the impl's type as container. A bare call must still reach such a fn:
// impl members only give way to a free candidate, never vanish to nothing.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const EXCERPT: &str = include_str!("fixtures/bat_matcher_excerpt.txt");

#[test]
fn a_bare_call_reaches_a_free_fn_the_parser_misplaced() {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"m\"\n"),
        ("src/main.rs", EXCERPT),
    ]);
    assert_eq!(
        p.goto("src/main.rs", "in get_def_|paths()"),
        vec![("src/main.rs".to_string(), 108)]
    );
}
