//! Offline graph page: clusters as circles, weighted links as lines, member
//! files positioned inside their cluster and revealed by the inline script.
//! One self-contained html string, no external references.

use std::collections::BTreeMap;

use cortex_core::index::Index;
use cortex_core::refgraph::file_graph;
use serde_json::{json, Value};

use crate::agent::Agent;
use crate::graph_layout::layout;
use crate::graph_script::{SCRIPT, STYLE};

/// fixed layout seed so the page is reproducible
const SEED: u64 = 0x00C0_FFEE;
/// keeps the page under ~2 MB at 2000 files
const MAX_FILE_LINKS: usize = 5000;
/// cluster centers are mapped into [PAD, 1000 - PAD] so circles stay visible
const PAD: f64 = 150.0;

/// at most one decimal, and no negative zero
fn r1(v: f64) -> f64 {
    let r = (v * 10.0).round() / 10.0;
    if r == 0.0 {
        0.0
    } else {
        r
    }
}

/// escape text for html element content and quoted attribute values
fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            c => out.push(c),
        }
    }
    out
}

/// json safe to embed in a script element: < > & become \u escapes, which
/// json parsers decode back to the same characters
pub(crate) fn json_for_script(v: &Value) -> String {
    v.to_string()
        .replace('<', "\\u003c")
        .replace('>', "\\u003e")
        .replace('&', "\\u0026")
}

/// circle radius grows with the square root of the file count
fn radius(files: usize) -> f64 {
    r1(12.0 + 6.0 * (files as f64).sqrt())
}

impl Agent {
    /// Self-contained html page of the reference graph under `root`.
    pub fn graph_html(&self, root: &str) -> String {
        let clusters = self.clusters(root);
        let engine = &self.engine;
        let graph = engine.graph();
        let index = Index::new(graph);
        let res = index.resolve_all();
        let fg = file_graph(engine, &res);

        // file links among files under root, as (from, to) relative paths
        let prefix = format!("{}/", root.trim_end_matches('/'));
        let mut links: Vec<(String, String, u32)> = Vec::new();
        for (&(a, b), &w) in &fg.edges {
            if let (Some(from), Some(to)) = (
                fg.files[a].strip_prefix(&prefix),
                fg.files[b].strip_prefix(&prefix),
            ) {
                links.push((from.to_string(), to.to_string(), w));
            }
        }
        let file_links_total = links.len();

        // owning cluster index per file
        let mut owner: BTreeMap<&str, usize> = BTreeMap::new();
        for (ci, c) in clusters.iter().enumerate() {
            for f in &c.files {
                owner.insert(f.as_str(), ci);
            }
        }

        // cluster links: undirected pairs, weight summed over crossing files
        let mut pairs: BTreeMap<(usize, usize), u32> = BTreeMap::new();
        for (from, to, w) in &links {
            if let (Some(&a), Some(&b)) = (owner.get(from.as_str()), owner.get(to.as_str())) {
                if a != b {
                    *pairs.entry((a.min(b), a.max(b))).or_insert(0) += w;
                }
            }
        }

        // cluster centers from the force layout, padded into the view box
        let pts = layout(clusters.len(), &pairs, SEED);
        let centers: Vec<(f64, f64)> = pts
            .iter()
            .map(|&(x, y)| {
                let s = (1000.0 - 2.0 * PAD) / 1000.0;
                (r1(PAD + x * s), r1(PAD + y * s))
            })
            .collect();

        let mut cluster_json = Vec::new();
        for (ci, c) in clusters.iter().enumerate() {
            // files laid out by their own links, inside the cluster only
            let local: BTreeMap<&str, usize> = c
                .files
                .iter()
                .enumerate()
                .map(|(i, f)| (f.as_str(), i))
                .collect();
            let mut inner: BTreeMap<(usize, usize), u32> = BTreeMap::new();
            for (from, to, w) in &links {
                if let (Some(&a), Some(&b)) = (local.get(from.as_str()), local.get(to.as_str())) {
                    *inner.entry((a.min(b), a.max(b))).or_insert(0) += w;
                }
            }
            let fpts = layout(c.files.len(), &inner, SEED ^ ci as u64);
            let files: Vec<Value> = c
                .files
                .iter()
                .zip(&fpts)
                .map(|(f, &(x, y))| json!({"path": f, "x": r1(x), "y": r1(y)}))
                .collect();
            cluster_json.push(json!({
                "name": c.name,
                "x": centers[ci].0,
                "y": centers[ci].1,
                "r": radius(c.files.len()),
                "files": files,
            }));
        }

        let link_json: Vec<Value> = pairs
            .iter()
            .map(|(&(a, b), &w)| json!({"from": clusters[a].name, "to": clusters[b].name, "weight": w}))
            .collect();

        // heaviest first, ties by path, so the cap is deterministic
        links.sort_by(|x, y| {
            y.2.cmp(&x.2)
                .then_with(|| x.0.cmp(&y.0))
                .then_with(|| x.1.cmp(&y.1))
        });
        links.truncate(MAX_FILE_LINKS);
        let file_link_json: Vec<Value> = links
            .iter()
            .map(|(f, t, w)| json!({"from": f, "to": t, "weight": w}))
            .collect();

        let data = json!({
            "clusters": cluster_json,
            "links": link_json,
            "file_links": file_link_json,
            "file_links_total": file_links_total,
        });

        // static svg: links first so circles draw over them
        let mut lines = String::new();
        for (&(a, b), &w) in &pairs {
            lines.push_str(&format!(
                "<line class=\"cl\" data-from=\"{}\" data-to=\"{}\" data-weight=\"{}\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" stroke-width=\"{}\"></line>",
                esc(&clusters[a].name),
                esc(&clusters[b].name),
                w,
                centers[a].0,
                centers[a].1,
                centers[b].0,
                centers[b].1,
                r1(1.0 + (f64::from(w)).ln().max(0.0)),
            ));
        }
        let mut circles = String::new();
        let mut labels = String::new();
        for (c, &(x, y)) in clusters.iter().zip(&centers) {
            circles.push_str(&format!(
                "<circle class=\"c\" data-cluster=\"{}\" cx=\"{}\" cy=\"{}\" r=\"{}\"></circle>",
                esc(&c.name),
                x,
                y,
                radius(c.files.len()),
            ));
            labels.push_str(&format!(
                "<text x=\"{}\" y=\"{}\">{}</text>",
                x,
                y,
                esc(&c.name)
            ));
        }

        format!(
            "<!doctype html>\n<html><head><meta charset=\"utf-8\"><title>cortex graph</title>\n<style>{STYLE}</style></head>\n<body>\n<div id=\"bar\"><input id=\"search\" type=\"search\" placeholder=\"search clusters and files\"></div>\n<div id=\"tip\"></div>\n<svg id=\"g\" viewBox=\"0 0 1000 1000\"><g>{lines}</g><g>{circles}</g><g>{labels}</g><g id=\"files\"></g></svg>\n<script type=\"application/json\" id=\"graph-data\">{}</script>\n<script>{SCRIPT}</script>\n</body></html>\n",
            json_for_script(&data)
        )
    }
}
