//! Runs the node harness in tests/js/overlay_logic.js over the page's own
//! scripts (T5.3): problem marks, cycle links, reachability and entry options.
//! Fails when `node` is missing unless CORTEX_SKIP_NODE_TESTS=1.
#[path = "common/node_harness.rs"]
mod node_harness;

#[test]
fn overlay_logic_functions_pass_the_node_harness() {
    node_harness::run_node_harness("tests/js/overlay_logic.js");
}
