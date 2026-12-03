//! Tests for the MAP.html markup contract of the big-repo group mode (T5.4):
//! the page script chooses a mode, and the controls carry expand-all and
//! collapse-all buttons. Browser behavior cannot run in cargo tests.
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

// the opening tag and the lowercased text up to </button> for `id="<id>"`
fn button(html: &str, id: &str) -> (String, String) {
    let needle = format!("id=\"{id}\"");
    let at = html
        .find(&needle)
        .unwrap_or_else(|| panic!("no element {needle}"));
    let start = html[..at].rfind('<').unwrap();
    let end = html[at..].find('>').unwrap() + at + 1;
    let text = html[end..]
        .split("</button>")
        .next()
        .unwrap()
        .to_lowercase();
    (html[start..end].to_string(), text)
}

#[test]
fn page_script_chooses_a_mode_and_publishes_it() {
    let script = script_text(&render());
    assert!(script.contains("chooseMode"));
    assert!(script.contains("\"groups\"") || script.contains("'groups'"));
    assert!(script.contains("dataset.mode"));
}

#[test]
fn expand_all_and_collapse_all_are_native_buttons_inside_the_controls() {
    let html = render();
    let own = own_parts(&html);
    let start = own.find("id=\"map-controls\"").expect("no map-controls");
    let region = &own[start..];
    for (id, word) in [
        ("map-expand-all", "expand"),
        ("map-collapse-all", "collapse"),
    ] {
        assert!(
            region.contains(&format!("id=\"{id}\"")),
            "controls lack {id}"
        );
        let (tag, text) = button(&html, id);
        assert!(tag.starts_with("<button"), "{tag}");
        assert!(text.contains(word), "{id} text: {text}");
    }
}

#[test]
fn page_for_a_small_fixture_is_deterministic() {
    assert_eq!(render(), render());
}
