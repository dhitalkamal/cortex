// ts/tsx/js rename: an unterminated `/*` after the name hides nothing from
// tree-sitter, which still yields the aliased import specifier, so the
// aliased-import text prefilter must not skip the importer.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

// renames `foo` in src/a.ts to `renamed`; the importer is src/b.<ext>
fn check(tag: &str, ext: &str, importer: &str) {
    let a_src = "export const foo = 1;\n";
    let b_path = format!("src/b.{ext}");
    let (mut agent, root) = load(&[("src/a.ts", a_src), (b_path.as_str(), importer)], tag);
    let a = agent
        .id_of(root.join("src/a.ts").to_str().unwrap())
        .unwrap();
    let imp = agent.id_of(root.join(&b_path).to_str().unwrap()).unwrap();
    let report = agent.rename(a, a_src.find("foo").unwrap(), "renamed");
    let got = agent.source(imp);
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    assert_eq!(got, importer.replacen("foo", "renamed", 1));
}

const OPEN: &str = "import { foo /* as bar } from './a';\n";
const SLASH: &str = "import { foo /*/ as bar } from './a';\n";
const TRAIL: &str = "import { foo /* c as bar } from './a'; const q = 1; /* y\n";

#[test]
fn open_comment_ts() {
    check("alun_open_ts", "ts", OPEN);
}

#[test]
fn open_comment_tsx() {
    check("alun_open_tsx", "tsx", OPEN);
}

#[test]
fn open_comment_js() {
    check("alun_open_js", "js", OPEN);
}

#[test]
fn slash_star_slash_ts() {
    check("alun_slash_ts", "ts", SLASH);
}

#[test]
fn slash_star_slash_tsx() {
    check("alun_slash_tsx", "tsx", SLASH);
}

#[test]
fn slash_star_slash_js() {
    check("alun_slash_js", "js", SLASH);
}

#[test]
fn trailing_open_comment_ts() {
    check("alun_trail_ts", "ts", TRAIL);
}

#[test]
fn trailing_open_comment_tsx() {
    check("alun_trail_tsx", "tsx", TRAIL);
}

#[test]
fn trailing_open_comment_js() {
    check("alun_trail_js", "js", TRAIL);
}
