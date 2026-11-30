//! Tests for the problems and flows overlay markup (T5.3): the problems
//! checkbox, the entry-point select, the problems legend and the debug hooks.
//! The entry options are filled by the page script at runtime, so the script
//! text must mention `map-entry`; only the empty first option is static.
use cortex_agent::map_page::map_html_from;
use serde_json::{json, Value};

const BANNER: &str = "// Version 1.80.2 3d-force-graph";
const DATA_OPEN: &str = "<script type=\"application/json\" id=\"map-data\">";

fn sample() -> Value {
    json!({
        "nodes": [
            {"id": "a.py", "kind": "file", "name": "a.py", "path": "a.py", "line": 1, "public": true},
            {"id": "b.py", "kind": "file", "name": "b.py", "path": "b.py", "line": 1, "public": true}
        ],
        "edges": [
            {"from": "a.py", "to": "b.py", "kind": "imports", "confidence": "exact",
             "path": "a.py", "line": 1, "column": 1}
        ],
        "problems": [{"kind": "cycle", "nodes": ["a.py", "b.py"]}],
        "entry_points": ["a.py"],
        "dead_code": ["b.py"],
        "http_links": []
    })
}

fn render() -> String {
    map_html_from(&sample()).expect("render failed")
}

fn own_parts(html: &str) -> String {
    let ds = html.find(DATA_OPEN).expect("no data block");
    let de = html[ds..].find("</script>").expect("data block open") + ds + "</script>".len();
    let mut out = format!("{}{}", &html[..ds], &html[de..]);
    let b = out.find(BANNER).expect("no vendored banner");
    let start = out[..b].rfind("<script>").expect("no vendored script open");
    let end = out[b..].find("\n</script>").expect("vendored not closed") + b + "\n</script>".len();
    out.replace_range(start..end, "");
    out
}

fn script_text(html: &str) -> String {
    let own = own_parts(html);
    let mut text = String::new();
    let mut rest = own.as_str();
    while let Some(s) = rest.find("<script>") {
        let body = &rest[s + "<script>".len()..];
        let e = body.find("</script>").expect("script not closed");
        text.push_str(&body[..e]);
        rest = &body[e..];
    }
    text
}

fn tag_with_id(html: &str, id: &str) -> String {
    let needle = format!("id=\"{id}\"");
    let at = html
        .find(&needle)
        .unwrap_or_else(|| panic!("no element {needle}"));
    let start = html[..at].rfind('<').unwrap();
    let end = html[at..].find('>').unwrap() + at + 1;
    html[start..end].to_string()
}

fn label_text(html: &str, id: &str) -> String {
    let p = html
        .find(&format!("<label for=\"{id}\""))
        .unwrap_or_else(|| panic!("no label for {id}"));
    let body = &html[p..];
    let gt = body.find('>').unwrap();
    let end = body.find("</label>").expect("label not closed");
    body[gt + 1..end].to_lowercase()
}

// the controls region: from #map-controls to the edge legend that follows it
fn controls_region(html: &str) -> String {
    let own = own_parts(html);
    let start = own.find("id=\"map-controls\"").expect("no map-controls");
    let end = own.find("id=\"map-legend\"").expect("no map-legend");
    assert!(start < end, "map-controls must come before map-legend");
    own[start..end].to_string()
}

#[test]
fn problems_checkbox_is_checked_by_default_with_a_label_inside_the_controls() {
    let html = render();
    let tag = tag_with_id(&html, "overlay-problems");
    assert!(tag.starts_with("<input"), "{tag}");
    assert!(tag.contains("type=\"checkbox\""), "{tag}");
    assert!(tag.contains("checked"), "{tag}");
    assert!(!label_text(&html, "overlay-problems").trim().is_empty());
    assert!(controls_region(&html).contains("id=\"overlay-problems\""));
}

#[test]
fn entry_select_is_native_labeled_and_starts_with_an_empty_option() {
    let html = render();
    let tag = tag_with_id(&html, "map-entry");
    assert!(tag.starts_with("<select"), "{tag}");
    assert!(!label_text(&html, "map-entry").trim().is_empty());
    let region = controls_region(&html);
    let at = region
        .find("id=\"map-entry\"")
        .expect("select not in controls");
    let after = &region[at..];
    let first = after.find("<option").expect("select has no option");
    let opt = &after[first..after[first..].find('>').unwrap() + first + 1];
    assert!(
        opt.contains("value=\"\""),
        "first option must be empty: {opt}"
    );
}

#[test]
fn page_script_fills_the_entry_select_at_runtime() {
    assert!(script_text(&render()).contains("map-entry"));
}

#[test]
fn problems_legend_names_cycle_hot_spot_dead_code_and_entry_point() {
    let html = render();
    let p = html
        .find("id=\"map-problems-legend\"")
        .expect("no map-problems-legend");
    let legend = html[p..].to_lowercase();
    let legend = legend.split("</div>").next().unwrap();
    for term in ["cycle", "hot spot", "dead code", "entry point"] {
        assert!(legend.contains(term), "legend lacks {term}");
    }
}

#[test]
fn page_script_exposes_the_problems_and_reached_debug_hooks() {
    let script = script_text(&render());
    assert!(script.contains("dataset.problems"));
    assert!(script.contains("dataset.reached"));
}
