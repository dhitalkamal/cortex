//! The `path` tool: reads both ends, runs `Agent::path_between` and renders
//! the route as one line per step or as json.

use cortex_agent::{Agent, PathResult, TraversalOpts};
use serde_json::Value;

use crate::args::{node_ref_arg, to_node_ref_arg, traversal_opts};
use crate::format::Format;

pub(crate) fn path_tool(agent: &Agent, root: Option<&str>, args: &Value) -> Result<String, String> {
    let fmt = Format::parse(args)?;
    let from = node_ref_arg(args)?;
    let to = to_node_ref_arg(args)?;
    let opts = traversal_opts(args);
    let result = agent.path_between(root, &from, &to, &opts)?;
    Ok(fmt.render(&result, || render_path(&result, &opts)))
}

fn render_path(r: &PathResult, opts: &TraversalOpts) -> String {
    let edges = if opts.include_possible {
        "exact and possible edges"
    } else {
        "exact edges only"
    };
    if !r.found {
        let mut out = format!("no path from {} to {} ({edges})", r.from, r.to);
        if r.possible_path_exists {
            out.push_str("\n(a path exists through possible edges; pass include_possible=true)");
        }
        return out;
    }
    let mut out = format!(
        "path {} -> {} ({} hops, {edges})",
        r.from,
        r.to,
        r.steps.len()
    );
    for s in &r.steps {
        let label = if s.confidence == "possible" {
            format!("{} possible", s.edge)
        } else {
            s.edge.clone()
        };
        out.push_str(&format!(
            "\n  -> {} ({}) via {label} at {}:{}:{}",
            s.id, s.kind, s.evidence_path, s.evidence_line, s.evidence_column
        ));
    }
    out
}
