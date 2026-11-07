//! Cargo targets inside one package. A package with a library and binary
//! targets keys both under one crate, so a module path can name a file in
//! each: bat has src/input.rs (library) and src/bin/bat/input.rs (binary),
//! and both are `input` under bat's crate root. These pick the target a path
//! means.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::Index;
use crate::types::FileId;

/// Each file's target root (the directory of the nearest `lib.rs` or
/// `main.rs` at or above it), and the roots holding a `lib.rs`.
#[derive(Default)]
pub(super) struct CargoTargets {
    root: HashMap<FileId, String>,
    lib_roots: HashSet<String>,
}

impl Index<'_> {
    fn cargo_targets(&self) -> Rc<CargoTargets> {
        if let Some(t) = self.memo.cargo_targets.borrow().as_ref() {
            return t.clone();
        }
        let mut lib_roots = HashSet::new();
        let mut roots = HashSet::new();
        for (_, p) in self.graph.raw_paths() {
            if let Some(dir) = p.strip_suffix("/lib.rs") {
                lib_roots.insert(dir.to_string());
                roots.insert(dir.to_string());
            } else if let Some(dir) = p.strip_suffix("/main.rs") {
                roots.insert(dir.to_string());
            }
        }
        let mut root = HashMap::new();
        for (f, p) in self.graph.raw_paths() {
            let mut dir = p.as_str();
            while let Some((head, _)) = dir.rsplit_once('/') {
                if roots.contains(head) {
                    root.insert(*f, head.to_string());
                    break;
                }
                dir = head;
            }
        }
        let t = Rc::new(CargoTargets { root, lib_roots });
        *self.memo.cargo_targets.borrow_mut() = Some(t.clone());
        t
    }

    /// The files among `files` that a rust module path written in `file`
    /// means. A path headed by a crate name (`bat::assets`) names the
    /// library, whatever target it is written in; any other (`crate::input`,
    /// `self::x`, a child module) stays in `file`'s own target. Nothing left
    /// keeps all.
    pub(super) fn module_path_files(
        &self,
        file: FileId,
        prefix: &str,
        files: Vec<FileId>,
    ) -> Vec<FileId> {
        if files.len() < 2 {
            return files;
        }
        let head = prefix.split("::").next().unwrap_or(prefix);
        let by_crate = !matches!(head, "crate" | "self" | "super") && self.graph.is_crate(head);
        if by_crate {
            let t = self.cargo_targets();
            let lib = |f: &FileId| t.root.get(f).is_some_and(|r| t.lib_roots.contains(r));
            return keep_or_all(files, lib);
        }
        self.in_target_of(file, files)
    }

    /// The files among `files` in `anchor`'s own target. Nothing there keeps
    /// all.
    pub(super) fn in_target_of(&self, anchor: FileId, files: Vec<FileId>) -> Vec<FileId> {
        if files.len() < 2 {
            return files;
        }
        let t = self.cargo_targets();
        let mine = t.root.get(&anchor);
        keep_or_all(files, |f| t.root.get(f) == mine)
    }
}

fn keep_or_all(files: Vec<FileId>, keep: impl Fn(&FileId) -> bool) -> Vec<FileId> {
    let kept: Vec<FileId> = files.iter().copied().filter(|f| keep(f)).collect();
    if kept.is_empty() {
        files
    } else {
        kept
    }
}
