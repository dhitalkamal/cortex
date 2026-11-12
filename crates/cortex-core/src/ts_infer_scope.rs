//! scope of a typescript `infer X` binding: the extends type of the nearest
//! conditional type that holds it, plus that conditional's true branch. the
//! declaration can sit anywhere inside the extends type (method signature,
//! function type, tuple, template literal), so the generic "nearest
//! signature" rule in scope.rs would cut the name off too early.

use tree_sitter::Node;

use crate::walk::Up;

/// byte range an infer binding is visible in, or None when `node` is not the
/// name of an `infer_type` inside a conditional's extends type.
pub(crate) fn infer_binding_scope<'t>(node: Node<'t>, up: &impl Up<'t>) -> Option<(usize, usize)> {
    let parent = up.up(node)?;
    if parent.kind() != "infer_type" {
        return None;
    }
    let mut child = parent;
    let mut current = up.up(parent);
    while let Some(anc) = current {
        if anc.kind() == "conditional_type" {
            let right = anc.child_by_field_name("right")?;
            if right.id() == child.id() {
                let end = anc
                    .child_by_field_name("consequence")
                    .map_or(right.end_byte(), |c| c.end_byte());
                return Some((right.start_byte(), end));
            }
        }
        child = anc;
        current = up.up(anc);
    }
    None
}
