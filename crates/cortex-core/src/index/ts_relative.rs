//! Narrowing a relative js/ts specifier to the files its path names.

use super::Index;
use crate::lang::Lang;
use crate::types::FileId;

impl<'g> Index<'g> {
    /// Narrow `files` (all sharing the specifier's module key, which drops
    /// everything up to the last `src/`) to the ones a relative `spec` names
    /// from `file`'s directory: `name.ext` there, or `name/index.ext`.
    /// Nothing left keeps all.
    pub(super) fn relative_files(
        &self,
        file: FileId,
        spec: &str,
        files: Vec<FileId>,
    ) -> Vec<FileId> {
        let g = self.graph;
        if files.len() < 2
            || !matches!(
                g.lang_of(file),
                Some(Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
            )
        {
            return files;
        }
        let mut parts: Vec<&str> = g
            .raw_dir_of(file)
            .split('/')
            .filter(|p| !p.is_empty())
            .collect();
        for seg in spec.split('/') {
            match seg {
                "" | "." => {}
                ".." => {
                    parts.pop();
                }
                s => parts.push(s),
            }
        }
        let path = parts.join("/");
        let parent = path.rsplit_once('/').map_or("", |(d, _)| d);
        let near: Vec<FileId> = files
            .iter()
            .copied()
            .filter(|f| matches!(g.raw_dir_of(*f), d if d == parent || d == path))
            .collect();
        if near.is_empty() {
            files
        } else {
            near
        }
    }
}
