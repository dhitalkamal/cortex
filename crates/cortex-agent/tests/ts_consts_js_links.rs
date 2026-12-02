// consts in .js, .jsx and .tsx (and mixed with .ts): usages, goto and
// dependencies across files, locals isolated, non-exported consts, and
// js <-> ts imports. The jsx grammars tag capitalized names as functions, so
// every scenario uses capitalized and lowercase names.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const CLIENT: &str = "export const atsClient = make();\nexport const LIMIT = 20;\n";

const USE: &str = "import { atsClient, LIMIT } from \"./client\";\n\
export function load() {\n\
  return atsClient.get(\"/x\", { size: LIMIT });\n\
}\n";

fn hit(file: &str, p: (usize, usize), kind: Option<&'static str>) -> Hit {
    (file.to_string(), p.0, p.1, kind)
}

// usages of `name` asked at its declaration in client.<ce>, importer use.<ue>
fn cross(ce: &str, ue: &str, tag: &str, name: &str) -> Vec<Hit> {
    let (c, u) = (format!("src/client.{ce}"), format!("src/use.{ue}"));
    let (agent, root) = load(&[(c.as_str(), CLIENT), (u.as_str(), USE)], tag);
    let got = usages_at(&agent, &root, &c, CLIENT, (name, 0));
    let _ = fs::remove_dir_all(root);
    got
}

fn want_member(ue: &str) -> Vec<Hit> {
    let f = format!("use.{ue}");
    vec![
        hit(&f, pos(USE, "atsClient", 0), Some("import")),
        hit(&f, pos(USE, "atsClient", 1), None),
    ]
}

fn want_value(ue: &str) -> Vec<Hit> {
    let f = format!("use.{ue}");
    vec![
        hit(&f, pos(USE, "LIMIT", 0), Some("import")),
        hit(&f, pos(USE, "LIMIT", 1), None),
    ]
}

fn goto_use(ce: &str, ue: &str, tag: &str, at: (&str, usize)) -> Vec<(String, usize, usize)> {
    let (c, u) = (format!("src/client.{ce}"), format!("src/use.{ue}"));
    let (agent, root) = load(&[(c.as_str(), CLIENT), (u.as_str(), USE)], tag);
    let got = goto_at(&agent, &root, &u, USE, at);
    let _ = fs::remove_dir_all(root);
    got
}

fn decl(ce: &str, name: &str) -> Vec<(String, usize, usize)> {
    let p = pos(CLIENT, name, 0);
    vec![(format!("client.{ce}"), p.0, p.1)]
}

type Edges = (Vec<String>, Vec<String>);

fn deps(ce: &str, ue: &str, tag: &str) -> (Edges, Edges) {
    let (c, u) = (format!("src/client.{ce}"), format!("src/use.{ue}"));
    let (agent, root) = load(&[(c.as_str(), CLIENT), (u.as_str(), USE)], tag);
    let r = root.to_str().unwrap().to_string();
    let strip =
        |v: Vec<String>| -> Vec<String> { v.into_iter().map(|p| p.replace(&r, "")).collect() };
    let du = agent.dependencies(agent.id_of(root.join(&u).to_str().unwrap()).unwrap());
    let dc = agent.dependencies(agent.id_of(root.join(&c).to_str().unwrap()).unwrap());
    let got = (
        (strip(du.depends_on), strip(du.depended_by)),
        (strip(dc.depends_on), strip(dc.depended_by)),
    );
    let _ = fs::remove_dir_all(root);
    got
}

macro_rules! per_ext {
    ($($ext:ident),*) => {$(
        mod $ext {
            use super::*;
            const E: &str = stringify!($ext);

            #[test]
            fn member_use_and_import_are_listed() {
                let tag = format!("jsl_member_{E}");
                assert_eq!(cross(E, E, &tag, "atsClient"), want_member(E));
            }

            #[test]
            fn capitalized_value_use_and_import_are_listed() {
                let tag = format!("jsl_value_{E}");
                assert_eq!(cross(E, E, &tag, "LIMIT"), want_value(E));
            }

            #[test]
            fn goto_from_uses_and_import_lands_on_the_declarations() {
                for (i, (name, nth)) in [("atsClient", 0), ("atsClient", 1), ("LIMIT", 0), ("LIMIT", 1)].into_iter().enumerate() {
                    let tag = format!("jsl_goto{i}_{E}");
                    assert_eq!(goto_use(E, E, &tag, (name, nth)), decl(E, name), "{name} {nth}");
                }
            }

            #[test]
            fn consts_only_import_creates_the_dependency_edge() {
                let ((on, by), (c_on, c_by)) = deps(E, E, &format!("jsl_dep_{E}"));
                assert_eq!(on, vec![format!("/src/client.{E}")]);
                assert!(by.is_empty(), "{by:?}");
                assert_eq!(c_by, vec![format!("/src/use.{E}")]);
                assert!(c_on.is_empty(), "{c_on:?}");
            }
        }
    )*};
}

