//! Tests for the MAP.html controls markup (T5.2 views): search, edge kind and
//! confidence filters, reset camera, legend, tooltip, keyboard access, and the
//! safety of the page's own script. Browser behavior cannot run in cargo
//! tests, so these pin the markup contract the page script relies on.
use cortex_agent::map_page::map_html_from;
use serde_json::{json, Value};

const BANNER: &str = "// Version 1.80.2 3d-force-graph";
const DATA_OPEN: &str = "<script type=\"application/json\" id=\"map-data\">";
const KINDS: [&str; 5] = ["imports", "calls", "references", "inherits", "http"];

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
        "http_links": []
    })
}

fn render() -> String {
    map_html_from(&sample()).expect("render failed")
}

// the page with the data block and the vendored library block cut out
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

// text inside the page's own inline scripts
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

// the opening tag that carries `id="<id>"`
fn tag_with_id(html: &str, id: &str) -> String {
    let needle = format!("id=\"{id}\"");
    let at = html
        .find(&needle)
        .unwrap_or_else(|| panic!("no element {needle}"));
    let start = html[..at].rfind('<').unwrap();
    let end = html[at..].find('>').unwrap() + at + 1;
    html[start..end].to_string()
}

// text of `<label for="id">...</label>`, lowercased
fn label_text(html: &str, id: &str) -> String {
    let p = html
        .find(&format!("<label for=\"{id}\""))
        .unwrap_or_else(|| panic!("no label for {id}"));
    let body = &html[p..];
    let gt = body.find('>').unwrap();
    let end = body.find("</label>").expect("label not closed");
    body[gt + 1..end].to_lowercase()
}

#[test]
fn page_has_exactly_one_search_input_with_an_aria_label() {
    let html = render();
    let searches = html
        .split("<input")
        .skip(1)
        .filter(|t| t.split('>').next().unwrap().contains("type=\"search\""))
        .count();
    assert_eq!(searches, 1);
    let tag = tag_with_id(&html, "map-search");
    assert!(tag.starts_with("<input"), "{tag}");
    assert!(tag.contains("type=\"search\""), "{tag}");
    assert!(tag.contains("aria-label=\""), "{tag}");
    assert!(!tag.contains("aria-label=\"\""), "{tag}");
}

#[test]
fn each_edge_kind_but_contains_has_a_checked_checkbox_with_a_label() {
    let html = render();
    for kind in KINDS {
        let id = format!("kind-{kind}");
        let tag = tag_with_id(&html, &id);
        assert!(tag.starts_with("<input"), "{tag}");
        assert!(tag.contains("type=\"checkbox\""), "{tag}");
        assert!(tag.contains("checked"), "{tag}");
        assert!(
            !label_text(&html, &id).trim().is_empty(),
            "empty label {id}"
        );
    }
    assert!(!html.contains("kind-contains"));
}

#[test]
fn possible_confidence_has_an_unchecked_checkbox_with_a_label() {
    let html = render();
    let tag = tag_with_id(&html, "conf-possible");
    assert!(tag.contains("type=\"checkbox\""), "{tag}");
    assert!(!tag.contains("checked"), "{tag}");
    assert!(label_text(&html, "conf-possible").contains("possible"));
}

#[test]
fn reset_camera_is_a_native_button() {
    let html = render();
    let tag = tag_with_id(&html, "map-reset");
    assert!(tag.starts_with("<button"), "{tag}");
    let p = html.find(&tag).unwrap();
    let text = html[p..].split("</button>").next().unwrap().to_lowercase();
    assert!(text.contains("reset"), "{text}");
}

#[test]
fn legend_names_all_five_edge_kinds() {
    let html = render();
    let p = html.find("id=\"map-legend\"").expect("no map-legend");
    let legend = html[p..].to_lowercase();
    let legend = legend.split("</div>").next().unwrap();
    for kind in KINDS {
        assert!(legend.contains(kind), "legend lacks {kind}");
    }
}

#[test]
fn tooltip_is_a_polite_status_region() {
    let html = render();
    let tag = tag_with_id(&html, "map-tip");
    assert!(tag.contains("role=\"status\""), "{tag}");
    assert!(tag.contains("aria-live=\"polite\""), "{tag}");
}

#[test]
fn controls_container_holds_every_control_and_no_positive_tabindex() {
    let html = render();
    let own = own_parts(&html);
    let start = own.find("id=\"map-controls\"").expect("no map-controls");
    let region = &own[start..];
    for id in [
        "map-search",
        "kind-imports",
        "kind-calls",
        "kind-references",
        "kind-inherits",
        "kind-http",
        "conf-possible",
        "map-reset",
    ] {
        assert!(
            region.contains(&format!("id=\"{id}\"")),
            "controls lack {id}"
        );
    }
    let mut rest = own.as_str();
    while let Some(p) = rest.find("tabindex=\"") {
        let v = &rest[p + 10..];
        let n: i64 = v.split('"').next().unwrap().parse().unwrap_or(0);
        assert!(n <= 0, "positive tabindex {n}");
        rest = v;
    }
}

#[test]
fn page_script_never_writes_html_or_evals() {
    let script = script_text(&render());
    assert!(!script.is_empty());
    for bad in [
        "innerHTML",
        "outerHTML",
        "insertAdjacentHTML",
        "document.write",
        "eval(",
    ] {
        assert!(!script.contains(bad), "script contains {bad}");
    }
}

#[test]
fn page_script_exposes_the_dataset_debug_hooks() {
    let script = script_text(&render());
    assert!(script.contains("dataset.mode"));
    assert!(script.contains("dataset.nodes"));
}

#[test]
fn render_is_deterministic_and_own_parts_have_no_external_references() {
    assert_eq!(render(), render());
    let own = own_parts(&render());
    for bad in ["<link", "<script src", "http://", "https://"] {
        assert!(!own.contains(bad), "own parts contain {bad}");
    }
}

#[test]
fn css_supports_dark_scheme_and_styles_the_controls() {
    let html = render();
    let s = html.find("<style>").unwrap();
    let e = html.find("</style>").unwrap();
    let css = &html[s..e];
    assert!(css.contains("prefers-color-scheme: dark"));
    assert!(css.contains("#map-controls"));
}
