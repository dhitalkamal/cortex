// locals stay locals in the jsx-enabled grammars (.js, .jsx, .tsx): a const,
// let or var inside a function, arrow, method or block is never an outline
// definition, never an `unused function` diagnostic and never linked to a
// same-named export in another file, whatever its name's case or value.
#[path = "common/ts_consts.rs"]
mod ts_consts;

use std::fs;
use ts_consts::*;

const EXTS: [&str; 3] = ["js", "jsx", "tsx"];

const LOCALS: &str = "export function f() {\n\
  const LIMIT = 5;\n\
  return LIMIT;\n\
}\n\
export const g = () => {\n\
  let MAX = \"x\";\n\
  return MAX;\n\
};\n\
export function h(flag) {\n\
  if (flag) {\n\
    var CAP = { a: 1 };\n\
    return CAP;\n\
  }\n\
  return 0;\n\
}\n\
export class K {\n\
  m() {\n\
    const SIZE = f();\n\
    return SIZE;\n\
  }\n\
}\n";

const LOCAL_NAMES: [&str; 4] = ["LIMIT", "MAX", "CAP", "SIZE"];

fn outline_names(agent: &cortex_agent::Agent) -> Vec<String> {
    agent.outline().into_iter().map(|d| d.name).collect()
}

fn diag_messages(agent: &cortex_agent::Agent) -> Vec<String> {
    agent.diagnostics().into_iter().map(|d| d.message).collect()
}

#[test]
fn capitalized_locals_are_not_outline_definitions_or_unused_functions() {
    for ext in EXTS {
        let rel = format!("src/a.{ext}");
        let tag = format!("jl_locals_{ext}");
        let (agent, root) = load(&[(rel.as_str(), LOCALS)], &tag);
        let names = outline_names(&agent);
        let diags = diag_messages(&agent);
        let _ = fs::remove_dir_all(root);
        for local in LOCAL_NAMES {
            assert!(!names.contains(&local.to_string()), "{ext}: {names:?}");
        }
        let empty: Vec<String> = Vec::new();
        assert_eq!(diags, empty, "{ext}");
    }
}

#[test]
fn function_body_local_is_not_unused_function_even_when_never_read() {
    for ext in EXTS {
        let src = "export function f() {\n  const LIMIT = 5;\n  return 1;\n}\n";
        let rel = format!("src/a.{ext}");
        let tag = format!("jl_unread_{ext}");
        let (agent, root) = load(&[(rel.as_str(), src)], &tag);
        let names = outline_names(&agent);
        let diags = diag_messages(&agent);
        let _ = fs::remove_dir_all(root);
        assert_eq!(names, vec!["f".to_string()], "{ext}");
        assert!(
            !diags.contains(&"unused function `LIMIT`".to_string()),
            "{ext}: {diags:?}"
        );
    }
}

#[test]
fn usages_of_exported_const_skip_a_same_named_local_in_another_file() {
    let local = "export function f() {\n  const LIMIT = 5;\n  return LIMIT * 2;\n}\n";
    let user = "import { LIMIT } from \"./client\";\nexport const n = LIMIT + 1;\n";
    for ext in EXTS {
        let files = [
            (&format!("src/client.{ext}") as &str, LOC_CLIENT.to_string()),
            (&format!("src/local.{ext}") as &str, local.to_string()),
            (&format!("src/use.{ext}") as &str, user.to_string()),
        ];
        let refs: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let (agent, root) = load(&refs, &format!("jl_links_{ext}"));
        let client = root.join(format!("src/client.{ext}"));
        let file = agent.id_of(client.to_str().unwrap()).unwrap();
        let byte = LOC_CLIENT.find("LIMIT").unwrap();
        let mut got: Vec<(String, usize, usize)> = agent
            .find_usages(file, byte)
            .into_iter()
            .map(|l| {
                let name = l.path.rsplit('/').next().unwrap().to_string();
                (name, l.line, l.column)
            })
            .collect();
        let _ = fs::remove_dir_all(root);
        got.sort();
        let want = vec![(format!("use.{ext}"), 1, 10), (format!("use.{ext}"), 2, 18)];
        assert_eq!(got, want, "{ext}");
    }
}

#[test]
fn top_level_exported_component_is_still_one_function_definition() {
    for ext in EXTS {
        let rel = format!("src/b.{ext}");
        let (agent, root) = load(
            &[(rel.as_str(), "export const Button = () => null;\n")],
            &format!("jl_button_{ext}"),
        );
        let got = defs_named(&agent, "Button");
        let _ = fs::remove_dir_all(root);
        assert_eq!(got, vec![("function".to_string(), 1)], "{ext}");
    }
}

#[test]
fn component_declared_inside_a_function_is_a_function_definition() {
    let src = "export function App() {\n  const close = () => 1;\n  const Inner = () => null;\n  const Other = function () { return 1; };\n  const LIMIT = 5;\n  return [close, Inner, Other, LIMIT];\n}\n";
    for ext in EXTS {
        let rel = format!("src/c.{ext}");
        let (agent, root) = load(&[(rel.as_str(), src)], &format!("jl_inner_{ext}"));
        let app = defs_named(&agent, "App");
        let close = defs_named(&agent, "close");
        let inner = defs_named(&agent, "Inner");
        let other = defs_named(&agent, "Other");
        let limit = defs_named(&agent, "LIMIT");
        let _ = fs::remove_dir_all(root);
        assert!(!app.is_empty(), "{ext}: App missing");
        assert_eq!(close, vec![("function".to_string(), 2)], "{ext} close");
        assert_eq!(inner, vec![("function".to_string(), 3)], "{ext} Inner");
        assert_eq!(other, vec![("function".to_string(), 4)], "{ext} Other");
        assert!(limit.is_empty(), "{ext}: LIMIT is a plain local: {limit:?}");
    }
}
