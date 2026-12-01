//! The http_links tool: calls matched to routes, as compact text or json.
//! The json is built here from the core structs, so core needs no serde.

use cortex_agent::Agent;
use cortex_core::http::{HttpCall, HttpLink, HttpLinks, HttpRoute, RouteHandler};
use serde_json::{json, Value};

use crate::args::str_arg;
use crate::compact::relativize;
use crate::format::{pretty, Format};

/// Run the tool: calls come from files under `root`, routes from files under
/// `backend_root` when given, else from `root` too.
pub(crate) fn run(agent: &Agent, args: &Value) -> Result<String, String> {
    let root = str_arg(args, "root")?;
    let backend = match args.get("backend_root").and_then(Value::as_str) {
        Some(b) => b.to_string(),
        None => root.clone(),
    };
    let fmt = Format::parse(args)?;
    for r in [&root, &backend] {
        if !agent.has_files_under(r) {
            return Err(format!(
                "no loaded files under {r}; call load_project first"
            ));
        }
    }
    let links = agent.http_links_in(&root, &backend);
    Ok(match fmt {
        Format::Json => pretty(&links_json(&links)),
        Format::Compact => render(&root, &backend, &links),
    })
}

fn loc(root: &str, path: &str, line: usize, column: usize) -> String {
    format!("{}:{line}:{column}", relativize(Some(root), path))
}

fn render(calls_root: &str, routes_root: &str, l: &HttpLinks) -> String {
    let mut out = vec![format!(
        "{} links, {} unmatched calls, {} unmatched routes",
        l.links.len(),
        l.unmatched_calls.len(),
        l.unmatched_routes.len()
    )];
    for k in &l.links {
        let (c, r) = (&k.call, &k.route);
        let mut line = format!(
            "{} {} {} {} -> {} {}",
            k.confidence,
            c.method,
            c.path_template,
            loc(calls_root, &c.path, c.line, c.column),
            r.path_template,
            loc(routes_root, &r.path, r.line, r.column),
        );
        if let Some(h) = &r.handler {
            let at = loc(routes_root, &h.path, h.line, h.column);
            line.push_str(&format!(" handler {} {at}", h.name));
        }
        out.push(line);
    }
    if !l.unmatched_calls.is_empty() {
        out.push("unmatched calls:".to_string());
        for c in &l.unmatched_calls {
            let at = loc(calls_root, &c.path, c.line, c.column);
            // an unanchored template is mostly holes, so show the source text
            let shown = if c.is_anchored() {
                &c.path_template
            } else {
                &c.raw
            };
            out.push(format!("  {} {shown} {at}", c.method));
        }
    }
    if !l.unmatched_routes.is_empty() {
        out.push("unmatched routes:".to_string());
        for r in &l.unmatched_routes {
            let at = loc(routes_root, &r.path, r.line, r.column);
            out.push(format!(
                "  {} {} {at} {}",
                r.method, r.path_template, r.framework
            ));
        }
    }
    out.join("\n")
}

fn links_json(l: &HttpLinks) -> Value {
    json!({
        "links": l.links.iter().map(link_json).collect::<Vec<_>>(),
        "unmatched_calls": l.unmatched_calls.iter().map(call_json).collect::<Vec<_>>(),
        "unmatched_routes": l.unmatched_routes.iter().map(route_json).collect::<Vec<_>>(),
    })
}

fn link_json(k: &HttpLink) -> Value {
    json!({
        "call": call_json(&k.call),
        "route": route_json(&k.route),
        "confidence": k.confidence,
    })
}

fn call_json(c: &HttpCall) -> Value {
    json!({
        "method": c.method,
        "path_template": c.path_template,
        "host": c.host,
        "raw": c.raw,
        "path": c.path,
        "line": c.line,
        "column": c.column,
        "confidence": c.confidence,
        "client": c.client,
    })
}

fn route_json(r: &HttpRoute) -> Value {
    let handler = r.handler.as_ref().map(handler_json);
    json!({
        "method": r.method,
        "path_template": r.path_template,
        "handler": handler,
        "path": r.path,
        "line": r.line,
        "column": r.column,
        "framework": r.framework,
    })
}

fn handler_json(h: &RouteHandler) -> Value {
    json!({ "name": h.name, "path": h.path, "line": h.line, "column": h.column })
}
