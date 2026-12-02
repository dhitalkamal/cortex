//! Pytest fixtures reaching a test parameter by import: `from fixtures import
//! project` makes the fixture def visible to the importing module's tests.

use super::Index;
use crate::types::{FileId, Symbol};

impl<'g> Index<'g> {
    /// Whether `file` imports the fixture name from a module whose import
    /// chain ends at `def`. Only asked for defs the cheap routes rejected.
    pub(super) fn fixture_imported_into(&self, file: FileId, def: &Symbol) -> bool {
        let Some(imps) = self.imports.get(&(file, def.name.as_str())) else {
            return false;
        };
        let from: Vec<FileId> = imps
            .iter()
            .filter(|imp| !imp.quiet)
            .filter_map(|imp| imp.module.as_deref())
            .filter_map(|prefix| {
                let key = self.target_module(file, prefix)?;
                self.modules.get(key.as_slice()).cloned()
            })
            .flatten()
            .collect();
        self.python_reexported(&def.name, &from)
            .iter()
            .any(|found| found.file == def.file && found.start_byte == def.start_byte)
    }
}
