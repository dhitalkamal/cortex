//! The pure MAP.html renderer: one self-contained page (no network) with a 3D
//! force graph of the project.
//!
//! Input contract, a JSON object:
//! - `nodes`: array, required. Each node is
//!   `{id, kind, name, path, line, public, container?}` (`kind` is "file",
//!   "function", ...; `container` is the id of the owning node).
//! - `edges`: array, required. Each edge is
//!   `{from, to, kind, confidence, path, line, column, snippet?}`; `snippet` is
//!   optional evidence text.
//!
//! Optional sections (`problems`, `entry_points` and `dead_code` drive the
//! problems overlay and the entry-point flow select; the rest are wired by
//! other tasks):
//! - `problems`: `[{kind: "cycle"|"hot_spot"|"oversized"|"dead_code", nodes: [id], note?: string}]`,
//!   the page ignores kinds it does not mark
//! - `entry_points`: `[id]`
//! - `dead_code`: `[id]`
//! - `http_links`: `[{from: id, to: id, method?: string, route?: string, path,
//!   line, column, snippet?: string}]`, a frontend node to a backend node,
//!   drawn as edges of kind "http".
//!
//! - `clusters`: `[{name, files: [id]}]`, colors files by cluster name instead
//!   of by folder.
//!
//! Size modes: up to 150 file nodes the page starts with one node per file.
//! Above that it starts with one node per group (adaptive folders of at most
//! about 40 files) with links aggregated per group pair, and a click expands a
//! group into its files. Possible edges are hidden until the checkbox is set. `document.body.dataset.mode` is "groups" while any group
//! node is visible, else "files".
//!
//! Unknown sections are ignored but still embedded. The output has no
//! timestamps or randomness, so equal input gives equal bytes. Text from the
//! data reaches the page only through textContent, never innerHTML.

use serde_json::Value;

use crate::graph_html::json_for_script;

const CSS: &str = include_str!("../assets/map/map.css");
const LIB: &str = include_str!("../assets/vendor/3d-force-graph.min.js");
const MARKUP: &str = include_str!("../assets/map/map.html");
// Order matters: the scripts share one scope and later files call earlier ones.
// Rendered order: data, model, links, flow, groups, focus, ui, layout, labels,
// select, focus_view, view (the view last, it wires everything).
const SCRIPTS: [&str; 12] = [
    include_str!("../assets/map/map_data.js"),
    include_str!("../assets/map/map_model.js"),
    include_str!("../assets/map/map_links.js"),
    include_str!("../assets/map/map_flow.js"),
    include_str!("../assets/map/map_groups.js"),
    include_str!("../assets/map/map_focus.js"),
    include_str!("../assets/map/map_ui.js"),
    include_str!("../assets/map/map_layout.js"),
    include_str!("../assets/map/map_labels.js"),
    include_str!("../assets/map/map_select.js"),
    include_str!("../assets/map/map_focus_view.js"),
    include_str!("../assets/map/map_view.js"),
];

fn require_array(v: &Value, key: &str) -> Result<(), String> {
    match v.get(key) {
        Some(Value::Array(_)) => Ok(()),
        Some(_) => Err(format!("`{key}` must be an array")),
        None => Err(format!("missing `{key}` array")),
    }
}

/// Render the page for `data`; errors when it is not an object with `nodes`
/// and `edges` arrays.
pub fn map_html_from(data: &Value) -> Result<String, String> {
    if !data.is_object() {
        return Err("map data must be an object with `nodes` and `edges`".into());
    }
    require_array(data, "nodes")?;
    require_array(data, "edges")?;
    let scripts = SCRIPTS.join("\n");
    Ok(format!(
        "<!doctype html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
<title>Cortex map</title>\n<style>\n{CSS}</style>\n</head>\n<body>\n<div id=\"graph\"></div>\n{MARKUP}\
<script type=\"application/json\" id=\"map-data\">{}</script>\n\
<script>\n{LIB}\n</script>\n<script>\n{scripts}\n</script>\n</body>\n</html>\n",
        json_for_script(data)
    ))
}
