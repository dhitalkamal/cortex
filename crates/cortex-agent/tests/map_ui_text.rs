//! Runs the node harness in tests/js/ui_text.js over the page's own scripts:
//! edge tooltip text (describeLink) and the hex to rgba helper. Fails when
//! `node` is missing unless CORTEX_SKIP_NODE_TESTS=1.
#[path = "common/node_harness.rs"]
mod node_harness;

#[test]
fn ui_text_functions_pass_the_node_harness() {
    node_harness::run_node_harness("tests/js/ui_text.js");
}
