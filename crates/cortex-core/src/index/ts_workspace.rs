//! Narrowing a bare workspace-package specifier to the package's files.

use super::ts_modules::under_dir;
use super::Index;
use crate::types::FileId;

impl<'g> Index<'g> {
    /// True when `spec` names an npm package from `file`: bare-looking, not a
    /// workspace package, and not claimed by a tsconfig/jsconfig `paths`
    /// alias that applies to the importing file (`@ui/x` may be an alias).
    /// An alias whose target is no loaded project file stays external: the
    /// pattern may only look like a package scope (`@types/*` style).
    pub(super) fn is_external_import(&self, file: FileId, spec: &str) -> bool {
        if !crate::module::is_bare_package_specifier(spec)
            || self.graph.packages().is_workspace(spec)
        {
            return false;
        }
        let dir = self.graph.raw_dir_of(file);
        let aliases = self.graph.ts_aliases();
        let (Some(key), Some(path)) = (
            aliases.resolve_for(dir, spec),
            aliases.target_path_for(dir, spec),
        ) else {
            return true;
        };
        let parent = near_parent(&path);
        !self.modules.get(&key).is_some_and(|files| {
            files
                .iter()
                .any(|f| is_near(self.graph.raw_dir_of(*f), &path, parent))
        })
    }

    /// Narrow `files` (all sharing the specifier's module key, which drops
    /// everything up to the last `src/`) to the ones under the package
    /// directory `dir`. Nothing left keeps all.
    pub(super) fn workspace_files(&self, dir: &str, files: Vec<FileId>) -> Vec<FileId> {
        if files.len() < 2 {
            return files;
        }
        let inside: Vec<FileId> = files
            .iter()
            .copied()
            .filter(|f| under_dir(self.graph.raw_dir_of(*f), dir))
            .collect();
        if inside.is_empty() {
            files
        } else {
            inside
        }
    }
}

/// Directory part of an aliased target path.
pub(super) fn near_parent(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}

/// A file dir that is the alias target's parent dir or the target itself.
pub(super) fn is_near(file_dir: &str, path: &str, parent: &str) -> bool {
    file_dir == parent || file_dir == path
}
