//! The `explain` tool: reads its arguments, runs `Agent::explain` and renders
//! the card as plain lines or json.

use cortex_agent::{Agent, Explanation, Link};
use serde_json::Value;

use crate::args::{node_ref_arg, traversal_opts};
use crate::format::Format;

pub(crate) fn explain_tool(
    agent: &Agent,
    root: Option<&str>,
    args: &Value,
) -> Result<String, String> {
    let fmt = Format::parse(args)?;
    let target = node_ref_arg(args)?;
    let opts = traversal_opts(args);
    let card = agent.explain(root, &target, &opts)?;
    Ok(fmt.render(&card, || render_card(&card, opts.include_possible)))
}

fn render_card(card: &Explanation, possible: bool) -> String {
    let n = &card.node;
    let vis = if n.public { "public" } else { "private" };
    let mut out = format!("{} ({}, {vis})\n", n.id, n.kind);
    if let Some(sig) = &card.signature {
        out.push_str(sig.trim_end());
        out.push('\n');
    }
    if !card.used_by.is_empty() {
        let total: usize = card.used_by.iter().map(|g| g.count).sum();
        let conf = if possible {
            "exact and possible"
        } else {
            "exact"
        };
        out.push_str(&format!("used by ({total}, {conf})\n"));
        for g in &card.used_by {
            let mut names: Vec<&str> = g.users.iter().map(|u| u.name.as_str()).collect();
            names.dedup();
            out.push_str(&format!(
                "  {} ({}): {}\n",
                g.path,
                g.count,
                names.join(", ")
            ));
        }
    }
    push_links(&mut out, "uses", &card.uses);
    push_links(&mut out, "imported by", &card.imported_by);
    push_links(&mut out, "inherits", &card.supertypes);
    push_links(&mut out, "inherited by", &card.subtypes);
    let b = &card.confidence;
    out.push_str(&format!(
        "confidence: in {} exact / {} possible, out {} exact / {} possible\n",
        b.incoming_exact, b.incoming_possible, b.outgoing_exact, b.outgoing_possible
    ));
    if card.omitted > 0 {
        out.push_str(&format!("({} more not shown)\n", card.omitted));
    }
    if card.possible_hidden > 0 {
        out.push_str(&format!(
            "({} possible hidden; pass include_possible=true)\n",
            card.possible_hidden
        ));
    }
    out.truncate(out.trim_end().len());
    out
}

fn push_links(out: &mut String, title: &str, links: &[Link]) {
    if links.is_empty() {
        return;
    }
    out.push_str(&format!("{title} ({})\n", links.len()));
    for l in links {
        out.push_str(&format!(
            "  {} ({}) <- {}:{}:{} {}",
            l.id, l.kind, l.path, l.line, l.column, l.edge
        ));
        if l.confidence == "possible" {
            out.push_str(" possible");
        }
        out.push('\n');
    }
}
