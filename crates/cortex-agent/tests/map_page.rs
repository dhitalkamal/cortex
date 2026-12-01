// tests for cortex_agent::map_page::map_html_from: the pure MAP.html renderer.
// pinned: one `<script type="application/json" id="map-data">` block holding
// the input value, escaped so the text has no `<`, `>` or `&`.
use cortex_agent::map_page::map_html_from;
use serde_json::{json, Value};

const OPEN: &str = "<script type=\"application/json\" id=\"map-data\">";

fn sample() -> Value {
    json!({
        "nodes": [
            {"id": "a.py", "kind": "file", "name": "a.py", "path": "a.py", "line": 1, "public": true},
            {"id": "b.py::f", "kind": "function", "name": "f", "path": "b.py", "line": 3,
             "public": false, "container": "b.py"}
        ],
        "edges": [
            {"from": "a.py", "to": "b.py", "kind": "imports", "confidence": "exact",
             "path": "a.py", "line": 1, "column": 1}
        ],
        "problems": [{"note": "carried"}],
        "entry_points": ["a.py"],
        "dead_code": [],
        "http_links": [{"x": 1}]
    })
}

fn render(v: &Value) -> String {
    map_html_from(v).expect("render failed")
}

// text of the single data block
fn block_text(html: &str) -> String {
    assert_eq!(html.matches(OPEN).count(), 1, "need exactly one data block");
    let start = html.find(OPEN).unwrap() + OPEN.len();
    let end = html[start..].find("</script>").expect("block not closed") + start;
    html[start..end].to_string()
}

fn data_of(html: &str) -> Value {
    serde_json::from_str(&block_text(html)).expect("block is not json")
}

#[test]
fn page_starts_with_doctype_and_embeds_the_input_unchanged() {
    let input = sample();
    let html = render(&input);
    assert!(
        html.starts_with("<!doctype html>"),
        "{}",
        &html[..40.min(html.len())]
    );
    assert_eq!(data_of(&html), input);
}

#[test]
fn hostile_text_is_escaped_in_the_data_block_and_round_trips() {
    let mut input = sample();
    input["nodes"][0]["name"] =
        json!("</script><script>alert(1)</script> <!-- a & b \u{e9}\u{4e2d}");
    input["nodes"][0]["path"] = json!("dir/<x>&y/\u{1f600}.py");
    input["problems"] = json!([{"snippet": "if a < b && c > d { </script> }"}]);
    let html = render(&input);
    let text = block_text(&html);
    for bad in ['<', '>', '&'] {
        assert!(!text.contains(bad), "block contains {bad:?}");
    }
    assert_eq!(data_of(&html), input);
}

#[test]
fn same_input_twice_gives_byte_identical_output() {
    assert_eq!(render(&sample()), render(&sample()));
}

#[test]
fn page_is_self_contained_with_the_vendored_library_once() {
    let html = render(&sample());
    for bad in ["<link", "<script src", "<img", "@import", "url(http"] {
        assert!(!html.contains(bad), "page contains {bad}");
    }
    assert_eq!(html.matches("// Version 1.80.2 3d-force-graph").count(), 1);
    assert!(html.contains("ForceGraph3D"));
}

#[test]
fn page_has_viewport_charset_dark_scheme_and_title() {
    let html = render(&sample());
    assert!(html.contains("<meta name=\"viewport\""));
    assert!(html.contains("<meta charset=\"utf-8\">"));
    assert!(html.contains("prefers-color-scheme: dark"));
    assert!(html.contains("<title>"));
}

fn err_of(v: Value) -> String {
    map_html_from(&v)
        .expect_err("should be invalid")
        .to_lowercase()
}

#[test]
fn non_object_input_is_an_error() {
    assert!(map_html_from(&json!([1, 2])).is_err());
    assert!(map_html_from(&json!("x")).is_err());
}

#[test]
fn missing_nodes_is_an_error_naming_nodes() {
    assert!(err_of(json!({"edges": []})).contains("nodes"));
}

#[test]
fn nodes_not_an_array_is_an_error_naming_nodes() {
    assert!(err_of(json!({"nodes": {}, "edges": []})).contains("nodes"));
}

#[test]
fn missing_edges_is_an_error_naming_edges() {
    assert!(err_of(json!({"nodes": []})).contains("edges"));
}

#[test]
fn empty_graph_is_ok() {
    let html = map_html_from(&json!({"nodes": [], "edges": []})).expect("empty graph is valid");
    assert!(html.starts_with("<!doctype html>"));
}

#[test]
fn page_carries_the_focus_and_adaptive_group_functions() {
    let html = render(&sample());
    for f in [
        "function neighborIds",
        "function pickLinks",
        "function labelNodes",
        "function adaptiveGroups",
    ] {
        assert!(html.contains(f), "page lacks {f}");
    }
}
