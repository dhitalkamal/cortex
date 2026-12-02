//! Runs the node harness in tests/js/focus_logic.js over the page's own
//! scripts: adaptive folder groups and the focus helpers (neighbours, link
//! picking, label picking). Fails when `node` is missing unless
//! CORTEX_SKIP_NODE_TESTS=1.
#[path = "common/node_harness.rs"]
mod node_harness;

#[test]
fn focus_functions_pass_the_node_harness() {
    node_harness::run_node_harness("tests/js/focus_logic.js");
}
