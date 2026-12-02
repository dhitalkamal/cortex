//! file dependency edges of js/ts dynamic imports: `import("./x")` names a
//! module without binding a name, so no resolved reference carries the edge.

use super::{Index, Resolution};
use crate::types::SymbolRole;

impl<'g> Index<'g> {
    /// Record an edge from each file to the modules its literal dynamic
    /// imports name.
    pub(super) fn add_dynamic_edges(&self, res: &mut Resolution<'g>) {
        for s in self.graph.symbols() {
            if s.role != SymbolRole::Import || s.name != crate::ts_dynamic::MARKER {
                continue;
            }
            let Some(spec) = s.module.as_deref() else {
                continue;
            };
            for &target in self.module_files(s.file, spec).iter() {
                if target != s.file {
                    res.depends_on.entry(s.file).or_default().insert(target);
                    res.depended_by.entry(target).or_default().insert(s.file);
                }
            }
        }
    }
}
