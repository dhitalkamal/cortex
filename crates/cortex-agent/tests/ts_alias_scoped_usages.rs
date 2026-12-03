// tsconfig `paths` aliases that look like scoped npm packages (`@ui/x`,
// `@amplication/ui/x`) must resolve to project files: the importer shows up in
// find_usages (kind "import") and as an imports edge in the code graph. A decoy
// def with the same name elsewhere keeps the by-name fallback from hiding a
// miss. Real packages with no matching alias stay unresolved.
#[path = "common/graph.rs"]
mod graph;

use std::fs;
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

const TSCONFIG: &str = r#"{ "compilerOptions": { "baseUrl": ".", "paths": {
  "@ui/*": ["libs/ui/src/*"],
  "@amplication/ui/*": ["libs/ui/src/*"],
  "@/*": ["src/*"]
} } }"#;

type Hit = (String, usize, String);

fn project(tag: &str, files: &[(&str, &str)]) -> (PathBuf, Agent) {
    project_with(tag, TSCONFIG, files)
}

fn project_with(tag: &str, tsconfig: &str, files: &[(&str, &str)]) -> (PathBuf, Agent) {
    let root = std::env::temp_dir().join(format!("cortex_alias_{}_{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for (rel, text) in std::iter::once(&("tsconfig.json", tsconfig)).chain(files.iter()) {
        let p = root.join(rel);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, text).unwrap();
    }
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    (root, agent)
}

// (relative path, line, snippet) of every import-kind usage of `name` defined in `rel`.
fn import_usages(agent: &Agent, root: &Path, rel: &str, name: &str) -> Vec<Hit> {
    let file = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    let byte = agent.locate(file, name).unwrap();
    let prefix = format!("{}/", root.to_str().unwrap());
    agent
        .find_usages(file, byte)
        .into_iter()
        .filter(|l| l.kind == Some("import"))
        .map(|l| {
            (
                l.path.trim_start_matches(&prefix).to_string(),
                l.line,
                l.snippet.trim().to_string(),
            )
        })
        .collect()
}

// imports edges (from, line, confidence) into the def node `to`.
fn import_edges(agent: &Agent, root: &Path, to: &str) -> Vec<Hit> {
    let g = graph::graph(agent, root.to_str());
    g.of_kind("imports")
        .into_iter()
        .filter(|e| e.to == to)
        .map(|e| (e.from, e.line, e.conf))
        .collect()
}

const DEF: &str = "export function Button() { return 1; }\n";

fn check_alias(tag: &str, spec: &str, def_rel: &str, importer: &str) {
    let line = format!("import {{ Button }} from '{spec}';");
    let src = format!("{line}\nexport const n = 1;\n");
    let (root, agent) = project(
        tag,
        &[(def_rel, DEF), ("decoy/button.ts", DEF), (importer, &src)],
    );
    let real = import_usages(&agent, &root, def_rel, "Button");
    let decoy = import_usages(&agent, &root, "decoy/button.ts", "Button");
    let edges = import_edges(&agent, &root, &format!("{def_rel}#Button@1"));
    let decoy_edges = import_edges(&agent, &root, "decoy/button.ts#Button@1");
    let _ = fs::remove_dir_all(&root);
    assert_eq!(real, vec![(importer.to_string(), 1, line)], "find_usages");
    assert_eq!(decoy, vec![], "decoy must get no import usage");
    assert_eq!(edges, vec![(importer.to_string(), 1, "exact".to_string())]);
    assert_eq!(decoy_edges, vec![]);
}

#[test]
fn scoped_looking_alias_resolves_for_usages_and_graph() {
    check_alias(
        "ui",
        "@ui/button",
        "libs/ui/src/button.ts",
        "apps/web/page.ts",
    );
}

#[test]
fn two_segment_scope_alias_resolves_for_usages_and_graph() {
    check_alias(
        "amp",
        "@amplication/ui/button",
        "libs/ui/src/button.ts",
        "apps/web/page.ts",
    );
}

