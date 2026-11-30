//! The `flow` tool: reads its arguments, runs `Agent::flow` and renders the
//! call tree as indented text or json.

use cortex_agent::{Agent, Flow, FlowStep, TraversalOpts, DEFAULT_FLOW_DEPTH};
use serde_json::Value;

use crate::args::{bool_arg, node_ref_arg, traversal_opts};
use crate::format::Format;

pub(crate) fn flow_tool(agent: &Agent, root: Option<&str>, args: &Value) -> Result<String, String> {
    let fmt = Format::parse(args)?;
    let from = node_ref_arg(args)?;
    let references = bool_arg(args, "include_references");
    let opts = traversal_opts(args);
    let flow = agent.flow(root, &from, references, &opts)?;
    Ok(fmt.render(&flow, || render_flow(&flow, &opts, references)))
}

fn render_flow(flow: &Flow, opts: &TraversalOpts, references: bool) -> String {
    let root = &flow.root;
    let confidence = if opts.include_possible {
        "exact and possible"
    } else {
        "exact"
    };
    let kinds = if references {
        "calls and references"
    } else {
        "calls only"
    };
    let mut out = format!(
        "flow {} ({}) depth {}, {confidence} {kinds}\n",
        root.id,
        root.kind,
        opts.max_depth.unwrap_or(DEFAULT_FLOW_DEPTH)
    );
    push_step(&mut out, root, 0);
    if flow.omitted > 0 {
        out.push_str(&format!("({} more not shown)\n", flow.omitted));
    }
    if flow.possible_hidden > 0 {
        out.push_str(&format!(
            "({} possible edges hidden; pass include_possible=true)\n",
            flow.possible_hidden
        ));
    }
    out.truncate(out.trim_end().len());
    out
}

fn push_step(out: &mut String, step: &FlowStep, depth: usize) {
    out.push_str(&format!(
        "{}{} ({})",
        "  ".repeat(depth),
        step.id,
        step.kind
    ));
    if let Some(via) = &step.via {
        out.push_str(&format!(
            " <- {}:{}:{} {}",
            via.path, via.line, via.column, via.kind
        ));
        if via.confidence == "possible" {
            out.push_str(" possible");
        }
    }
    if step.cycle {
        out.push_str(" [cycle]");
    }
    out.push('\n');
    for c in &step.children {
        push_step(out, c, depth + 1);
    }
}
