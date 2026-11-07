// ts/js: one def per declarator, no duplicate import lines in find_usages,
// default imports bound through the module they name, goto on import lines.
#[path = "common/proj.rs"]
mod proj;
use cortex_agent::Agent;
use proj::Proj;
use std::fs;

fn load(files: &[(&str, &str)], tag: &str) -> (Agent, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("cortex_tsdi_{}_{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in files {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    (agent, root)
}

#[test]
fn capitalized_arrow_const_is_one_def() {
    for (name, src) in [
        (
            "a.js",
            "export const Foo = () => 1;\nconst Bar = function () {};\n",
        ),
        ("b.tsx", "export const Foo = () => <div />;\n"),
    ] {
        let (agent, root) = load(&[(name, src)], name);
        let foos = agent
            .outline()
            .into_iter()
            .filter(|d| d.name == "Foo")
            .count();
        assert_eq!(foos, 1, "{name}");
        let bars = agent
            .outline()
            .into_iter()
            .filter(|d| d.name == "Bar")
            .count();
        assert!(bars <= 1, "{name}");
        let _ = fs::remove_dir_all(root);
    }
}

#[test]
fn capitalized_call_initializer_still_a_def() {
    let (agent, root) = load(&[("a.js", "export const Foo = memo(() => 1);\n")], "memo");
    assert_eq!(
        agent.outline().iter().filter(|d| d.name == "Foo").count(),
        1
    );
    let _ = fs::remove_dir_all(root);
}

#[test]
fn find_usages_lists_an_import_once() {
    let (agent, root) = load(
        &[
            ("c.ts", "export interface Marker { a: number }\n"),
            (
                "t.ts",
                "import type { Marker } from './c';\nexport type X = Marker;\n",
            ),
        ],
        "dupimp",
    );
    let id = agent.id_of(root.join("c.ts").to_str().unwrap()).unwrap();
    let byte = agent.locate(id, "Marker").unwrap();
    let hits = agent.find_usages(id, byte);
    let mut seen = std::collections::HashSet::new();
    for h in &hits {
        assert!(seen.insert((h.path.clone(), h.line, h.column)), "dup {h:?}");
    }
    let ctx = agent.context(id, byte).unwrap();
    assert_eq!(ctx.usage_count, ctx.usages.len());
    let mut seen = std::collections::HashSet::new();
    for h in &ctx.usages {
        assert!(
            seen.insert((h.path.clone(), h.line, h.column)),
            "ctx dup {h:?}"
        );
    }
    let _ = fs::remove_dir_all(root);
}

#[test]
fn default_import_resolves_only_through_its_module() {
    let p = Proj::new(&[
        ("a/components/button.js", "export default function Button() {}\n"),
        ("b/components/button.js", "export default function Button() {}\n"),
        (
            "a/pages/index.js",
            "import Button from '../components/button'\nexport default function P() { return Button() }\n",
        ),
    ]);
    let got = p.goto("a/pages/index.js", "return |Button()");
    assert_eq!(got, vec![("a/components/button.js".to_string(), 1)]);
}

#[test]
fn default_import_binds_to_export_default_identifier() {
    let p = Proj::new(&[
        ("lib/axios.js", "const axios = {};\nexport default axios;\n"),
        ("lib/other.js", "const axios = 2;\n"),
        (
            "index.js",
            "import axios from './lib/axios.js';\naxios.get();\n",
        ),
    ]);
    let got = p.goto("index.js", "|axios.get()");
    assert_eq!(got, vec![("lib/axios.js".to_string(), 1)]);
}

#[test]
fn default_import_is_not_unresolved_or_unused() {
    let (agent, root) = load(
        &[
            ("lib/utils.js", "const utils = {};\nexport default utils;\n"),
            ("a.js", "import utils from './lib/utils.js';\nutils.x();\n"),
            ("b.js", "import gone from './missing.js';\ngone();\n"),
        ],
        "diag",
    );
    let d: Vec<String> = agent
        .diagnostics()
        .into_iter()
        .map(|d| format!("{} {}", d.message, d.location.path))
        .collect();
    assert!(d.is_empty(), "{d:?}");
    let _ = fs::remove_dir_all(root);
}

#[test]
fn goto_on_import_line_lands_on_the_export() {
    let p = Proj::new(&[
        ("index.ts", "export interface Cfg { a: number }\n"),
        (
            "app/types.ts",
            "import type { Cfg } from '../index';\nexport type X = Cfg;\n",
        ),
    ]);
    let got = p.goto("app/types.ts", "import type { |Cfg }");
    assert_eq!(got, vec![("index.ts".to_string(), 1)]);
}

#[test]
fn default_import_follows_default_function_and_module_exports() {
    let p = Proj::new(&[
        ("a/f.js", "export default function render() {}\n"),
        ("a/g.js", "function build() {}\nmodule.exports = build;\n"),
        (
            "a/use.js",
            "import draw from './f.js';\nimport make from './g.js';\ndraw();\nmake();\n",
        ),
    ]);
    assert_eq!(
        p.goto("a/use.js", "|draw();"),
        vec![("a/f.js".to_string(), 1)]
    );
    assert_eq!(
        p.goto("a/use.js", "|make();"),
        vec![("a/g.js".to_string(), 1)]
    );
}
