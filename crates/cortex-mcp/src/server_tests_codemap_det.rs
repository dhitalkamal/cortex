// tests that CODEMAP.md written by the codemap tool is deterministic across servers and cache dirs.
use super::*;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-mcp-cmdet-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &std::path::Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

// one def per name, as a python file body
fn defs(names: &[&str]) -> String {
    names
        .iter()
        .map(|n| format!("def {n}():\n    return 1\n"))
        .collect::<Vec<_>>()
        .join("\n")
}

// many ties: lib has 8 defs all used exactly once (top-3 cut decided by name),
// several files per module, nested dirs, and app depends on five modules
fn fixture(root: &std::path::Path) {
    put(root, "lib/a.py", &defs(&["zeta", "alpha", "mid"]));
    put(root, "lib/b.py", &defs(&["omega", "beta", "gamma"]));
    put(root, "lib/c.py", &defs(&["nu", "xi"]));
    put(
        root,
        "lib/sub/deep.py",
        &defs(&["deep_b", "deep_a", "deep_c", "deep_d"]),
    );
    put(root, "lib/sub/more/leaf.py", &defs(&["leaf_z", "leaf_a"]));
    put(root, "core/k.py", &defs(&["k2", "k1", "k3", "k4"]));
    put(root, "core/l.py", &defs(&["l1"]));
    put(
        root,
        "net/n.py",
        &defs(&["send", "recv", "poll", "open_conn"]),
    );
    put(root, "data/d.py", &defs(&["load", "save", "scan"]));
    put(root, "util/u.py", &defs(&["fmt", "parse", "trim"]));
    put(root, "zz/z.py", &defs(&["z_only"]));
    put(root, "top.py", &defs(&["top_b", "top_a"]));
    put(
        root,
        "app/main.py",
        "from lib.a import zeta, alpha, mid\nfrom lib.b import omega, beta, gamma\n\
from lib.c import nu, xi\nfrom core.k import k1, k2, k3, k4\nfrom net.n import send, recv\n\
from data.d import load, save\nfrom util.u import fmt\n\n\
def run():\n    zeta(); alpha(); mid(); omega(); beta(); gamma(); nu(); xi()\n    \
k1(); k2(); k3(); k4(); send(); recv(); load(); save(); fmt()\n",
    );
    put(
        root,
        "app/second.py",
        "from lib.sub.deep import deep_a\nfrom lib.sub.more.leaf import leaf_a\nfrom zz.z import z_only\n\n\
def second():\n    deep_a(); leaf_a(); z_only()\n",
    );
    put(
        root,
        "app/third.py",
        "from net.n import poll\n\ndef third():\n    poll()\n",
    );
}

fn copy_tree(from: &std::path::Path, to: &std::path::Path) {
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dst = to.join(e.file_name());
        if e.path().is_dir() {
            std::fs::create_dir_all(&dst).unwrap();
            copy_tree(&e.path(), &dst);
        } else {
            std::fs::copy(e.path(), dst).unwrap();
        }
    }
}

// one fresh server with its own cache dir, returns the CODEMAP.md bytes it wrote
fn run_server(root: &std::path::Path, cache_tag: &str) -> String {
    let cache = scratch(cache_tag);
    let mut server = Server::new().with_cache_dir(cache.clone());
    server
        .dispatch("load_project", &json!({ "root": root.to_str().unwrap() }))
        .unwrap();
    server.dispatch("codemap", &json!({})).unwrap();
    std::fs::read_to_string(cache.join("CODEMAP.md")).unwrap()
}

#[test]
fn separate_servers_and_caches_write_identical_codemaps() {
    let root = scratch("root");
    fixture(&root);
    let first = run_server(&root, "cacheA");
    for i in 0..8 {
        assert_eq!(run_server(&root, &format!("cache{i}")), first, "run {i}");
    }
    let want = "\
module .\n\
files: 1\n\
top defs: top_a (0), top_b (0)\n\
depends on: none\n\
module app\n\
files: 3\n\
top defs: run (0), second (0), third (0)\n\
depends on: core, data, lib, lib/sub, lib/sub/more (3 more)\n\
module core\n\
files: 2\n\
top defs: k1 (2), k2 (2), k3 (2)\n\
depends on: none\n\
module data\n\
files: 1\n\
top defs: load (2), save (2), scan (0)\n\
depends on: none\n\
module lib\n\
files: 3\n\
top defs: alpha (2), beta (2), gamma (2)\n\
depends on: none\n\
module lib/sub\n\
files: 1\n\
top defs: deep_a (2), deep_b (0), deep_c (0)\n\
depends on: none\n\
module lib/sub/more\n\
files: 1\n\
top defs: leaf_a (2), leaf_z (0)\n\
depends on: none\n\
module net\n\
files: 1\n\
top defs: poll (2), recv (2), send (2)\n\
depends on: none\n\
module util\n\
files: 1\n\
top defs: fmt (2), parse (0), trim (0)\n\
depends on: none\n\
module zz\n\
files: 1\n\
top defs: z_only (2)\n\
depends on: none\n\
";
    assert!(first.starts_with(want), "modules prefix differs:\n{first}");
    let rest = &first[want.len()..];
    assert!(
        rest.starts_with("clusters\n"),
        "no clusters section:\n{rest}"
    );
    assert!(rest.contains("\nhubs\n"), "no hubs section:\n{rest}");
}

#[test]
fn codemap_file_is_root_independent_and_has_no_timestamp() {
    let a = scratch("rootA");
    fixture(&a);
    let b = scratch("rootB").join("some").join("Other_Root-name.v2");
    std::fs::create_dir_all(&b).unwrap();
    copy_tree(&a, &b);
    let ta = run_server(&a, "cacheRA");
    let tb = run_server(&b, "cacheRB");
    assert_eq!(ta, tb);
    let mut run = 0;
    for c in ta.chars() {
        run = if c.is_ascii_digit() { run + 1 } else { 0 };
        assert!(run < 5, "long digit run in {ta}");
    }
    assert!(!ta.contains("cortex-mcp-cmdet"), "{ta}");
}
