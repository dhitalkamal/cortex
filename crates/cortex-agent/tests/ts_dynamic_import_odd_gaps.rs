// dynamic `import("./x")` still adds a dependency edge for gaps the grammar
// accepts but the text prefilter may not model: HTML-like comments (Annex B)
// in JS, TS type arguments, and junk tokens that tree-sitter error-recovers.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::load;

const X: &str = "export const a = 1;\nexport const b = 2;\n";

fn assert_edge(importer: &str, text: &str, tag: &str) {
    let src = format!("src/{importer}");
    let (agent, root) = load(&[("src/x.ts", X), (src.as_str(), text)], tag);
    let prefix = root.to_str().unwrap().to_string();
    let rel = |v: Vec<String>| -> Vec<String> {
        v.into_iter()
            .map(|p| p.strip_prefix(&prefix).unwrap_or(&p).to_string())
            .collect()
    };
    let u = agent.id_of(root.join(&src).to_str().unwrap()).unwrap();
    let x = agent
        .id_of(root.join("src/x.ts").to_str().unwrap())
        .unwrap();
    let dep = rel(agent.dependencies(u).depends_on);
    let by = rel(agent.dependencies(x).depended_by);
    let _ = fs::remove_dir_all(root);
    assert_eq!(
        dep,
        vec!["/src/x.ts".to_string()],
        "{importer} -> x.ts for {text:?}"
    );
    assert_eq!(
        by,
        vec![format!("/{src}")],
        "x.ts <- {importer} for {text:?}"
    );
}

#[test]
fn js_html_open_comment_between_import_and_paren() {
    assert_edge("u.js", "import<!-- c\n(\"./x\");\n", "odd_html_open");
}

#[test]
fn js_html_close_comment_between_import_and_paren() {
    assert_edge("u.js", "import--> c\n(\"./x\");\n", "odd_html_close");
}

#[test]
fn js_html_close_comment_at_line_start() {
    assert_edge("u.js", "import\n--> c\n(\"./x\");\n", "odd_html_close_bol");
}

#[test]
fn ts_type_arguments_between_import_and_paren() {
    assert_edge("u.ts", "import<T>(\"./x\");\n", "odd_ts_targs");
}

#[test]
fn tsx_type_arguments_between_import_and_paren() {
    assert_edge("u.tsx", "import<T>(\"./x\");\n", "odd_tsx_targs");
}

#[test]
fn ts_junk_token_between_import_and_paren_with_syntax_error_elsewhere() {
    assert_edge("u.ts", "const q = ;\nimport@(\"./x\");\n", "odd_junk_at");
}

#[test]
fn ts_junk_hash_token_between_import_and_paren_with_syntax_error_elsewhere() {
    assert_edge("u.ts", "const q = ;\nimport#(\"./x\");\n", "odd_junk_hash");
}
