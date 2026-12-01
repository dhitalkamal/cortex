//! Runs the node harness in tests/js/view_logic.js over the page's own
//! scripts: link and label selection, the folder palette against the mark
//! colors, and label overlap placement. Fails when `node` is missing unless
//! CORTEX_SKIP_NODE_TESTS=1.
#[path = "common/node_harness.rs"]
mod node_harness;

#[test]
fn view_functions_pass_the_node_harness() {
    node_harness::run_node_harness("tests/js/view_logic.js");
}
