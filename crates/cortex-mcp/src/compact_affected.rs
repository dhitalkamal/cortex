//! The `affected` tool: reads its arguments, runs `Agent::affected` and
//! renders the dependents per file as plain lines or json.

use cortex_agent::{Affected, Agent};
use serde_json::Value;

use crate::args::{node_ref_arg, traversal_opts};
use crate::format::Format;

pub(crate) fn affected_tool(
    agent: &Agent,
    root: Option<&str>,
    args: &Value,
) -> Result<String, String> {
    let fmt = Format::parse(args)?;
    let target = node_ref_arg(args)?;
    let opts = traversal_opts(args);
    let result = agent.affected(root, &target, &opts)?;
    Ok(fmt.render(&result, || render(&result, opts.include_possible)))
}

fn render(a: &Affected, possible: bool) -> String {
    let scope = if possible { "" } else { " (exact edges only)" };
    let mut out = format!(
        "affected by {}: {} nodes in {} files{scope}\n",
        a.target,
        a.shown,
        a.files.len()
    );
    for f in &a.files {
        out.push_str(&format!("{}\n", f.path));
        for n in &f.nodes {
            out.push_str(&format!(
                "  {} ({}) depth {} <- {} at {}:{}:{}",
                n.name,
                n.kind,
                n.depth,
                n.edge,
                n.evidence_path,
                n.evidence_line,
                n.evidence_column
            ));
            if n.confidence == "possible" {
                out.push_str(" possible");
            }
            out.push('\n');
        }
    }
    if a.omitted > 0 {
        out.push_str(&format!("({} more not shown)\n", a.omitted));
    }
    if a.possible_extra > 0 {
        out.push_str(&format!(
            "({} more through possible edges; pass include_possible=true)\n",
            a.possible_extra
        ));
    }
    out.truncate(out.trim_end().len());
    out
}
