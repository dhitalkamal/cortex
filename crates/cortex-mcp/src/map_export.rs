//! The map_export tool: the typed code graph as one-line MAP.json next to
//! CODEMAP.md. Built from a scratch agent over the project on disk so live
//! edits never leak in, and byte-identical for the same project and args.

use std::path::{Path, PathBuf};

use cortex_agent::{Agent, CodeGraph, EdgeKind};
use serde::Serialize;
use serde_json::{json, Value};

use crate::cache::{resolve, write_artifact};
use crate::format::Format;
use crate::scope::is_rooted;

const MAP_FILE: &str = "MAP.json";
// separate from manifest.json, which belongs to codemap: sharing it would let
// either tool make the other's artifact look fresh
const FRESH_FILE: &str = "map-fresh.json";

struct Params {
    root: Option<String>,
    include_possible: bool,
    kinds: Option<Vec<EdgeKind>>,
    format: Format,
}

impl Params {
    fn parse(args: &Value) -> Result<Params, String> {
        let root = match args.get("root") {
            None => None,
            Some(Value::String(s)) => Some(s.clone()),
            Some(_) => return Err("root must be a string".to_string()),
        };
        let include_possible = match args.get("include_possible") {
            None => false,
            Some(Value::Bool(b)) => *b,
            Some(_) => return Err("include_possible must be a boolean".to_string()),
        };
        let kinds = match args.get("kinds") {
            None => None,
            Some(Value::Array(items)) => Some(parse_kinds(items)?),
            Some(_) => return Err("kinds must be an array of strings".to_string()),
        };
        Ok(Params {
            root,
            include_possible,
            kinds,
            format: Format::parse(args)?,
        })
    }

    // the arguments the file content depends on (not format)
    fn key(&self) -> Value {
        let kinds: Option<Vec<&str>> = self
            .kinds
            .as_ref()
            .map(|ks| ks.iter().map(|k| k.as_str()).collect());
        json!({ "root": self.root, "include_possible": self.include_possible, "kinds": kinds })
    }
}

fn parse_kinds(items: &[Value]) -> Result<Vec<EdgeKind>, String> {
    items
        .iter()
        .map(|v| {
            let name = v
                .as_str()
                .ok_or_else(|| "kinds must be an array of strings".to_string())?;
            EdgeKind::parse(name).ok_or_else(|| {
                let all: Vec<&str> = EdgeKind::ALL.iter().map(|k| k.as_str()).collect();
                format!("unknown kind {name}: allowed kinds are {}", all.join(", "))
            })
        })
        .collect()
}

// compact json of plain data, which cannot fail to serialize
fn ser<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_default()
}

// fixed key order, one line: the header first so a reader can stop early
fn file_text(root_arg: Option<&str>, g: &CodeGraph) -> String {
    format!(
        "{{\"version\":1,\"cortex\":\"{}\",\"root\":{},\"counts\":{},\"nodes\":{},\"edges\":{},\"ambiguous\":{}}}\n",
        env!("CARGO_PKG_VERSION"),
        ser(&root_arg),
        ser(&g.counts()),
        ser(&g.nodes),
        ser(&g.edges),
        ser(&g.ambiguous),
    )
}

fn summary(g: &CodeGraph) -> String {
    let c = g.counts();
    let kinds: Vec<String> = c.by_kind.iter().map(|(k, n)| format!("{k} {n}")).collect();
    format!(
        "{} nodes, {} edges | by kind: {} | by confidence: exact {}, possible {} | ambiguous uses {}",
        c.nodes,
        c.edges,
        kinds.join(", "),
        c.by_confidence["exact"],
        c.by_confidence["possible"],
        c.ambiguous_uses
    )
}

/// Run the map_export tool: writes MAP.json (rewritten only when the project
/// or the arguments changed, or the file is gone) and returns its path plus a
/// count summary, or the header as pretty json with `format: "json"`.
pub fn map_export_tool(
    args: &Value,
    root: Option<&str>,
    injected: Option<&PathBuf>,
) -> Result<String, String> {
    let root = root.ok_or_else(|| "no project loaded".to_string())?;
    let p = Params::parse(args)?;
    let dir = resolve(injected, Path::new(root));
    let manifest = cortex_agent::manifest::Manifest::build(Path::new(root))?;
    let stamp = ser(&json!({ "manifest": manifest, "args": p.key() }));

    // scratch agent: the live one may hold unsaved edits
    let mut scratch = Agent::new();
    scratch.load_project(root);
    // a relative root is taken under the project root, an absolute one as given
    let abs = p.root.as_deref().map(|r| {
        if is_rooted(r) {
            r.to_string()
        } else {
            format!("{}/{r}", root.trim_end_matches(['/', '\\']))
        }
    });
    let g = scratch
        .code_graph(abs.as_deref())
        .filtered(p.include_possible, p.kinds.as_deref());

    let file = dir.join(MAP_FILE);
    let recorded = std::fs::read_to_string(dir.join(FRESH_FILE)).ok();
    if !(file.exists() && recorded.as_deref() == Some(&stamp)) {
        write_artifact(&dir, MAP_FILE, &file_text(p.root.as_deref(), &g))?;
        write_artifact(&dir, FRESH_FILE, &stamp)?;
    }
    let header = json!({
        "version": 1,
        "cortex": env!("CARGO_PKG_VERSION"),
        "root": p.root,
        "counts": g.counts(),
        "path": file.display().to_string(),
    });
    Ok(p.format
        .render(&header, || format!("{}\n{}", file.display(), summary(&g))))
}