per_ext!(js, jsx, tsx);

// same-named locals in another file never link to the exported const
fn local_src() -> &'static str {
    LOC_LOCAL
}

fn load_isolated(ext: &str, tag: &str) -> (cortex_agent::Agent, std::path::PathBuf) {
    let files = [
        (format!("src/client.{ext}"), LOC_CLIENT),
        (format!("src/local.{ext}"), local_src()),
        (format!("src/use.{ext}"), LOC_USE),
    ];
    let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (p.as_str(), *t)).collect();
    load(&refs, tag)
}

fn isolation(ext: &str) {
    let (agent, root) = load_isolated(ext, &format!("jsl_iso_{ext}"));
    let c = format!("src/client.{ext}");
    let usages = usages_at(&agent, &root, &c, LOC_CLIENT, ("LIMIT", 0));
    let l = format!("src/local.{ext}");
    let in_f = goto_at(&agent, &root, &l, LOC_LOCAL, ("LIMIT * 2", 0));
    let in_g = goto_at(&agent, &root, &l, LOC_LOCAL, ("LIMIT;", 0));
    let _ = fs::remove_dir_all(root);
    let u = format!("use.{ext}");
    let want = vec![hit(&u, (1, 10), Some("import")), hit(&u, (2, 18), None)];
    assert_eq!(usages, want);
    let local = |line: usize| {
        let col = LOC_LOCAL
            .lines()
            .nth(line - 1)
            .unwrap()
            .find("LIMIT")
            .unwrap()
            + 1;
        vec![(format!("local.{ext}"), line, col)]
    };
    assert_eq!(in_f, local(2));
    assert_eq!(in_g, local(6));
}

#[test]
fn js_exported_const_usages_exclude_same_named_locals() {
    isolation("js");
}

#[test]
fn tsx_exported_const_usages_exclude_same_named_locals() {
    isolation("tsx");
}

#[test]
fn jsx_exported_const_usages_exclude_same_named_locals() {
    isolation("jsx");
}

// non-exported consts in their own file
const OWN: &str = "const BASE = \"/api\";\n\
export function url(p) { return BASE + p; }\n\
export const UNUSED_EXPORTED = 1;\n\
const UNUSED_LOCAL = 2;\n";

fn own_file(ext: &str) {
    let rel = format!("src/a.{ext}");
    let (agent, root) = load(&[(rel.as_str(), OWN)], &format!("jsl_own_{ext}"));
    let defs = defs_named(&agent, "BASE");
    let goto = goto_at(&agent, &root, &rel, OWN, ("BASE", 1));
    let usages = usages_at(&agent, &root, &rel, OWN, ("BASE", 0));
    let diags: Vec<String> = agent.diagnostics().into_iter().map(|d| d.message).collect();
    let _ = fs::remove_dir_all(root);
    assert_eq!(defs, vec![("constant".to_string(), 1)]);
    assert_eq!(goto, vec![(format!("a.{ext}"), 1, 7)]);
    assert_eq!(
        usages,
        vec![hit(&format!("a.{ext}"), pos(OWN, "BASE", 1), None)]
    );
    assert!(
        diags.contains(&"unused constant `UNUSED_LOCAL`".to_string()),
        "{diags:?}"
    );
    assert!(
        !diags
            .iter()
            .any(|m| m.contains("`BASE`") || m.contains("UNUSED_EXPORTED")),
        "{diags:?}"
    );
}

#[test]
fn js_non_exported_const_is_one_def_resolves_and_unused_is_reported() {
    own_file("js");
}

#[test]
fn tsx_non_exported_const_is_one_def_resolves_and_unused_is_reported() {
    own_file("tsx");
}

#[test]
fn jsx_non_exported_const_is_one_def_resolves_and_unused_is_reported() {
    own_file("jsx");
}
