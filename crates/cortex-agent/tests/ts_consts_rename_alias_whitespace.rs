// ts/js rename: the aliased-import text prefilter must not skip a file whose
// `import { name as alias }` is valid but uses vertical tab, non-ASCII
// whitespace, or an unusual line terminator around `as`.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

// renames `cfg` in src/a.ts to `renamed`
fn check(tag: &str, importer: &str, want: &str) {
    let a_src = "export const cfg = 1;\n";
    let (mut agent, root) = load(&[("src/a.ts", a_src), ("src/b.ts", importer)], tag);
    let a = agent
        .id_of(root.join("src/a.ts").to_str().unwrap())
        .unwrap();
    let imp = agent
        .id_of(root.join("src/b.ts").to_str().unwrap())
        .unwrap();
    let report = agent.rename(a, a_src.find("cfg").unwrap(), "renamed");
    let got = agent.source(imp);
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    assert_eq!(got, want);
}

fn before_as(tag: &str, ws: &str) {
    let src = format!("import {{ cfg{ws}as b }} from './a';\nexport const n = b;\n");
    let want = format!("import {{ renamed{ws}as b }} from './a';\nexport const n = b;\n");
    check(tag, &src, &want);
}

fn comment_end(tag: &str, eol: &str) {
    let src = format!("import {{ cfg // c{eol}as b }} from './a';\nexport const n = b;\n");
    let want = format!("import {{ renamed // c{eol}as b }} from './a';\nexport const n = b;\n");
    check(tag, &src, &want);
}

#[test]
fn vertical_tab_before_as() {
    before_as("alws_vt", "\u{b}");
}

#[test]
fn nbsp_before_as() {
    before_as("alws_nbsp", "\u{a0}");
}

#[test]
fn bom_before_as() {
    before_as("alws_bom", "\u{feff}");
}

#[test]
fn line_separator_before_as() {
    before_as("alws_ls", "\u{2028}");
}

#[test]
fn nbsp_after_as() {
    let src = "import { cfg as\u{a0}b } from './a';\nexport const n = b;\n";
    let want = "import { renamed as\u{a0}b } from './a';\nexport const n = b;\n";
    check("alws_after", src, want);
}

#[test]
fn line_comment_ended_by_lone_cr() {
    comment_end("alws_cr", "\r");
}

#[test]
fn line_comment_ended_by_line_separator() {
    comment_end("alws_cmt_ls", "\u{2028}");
}
