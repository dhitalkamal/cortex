// ts/tsx/js rename: stray tokens between the imported name and `as` make the
// importer a recovered parse, but tree-sitter still yields the aliased import
// specifier, so the aliased-import text prefilter must not skip the importer.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

// renames `name` in src/a.ts to `renamed`; the importer is src/b.<ext>
fn check(tag: &str, ext: &str, name: &str, importer: &str) {
    let a_src = format!("export const {name} = 1;\n");
    let b_path = format!("src/b.{ext}");
    let (mut agent, root) = load(
        &[("src/a.ts", a_src.as_str()), (b_path.as_str(), importer)],
        tag,
    );
    let a = agent
        .id_of(root.join("src/a.ts").to_str().unwrap())
        .unwrap();
    let imp = agent.id_of(root.join(&b_path).to_str().unwrap()).unwrap();
    let report = agent.rename(a, a_src.find(name).unwrap(), "renamed");
    let got = agent.source(imp);
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    assert_eq!(got, importer.replacen(name, "renamed", 1));
}

const NASTY: &str = "import { Foo2 //  /* a\nb */\u{2028}as\u{a0}/*\u{2028}*/\u{202f}/* as */  x1\r\n/*c*/\t// as\n\u{feff}, c } from './a';";
const SIMPLE: &str = "import { foo // c\nb */ as bar } from './a';";

#[test]
fn stray_tokens_nasty_ts() {
    check("alpe_nasty_ts", "ts", "Foo2", NASTY);
}

#[test]
fn stray_tokens_nasty_tsx() {
    check("alpe_nasty_tsx", "tsx", "Foo2", NASTY);
}

#[test]
fn stray_tokens_nasty_js() {
    check("alpe_nasty_js", "js", "Foo2", NASTY);
}

#[test]
fn stray_tokens_simple_ts() {
    check("alpe_simple_ts", "ts", "foo", SIMPLE);
}

#[test]
fn stray_tokens_simple_tsx() {
    check("alpe_simple_tsx", "tsx", "foo", SIMPLE);
}

#[test]
fn stray_tokens_simple_js() {
    check("alpe_simple_js", "js", "foo", SIMPLE);
}
