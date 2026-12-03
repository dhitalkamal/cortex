//! Narrowing a bare workspace-package specifier to the package's files.

use super::ts_modules::under_dir;
use super::Index;
use crate::types::FileId;

impl<'g> Index<'g> {
    /// True when `spec` names an npm package from `file`: bare-looking, not a
    /// workspace package, and not claimed by a tsconfig/jsconfig `paths`
    /// alias that applies to the importing file (`@ui/x` may be an alias).
    pub(super) fn is_external_import(&self, file: FileId, spec: &str) -> bool {
        crate::module::is_bare_package_specifier(spec)
            && !self.graph.packages().is_workspace(spec)
            && self
                .graph
                .ts_aliases()
                .resolve_for(self.graph.raw_dir_of(file), spec)
                .is_none()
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
