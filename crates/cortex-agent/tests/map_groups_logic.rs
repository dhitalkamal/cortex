//! Runs the node harness in tests/js/groups_logic.js over the page's own
//! scripts (T5.4): big-repo mode choice, group building, group links and the
//! expand/collapse state. Fails when `node` is missing unless
//! CORTEX_SKIP_NODE_TESTS=1.
#[path = "common/node_harness.rs"]
mod node_harness;

#[test]
fn group_functions_pass_the_node_harness() {
    node_harness::run_node_harness("tests/js/groups_logic.js");
}