#[test]
fn at_slash_alias_resolves_for_usages_and_graph() {
    check_alias("atslash", "@/button", "src/button.ts", "apps/web/page.ts");
}

#[test]
fn real_packages_without_an_alias_stay_unresolved() {
    let page = "import { Buffer } from '@types/node';\nimport { debounce } from 'lodash';\nexport const n = 1;\n";
    let (root, agent) = project(
        "npm",
        &[
            ("src/buffer.ts", "export class Buffer {}\n"),
            ("src/debounce.ts", "export function debounce() {}\n"),
            ("apps/web/page.ts", page),
        ],
    );
    let buf = import_usages(&agent, &root, "src/buffer.ts", "Buffer");
    let deb = import_usages(&agent, &root, "src/debounce.ts", "debounce");
    let buf_edges = import_edges(&agent, &root, "src/buffer.ts#Buffer@1");
    let deb_edges = import_edges(&agent, &root, "src/debounce.ts#debounce@1");
    let _ = fs::remove_dir_all(&root);
    assert_eq!(buf, vec![]);
    assert_eq!(deb, vec![]);
    assert_eq!(buf_edges, vec![]);
    assert_eq!(deb_edges, vec![]);
}

// goto on `name` in `rel` (first occurrence, the import specifier): (relative path, line) hits.
fn goto_hits(agent: &Agent, root: &Path, rel: &str, name: &str) -> Vec<(String, usize)> {
    let file = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    let byte = agent.locate_use(file, name, Some(1)).unwrap();
    let prefix = format!("{}/", root.to_str().unwrap());
    agent
        .goto_definition(file, byte)
        .into_iter()
        .map(|l| (l.path.trim_start_matches(&prefix).to_string(), l.line))
        .collect()
}

// an alias that matches but whose target is not a loaded file behaves like an
// npm package: no usage, no edge, and goto stops at the import line.
fn check_unresolved(
    tag: &str,
    tsconfig: &str,
    def_rel: &str,
    def_src: &str,
    name: &str,
    spec: &str,
) {
    let app = format!("import {{ {name} }} from \"{spec}\"; export const d = {name}();\n");
    let (root, agent) = project_with(tag, tsconfig, &[(def_rel, def_src), ("app.ts", &app)]);
    let usages = import_usages(&agent, &root, def_rel, name);
    let edges = import_edges(&agent, &root, &format!("{def_rel}#{name}@1"));
    let goto = goto_hits(&agent, &root, "app.ts", name);
    let _ = fs::remove_dir_all(&root);
    assert_eq!(usages, vec![], "find_usages import hits");
    assert_eq!(edges, vec![], "imports edges");
    assert_eq!(
        goto,
        vec![("app.ts".to_string(), 1)],
        "goto stays on the import"
    );
}

#[test]
fn wildcard_alias_with_missing_target_leaves_package_import_unresolved() {
    check_unresolved(
        "wild",
        r#"{"compilerOptions":{"baseUrl":".","paths":{"*":["types/*"]}}}"#,
        "src/debounce.ts",
        "export function debounce() { return 1; }\n",
        "debounce",
        "lodash",
    );
}

#[test]
fn scoped_alias_with_missing_file_stays_unresolved() {
    check_unresolved(
        "missing",
        r#"{"compilerOptions":{"baseUrl":".","paths":{"@ui/*":["libs/ui/src/*"]}}}"#,
        "src/button.ts",
        "export function Button() { return 1; }\n",
        "Button",
        "@ui/missing",
    );
}

#[test]
fn types_alias_into_node_modules_stays_unresolved() {
    check_unresolved(
        "types",
        r#"{"compilerOptions":{"baseUrl":".","paths":{"@types/*":["node_modules/@types/*"]}}}"#,
        "src/node.ts",
        "export class Buffer {}\n",
        "Buffer",
        "@types/node",
    );
}
