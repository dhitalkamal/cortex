//! Python source roots: where a one-segment absolute import (`import util`)
//! may point. Python puts the importing script's directory (or the project
//! root) on the path, never a nested package dir, so `from json import x` in
//! `app/main.py` must not bind to `app/json.py`.

use std::collections::{HashMap, HashSet};

use crate::graph::Graph;
use crate::lang::Lang;

/// Directory facts for the loaded python files.
pub(super) struct PyRoots {
    /// raw dirs that hold a loaded `__init__.py`
    pkg_dirs: HashSet<String>,
    /// common ancestor of every loaded python file's dir
    root: String,
    /// module key -> dir its module sits in (a package's parent dir)
    parents: HashMap<Vec<String>, String>,
}

impl PyRoots {
    pub(super) fn build(graph: &Graph) -> Self {
        let mut pkg_dirs = HashSet::new();
        let mut parents: HashMap<Vec<String>, String> = HashMap::new();
        let mut dirs: Vec<&str> = Vec::new();
        let paths: HashMap<_, _> = graph.raw_paths().collect();
        for (f, key) in graph.modules() {
            if graph.lang_of(*f) != Some(Lang::Python) {
                continue;
            }
            let dir = graph.raw_dir_of(*f);
            dirs.push(dir);
            let is_init = paths
                .get(f)
                .and_then(|p| p.rsplit('/').next())
                .is_some_and(|n| n.starts_with("__init__."));
            let parent = if is_init {
                pkg_dirs.insert(dir.to_string());
                parent_dir(dir).to_string()
            } else {
                dir.to_string()
            };
            // smallest parent wins so the pick does not depend on hash order
            let slot = parents.entry(key.clone()).or_insert_with(|| parent.clone());
            if parent < *slot {
                *slot = parent;
            }
        }
        let mut this = Self {
            pkg_dirs,
            root: String::new(),
            parents,
        };
        // the root is the common ancestor of the files' source roots, not of
        // their own dirs, so a lone package still has its parent as the root
        let mut root: Option<Vec<&str>> = None;
        for dir in dirs {
            let segs: Vec<&str> = this
                .source_root(dir)
                .split('/')
                .filter(|s| !s.is_empty())
                .collect();
            root = Some(match root {
                None => segs,
                Some(r) => r
                    .into_iter()
                    .zip(segs)
                    .take_while(|(a, b)| a == b)
                    .map(|(a, _)| a)
                    .collect(),
            });
        }
        this.root = root.unwrap_or_default().join("/");
        this
    }

    /// The directory python would put on the path for a file in `dir`: the
    /// first ancestor (itself included) that is not a package.
    fn source_root<'a>(&'a self, dir: &'a str) -> &'a str {
        let mut d = dir;
        while self.pkg_dirs.contains(d) {
            d = parent_dir(d);
        }
        d
    }

    /// Whether `key`'s module sits at a source root for a file in `dir`.
    pub(super) fn at_root(&self, key: &[String], dir: &str) -> bool {
        self.parents
            .get(key)
            .is_some_and(|p| p == self.source_root(dir) || *p == self.root)
    }
}

fn parent_dir(dir: &str) -> &str {
    dir.rsplit_once('/').map(|(p, _)| p).unwrap_or("")
}
