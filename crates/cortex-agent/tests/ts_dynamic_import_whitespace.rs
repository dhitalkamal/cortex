// dynamic `import("./x")` still adds a dependency edge when a non-ASCII
// whitespace or format character sits between `import` and `(`, or between
// `await` and `import`: tree-sitter parses these as a dynamic import, so the
// text prefilter must not skip the file.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::load;

const X: &str = "export const a = 1;\nexport const b = 2;\n";

// (depends_on of src/u.ts, depended_by of src/x.ts), relative to the root
fn edge_of(text: &str, tag: &str) -> (Vec<String>, Vec<String>) {
    let (agent, root) = load(&[("src/x.ts", X), ("src/u.ts", text)], tag);
    let prefix = root.to_str().unwrap().to_string();
    let rel = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .map(|p| p.strip_prefix(&prefix).unwrap_or(&p).to_string())
            .collect()
    };
    let u = agent
        .id_of(root.join("src/u.ts").to_str().unwrap())
        .unwrap();
    let x = agent
        .id_of(root.join("src/x.ts").to_str().unwrap())
        .unwrap();
    let out = (
        rel(agent.dependencies(u).depends_on),
        rel(agent.dependencies(x).depended_by),
    );
    let _ = fs::remove_dir_all(root);
    out
}

fn assert_edge(text: &str, tag: &str) {
    let (dep, by) = edge_of(text, tag);
    assert_eq!(
        dep,
        vec!["/src/x.ts".to_string()],
        "u.ts -> x.ts for {text:?}"
    );
    assert_eq!(
        by,
        vec!["/src/u.ts".to_string()],
        "x.ts <- u.ts for {text:?}"
    );
}

macro_rules! between_import_and_paren {
    ($($name:ident: $ch:literal),* $(,)?) => {$(
        #[test]
        fn $name() {
            let t = format!("import{}(\"./x\");\n", $ch);
            assert_edge(&t, concat!("dws_", stringify!($name)));
        }
    )*};
}

between_import_and_paren! {
    import_vertical_tab_paren: "\u{000B}",
    import_nbsp_paren: "\u{00A0}",
    import_ogham_space_paren: "\u{1680}",
    import_em_space_paren: "\u{2003}",
    import_zero_width_space_paren: "\u{200B}",
    import_line_separator_paren: "\u{2028}",
    import_paragraph_separator_paren: "\u{2029}",
    import_ideographic_space_paren: "\u{3000}",
    import_bom_paren: "\u{FEFF}",
}

#[test]
fn await_nbsp_import_in_destructuring() {
    let t = "export async function f() {\n  const { a } = await\u{00A0}import(\"./x\");\n  return a;\n}\n";
    assert_edge(t, "dws_await_nbsp");
}

#[test]
fn await_zero_width_space_import_in_destructuring() {
    let t = "export async function f() {\n  const { a } = await\u{200B}import(\"./x\");\n  return a;\n}\n";
    assert_edge(t, "dws_await_zwsp");
}
