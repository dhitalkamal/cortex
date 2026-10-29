// tests that the codemap text is deterministic: same project, same bytes, any root, any run.
use std::path::{Path, PathBuf};

use cortex_agent::Agent;

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-cmdet-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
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
fn fixture(root: &Path) {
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

fn map_of(root: &Path) -> String {
    let mut agent = Agent::new();
    agent.load_project(root.to_str().unwrap());
    agent.codemap(root.to_str().unwrap())
}

fn copy_tree(from: &Path, to: &Path) {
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

#[test]
fn many_fresh_agents_produce_byte_identical_maps() {
    let root = scratch("fresh");
    fixture(&root);
    let first = map_of(&root);
    assert!(first.contains("module app\n"), "{first}");
    for i in 0..12 {
        assert_eq!(map_of(&root), first, "run {i} differs");
    }
}

#[test]
fn ties_in_top_defs_break_by_name() {
    let root = scratch("ties");
    fixture(&root);
    let want = "\
module .\n\
files: 1\n\
top defs: top_a (0), top_b (0)\n\
depends on: none\n\
module app\n\
files: 3\n\
top defs: run (0), second (0), third (0)\n\
depends on: core, data, lib, lib/sub, lib/sub/more, net, util, zz\n\
module core\n\
files: 2\n\
top defs: k1 (1), k2 (1), k3 (1)\n\
depends on: none\n\
module data\n\
files: 1\n\
top defs: load (1), save (1), scan (0)\n\
depends on: none\n\
module lib\n\
files: 3\n\
top defs: alpha (1), beta (1), gamma (1)\n\
depends on: none\n\
module lib/sub\n\
files: 1\n\
top defs: deep_a (1), deep_b (0), deep_c (0)\n\
depends on: none\n\
module lib/sub/more\n\
files: 1\n\
top defs: leaf_a (1), leaf_z (0)\n\
depends on: none\n\
module net\n\
files: 1\n\
top defs: poll (1), recv (1), send (1)\n\
depends on: none\n\
module util\n\
files: 1\n\
top defs: fmt (1), parse (0), trim (0)\n\
depends on: none\n\
module zz\n\
files: 1\n\
top defs: z_only (1)\n\
depends on: none\n\
";
    assert_eq!(map_of(&root), want);
}

#[test]
fn map_is_identical_under_a_different_root_name_and_depth() {
    let a = scratch("rootA");
    fixture(&a);
    let b = scratch("rootB").join("some").join("Other_Root-name.v2");
    std::fs::create_dir_all(&b).unwrap();
    copy_tree(&a, &b);
    let ma = map_of(&a);
    let mb = map_of(&b);
    assert_eq!(ma, mb);
    assert!(!ma.contains(std::env::temp_dir().to_str().unwrap()), "{ma}");
    assert!(!ma.contains("cortex-cmdet"), "{ma}");
}

#[test]
fn map_has_no_timestamp_like_digit_runs() {
    let root = scratch("ts");
    fixture(&root);
    let map = map_of(&root);
    let mut run = 0;
    for c in map.chars() {
        run = if c.is_ascii_digit() { run + 1 } else { 0 };
        assert!(run < 5, "long digit run in {map}");
    }
}
