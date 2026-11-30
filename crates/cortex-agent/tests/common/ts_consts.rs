// shared fixtures and loader for the ts_consts_* integration tests.
#![allow(dead_code)]
use cortex_agent::Agent;
use std::fs;

pub fn load(files: &[(&str, &str)], tag: &str) -> (Agent, std::path::PathBuf) {
    let root = std::env::temp_dir().join(format!("cortex_tsconst_{}_{tag}", std::process::id()));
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

// (kind, line) of every outline entry with this name
pub fn defs_named(agent: &Agent, name: &str) -> Vec<(String, usize)> {
    agent
        .outline()
        .into_iter()
        .filter(|d| d.name == name)
        .map(|d| (d.kind, d.location.line))
        .collect()
}

pub const LOC_CLIENT: &str = "export const LIMIT = 20;\n";

pub const LOC_LOCAL: &str = "export function f() {\n\
 const LIMIT = 5;\n\
 return LIMIT * 2;\n\
}\n\
export const g = () => {\n\
 const LIMIT = 7;\n\
 return LIMIT;\n\
};\n";

pub const LOC_USE: &str = "import { LIMIT } from \"./client\";\n\
export const n = LIMIT + 1;\n";

pub fn load_local(tag: &str) -> (Agent, std::path::PathBuf) {
    load(
        &[
            ("src/client.ts", LOC_CLIENT),
            ("src/local.ts", LOC_LOCAL),
            ("src/use.ts", LOC_USE),
        ],
        tag,
    )
}

pub const BLOCK: &str = "declare const flag: boolean;\n\
declare function use(n: number): void;\n\
if (flag) {\n\
  const LIMIT = 1;\n\
  use(LIMIT);\n\
}\n\
for (let i = 0; i < 2; i++) {\n\
  const LIMIT = 2;\n\
  use(LIMIT);\n\
}\n";

pub fn load_block(tag: &str) -> (Agent, std::path::PathBuf) {
    load(
        &[
            ("src/client.ts", LOC_CLIENT),
            ("src/block.ts", BLOCK),
            ("src/use.ts", LOC_USE),
        ],
        tag,
    )
}

pub const SAME: &str = "const BASE = \"/api\";\n\
export function url(p: string) { return BASE + p; }\n\
export const UNUSED_EXPORTED = 1;\n\
const UNUSED_LOCAL = 2;\n\
function unusedFn() { return 1; }\n";

// (line, column) 1-based of the nth (0-based) occurrence of `needle` in `src`
pub fn pos(src: &str, needle: &str, nth: usize) -> (usize, usize) {
    let byte = src.match_indices(needle).nth(nth).unwrap().0;
    let line = src[..byte].matches('\n').count() + 1;
    let start = src[..byte].rfind('\n').map_or(0, |i| i + 1);
    (line, byte - start + 1)
}

pub type Hit = (String, usize, usize, Option<&'static str>);

fn base(path: &str) -> String {
    path.rsplit('/').next().unwrap().to_string()
}

// sorted (file name, line, column, kind) of every usage of the name at the
// nth occurrence of `needle` in `rel` (whose text is `src`)
pub fn usages_at(
    agent: &Agent,
    root: &std::path::Path,
    rel: &str,
    src: &str,
    at: (&str, usize),
) -> Vec<Hit> {
    let file = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    let byte = src.match_indices(at.0).nth(at.1).unwrap().0;
    let mut got: Vec<Hit> = agent
        .find_usages(file, byte)
        .into_iter()
        .map(|l| (base(&l.path), l.line, l.column, l.kind))
        .collect();
    got.sort();
    got
}

// (file name, line, column) of every goto_definition result, same addressing
pub fn goto_at(
    agent: &Agent,
    root: &std::path::Path,
    rel: &str,
    src: &str,
    at: (&str, usize),
) -> Vec<(String, usize, usize)> {
    let file = agent.id_of(root.join(rel).to_str().unwrap()).unwrap();
    let byte = src.match_indices(at.0).nth(at.1).unwrap().0;
    agent
        .goto_definition(file, byte)
        .into_iter()
        .map(|l| (base(&l.path), l.line, l.column))
        .collect()
}
