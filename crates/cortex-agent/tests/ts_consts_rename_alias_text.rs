// ts/js rename: the aliased-import text prefilter must never skip a file
// whose `import { name as alias }` is real, whatever sits between the tokens
// or around other mentions of the name.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

// renames `old` (first occurrence in a_src, which lives in src/a.ts) to `new`
// with the extra files loaded too; returns the text of `importer_name`
fn rename_with(
    tag: &str,
    a_src: &str,
    old: &str,
    importer_name: &str,
    importer: &str,
    extra: &[(&str, &str)],
) -> String {
    let mut files = vec![("src/a.ts", a_src), (importer_name, importer)];
    files.extend_from_slice(extra);
    let (mut agent, root) = load(&files, tag);
    let a = agent
        .id_of(root.join("src/a.ts").to_str().unwrap())
        .unwrap();
    let imp = agent
        .id_of(root.join(importer_name).to_str().unwrap())
        .unwrap();
    let report = agent.rename(a, a_src.find(old).unwrap(), "renamed");
    let out = agent.source(imp);
    let _ = fs::remove_dir_all(&root);
    assert!(report.applied, "{report:?}");
    out
}

fn check(tag: &str, name: &str, importer_name: &str, importer: &str, want: &str) {
    let a_src = format!("export const {name} = 1;\n");
    let got = rename_with(tag, &a_src, name, importer_name, importer, &[]);
    assert_eq!(got, want);
}

#[test]
fn block_comment_between_name_and_as() {
    check(
        "al_block",
        "cfg",
        "src/b.ts",
        "import { cfg /* note */ as b } from \"./a\";\nexport const n = b;\n",
        "import { renamed /* note */ as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn line_comment_between_name_and_as() {
    check(
        "al_line",
        "cfg",
        "src/b.ts",
        "import { cfg // note\n as b } from \"./a\";\nexport const n = b;\n",
        "import { renamed // note\n as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn newlines_around_as() {
    check(
        "al_nl",
        "cfg",
        "src/b.ts",
        "import {\n  cfg\n  as\n  b\n} from \"./a\";\nexport const n = b;\n",
        "import {\n  renamed\n  as\n  b\n} from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn tabs_around_as() {
    check(
        "al_tab",
        "cfg",
        "src/b.ts",
        "import { cfg\tas\tb } from \"./a\";\nexport const n = b;\n",
        "import { renamed\tas\tb } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn several_comments_and_whitespace_mixed() {
    check(
        "al_mixed",
        "cfg",
        "src/b.ts",
        "import { cfg /* a */ // b\n\t/* c */ as b } from \"./a\";\nexport const n = b;\n",
        "import { renamed /* a */ // b\n\t/* c */ as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn dollar_name() {
    check(
        "al_dollar",
        "$cfg",
        "src/b.ts",
        "import { $cfg as b } from \"./a\";\nexport const n = b;\n",
        "import { renamed as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn underscore_prefixed_name() {
    check(
        "al_under",
        "_cfg",
        "src/b.ts",
        "import { _cfg as b } from \"./a\";\nexport const n = b;\n",
        "import { renamed as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn name_is_prefix_of_other_identifier_with_as() {
    check(
        "al_prefix",
        "cfg",
        "src/b.ts",
        "import { cfgX as y } from \"./x\";\nimport { cfg as b } from \"./a\";\nexport const n = b;\n",
        "import { cfgX as y } from \"./x\";\nimport { renamed as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn name_is_suffix_of_other_identifier() {
    check(
        "al_suffix",
        "cfg",
        "src/b.ts",
        "const xcfg = 1;\nconst cfgX = 2;\nimport { cfg as b } from \"./a\";\nexport const n = b + xcfg + cfgX;\n",
        "const xcfg = 1;\nconst cfgX = 2;\nimport { renamed as b } from \"./a\";\nexport const n = b + xcfg + cfgX;\n",
    );
}

#[test]
fn bare_word_earlier_then_only_as_is_the_import() {
    check(
        "al_bare",
        "cfg",
        "src/b.ts",
        "declare const cfg: number;\ncfg.toString();\nimport { cfg as b } from \"./a\";\nexport const n = b;\n",
        "declare const cfg: number;\ncfg.toString();\nimport { renamed as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn name_in_string_member_and_cast_before_real_import() {
    let src = "const s = \"cfg as\";\n\
const o = { as: 1 };\n\
const m = o.as;\n\
declare const x: unknown;\n\
const c = x as cfg;\n\
type cfg = number;\n\
import { cfg as b } from \"./a\";\n\
export const n = b;\n";
    let want = src.replace("{ cfg as b }", "{ renamed as b }");
    check("al_noise", "cfg", "src/b.ts", src, &want);
}

#[test]
fn dotted_as_member_before_real_import() {
    let src = "declare const cfg: { as: number };\n\
export const m = cfg.as;\n\
import { cfg as b } from \"./a\";\n\
export const n = b;\n";
    let want = src.replace("{ cfg as b }", "{ renamed as b }");
    check("al_dot", "cfg", "src/b.ts", src, &want);
}

#[test]
fn js_importer() {
    check(
        "al_js",
        "cfg",
        "src/b.js",
        "import { cfg /* note */ as b } from \"./a\";\nexport const n = b;\n",
        "import { renamed /* note */ as b } from \"./a\";\nexport const n = b;\n",
    );
}

#[test]
fn tsx_importer() {
    check(
        "al_tsx",
        "cfg",
        "src/b.tsx",
        "import {\n  cfg\n  as b } from \"./a\";\nexport const n = <i>{b}</i>;\n",
        "import {\n  renamed\n  as b } from \"./a\";\nexport const n = <i>{b}</i>;\n",
    );
}

#[test]
fn alias_import_from_unrelated_module_is_untouched() {
    let imp = "import { cfg as b } from \"./other\";\nexport const n = b;\n";
    let other = "export const cfg = 2;\n";
    let got = rename_with(
        "al_other",
        "export const cfg = 1;\n",
        "cfg",
        "src/b.ts",
        imp,
        &[("src/other.ts", other)],
    );
    assert_eq!(got, imp);
}
