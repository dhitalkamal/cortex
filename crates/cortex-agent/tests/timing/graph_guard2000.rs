// guard test: on a 2000-file project the clusters, the full codemap and the
// offline graph.html must stay fast, bounded in size and self-contained.
use crate::common;

use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use cortex_agent::codemap::MAX_CHARS;
use cortex_agent::Agent;

#[test]
fn graph_outputs_stay_bounded_on_2000_files() {
    let (agent, project) = common::load_generated(2000, "graphguard");
    let root = project.root.to_str().unwrap();

    let start = Instant::now();
    let clusters = agent.clusters(root);
    let map = agent.codemap_full(root);
    let html = agent.graph_html(root);
    let took = start.elapsed();
    eprintln!(
        "graph guard: {took:?}, {} clusters, html {} bytes, map {} chars",
        clusters.len(),
        html.len(),
        map.chars().count()
    );

    assert!(took < Duration::from_secs(60), "took {took:?}");
    assert!(html.len() < 2_000_000, "graph.html is {} bytes", html.len());
    assert!(!html.contains("http"), "graph.html references http");
    let len = map.chars().count();
    assert!(len <= MAX_CHARS, "codemap_full {len} chars > {MAX_CHARS}");

    assert!(!clusters.is_empty(), "no clusters");
    let total: usize = clusters.iter().map(|c| c.files.len()).sum();
    assert_eq!(total, 2000, "clusters cover {total} file slots, want 2000");
    let mut seen = HashSet::new();
    for f in clusters.iter().flat_map(|c| &c.files) {
        assert!(seen.insert(f.as_str()), "file {f} in more than one cluster");
    }
    let names: HashSet<&str> = clusters.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), clusters.len(), "cluster names are not unique");
}

// scratch project removed on drop (own generator, tests/common is untouched).
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const DIRS: usize = 40;
const PER_DIR: usize = 50;

// unique fn name of file m in dir d.
fn fname(d: usize, m: usize) -> String {
    format!("f{}_{m}", d * PER_DIR + m)
}

// src/dNN/fileM.rs: defines fname(d, m); imports (plain, no alias) and calls two
// ring neighbours in its own dir, plus one fn of the next dir for every 10th file.
fn generate_dirs(tag: &str) -> Scratch {
    let root = std::env::temp_dir().join(format!("cortex_gen_{}_{tag}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    for d in 0..DIRS {
        let dir = root.join("src").join(format!("d{d:02}"));
        fs::create_dir_all(&dir).unwrap();
        for m in 0..PER_DIR {
            let mut targets = vec![(d, (m + 1) % PER_DIR), (d, (m + 2) % PER_DIR)];
            if m % 10 == 0 {
                targets.push(((d + 1) % DIRS, m));
            }
            let mut text = String::new();
            for (td, tm) in &targets {
                text.push_str(&format!(
                    "use crate::d{td:02}::file{tm}::{};\n",
                    fname(*td, *tm)
                ));
            }
            text.push_str(&format!("\npub fn {}() {{\n", fname(d, m)));
            for (td, tm) in &targets {
                text.push_str(&format!("    {}();\n", fname(*td, *tm)));
            }
            text.push_str("}\n");
            fs::write(dir.join(format!("file{m}.rs")), text).unwrap();
        }
    }
    Scratch(root)
}

#[test]
fn graph_outputs_stay_bounded_on_2000_files_with_real_edges() {
    let project = generate_dirs("graphguard_dirs");
    let mut agent = Agent::new();
    let root = project.0.to_str().unwrap();
    assert_eq!(
        agent.load_project(root),
        DIRS * PER_DIR,
        "all files indexed"
    );

    let start = Instant::now();
    let clusters = agent.clusters(root);
    let map = agent.codemap_full(root);
    let html = agent.graph_html(root);
    let took = start.elapsed();
    eprintln!(
        "graph guard (real edges): {took:?}, {} clusters, html {} bytes, map {} chars",
        clusters.len(),
        html.len(),
        map.chars().count()
    );

    // the graph must be real: few clusters, at least one sizeable one.
    assert!(
        clusters.len() < 200,
        "{} clusters: edges not resolved",
        clusters.len()
    );
    let biggest = clusters.iter().map(|c| c.files.len()).max().unwrap_or(0);
    assert!(biggest >= 10, "largest cluster has {biggest} files");

    assert!(took < Duration::from_secs(60), "took {took:?}");
    assert!(html.len() < 2_000_000, "graph.html is {} bytes", html.len());
    assert!(!html.contains("http"), "graph.html references http");
    let len = map.chars().count();
    assert!(len <= MAX_CHARS, "codemap_full {len} chars > {MAX_CHARS}");

    let total: usize = clusters.iter().map(|c| c.files.len()).sum();
    assert_eq!(total, 2000, "clusters cover {total} file slots, want 2000");
    let mut seen = HashSet::new();
    for f in clusters.iter().flat_map(|c| &c.files) {
        assert!(seen.insert(f.as_str()), "file {f} in more than one cluster");
    }
    let names: HashSet<&str> = clusters.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), clusters.len(), "cluster names are not unique");

    assert_eq!(
        html,
        agent.graph_html(root),
        "graph_html is not deterministic"
    );
}
