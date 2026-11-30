//! `explain`: the card for one node, built from the same one-shot graph
//! index as `flow`: who uses it, what it uses, who imports it and how it
//! sits in the type hierarchy.

use std::collections::BTreeMap;

use crate::code_graph_types::{Confidence, Edge, EdgeKind, Node};
use crate::explain_types::{Breakdown, Explanation, Link, UseGroup};
use crate::flow::{confidence_label, kind_label};
use crate::flow_graph::{GraphIndex, NodeRef, TraversalOpts};
use crate::Agent;

const DEFAULT_CAP: usize = 40;

/// An edge and the node at its far end.
type Entry<'a> = (&'a Edge, &'a Node);

// one edge per (neighbour, kind), an exact one when there is any; the edge
// lists are sorted, so the first of a pair is its first evidence site
fn entries<'a>(
    index: &'a GraphIndex,
    edges: &'a [Edge],
    far: fn(&Edge) -> &str,
    kinds: &[EdgeKind],
) -> Result<Vec<Entry<'a>>, String> {
    let mut best: BTreeMap<(&str, EdgeKind), &Edge> = BTreeMap::new();
    for e in edges.iter().filter(|e| kinds.contains(&e.kind)) {
        let slot = best.entry((far(e), e.kind)).or_insert(e);
        if slot.confidence == Confidence::Possible && e.confidence == Confidence::Exact {
            *slot = e;
        }
    }
    best.into_values()
        .map(|e| {
            let n = index
                .node(far(e))
                .ok_or_else(|| format!("graph edge points at unknown node {}", far(e)))?;
            Ok((e, n))
        })
        .collect()
}

fn link((e, n): Entry) -> Link {
    Link {
        id: n.id.clone(),
        kind: n.kind.clone(),
        name: n.name.clone(),
        edge: kind_label(e.kind).to_string(),
        confidence: confidence_label(e.confidence).to_string(),
        path: e.path.clone(),
        line: e.line,
        column: e.column,
    }
}

fn from_of(e: &Edge) -> &str {
    &e.from
}

fn to_of(e: &Edge) -> &str {
    &e.to
}

// spends the shared cap: the first `budget` entries become links
fn take(list: &[Entry], budget: &mut usize, omitted: &mut usize) -> Vec<Link> {
    let mut out = Vec::new();
    for &en in list {
        if *budget > 0 {
            *budget -= 1;
            out.push(link(en));
        } else {
            *omitted += 1;
        }
    }
    out
}

fn group(list: &[Entry], budget: &mut usize, omitted: &mut usize) -> Vec<UseGroup> {
    let mut sorted = list.to_vec();
    sorted.sort_by(|a, b| (&a.1.path, &a.1.id, a.0.kind).cmp(&(&b.1.path, &b.1.id, b.0.kind)));
    let mut groups: BTreeMap<&str, UseGroup> = BTreeMap::new();
    for &(e, n) in &sorted {
        let g = groups.entry(&n.path).or_insert_with(|| UseGroup {
            path: n.path.clone(),
            count: 0,
            users: Vec::new(),
        });
        g.count += 1;
        if *budget > 0 {
            *budget -= 1;
            g.users.push(link((e, n)));
        } else {
            *omitted += 1;
        }
    }
    groups
        .into_values()
        .filter(|g| !g.users.is_empty())
        .collect()
}

// drops the possible entries unless asked for, counting what it dropped
fn visible<'a>(list: Vec<Entry<'a>>, possible: bool, hidden: &mut usize) -> Vec<Entry<'a>> {
    if possible {
        return list;
    }
    let before = list.len();
    let exact: Vec<_> = list
        .into_iter()
        .filter(|(e, _)| e.confidence == Confidence::Exact)
        .collect();
    *hidden += before - exact.len();
    exact
}

fn count(list: &[Entry], c: Confidence) -> usize {
    list.iter().filter(|(e, _)| e.confidence == c).count()
}

impl Agent {
    /// The card for the node `target` names. `opts.max_nodes` caps the
    /// entries listed (default 40); `opts.include_possible` lists name-only
    /// edges instead of only counting them. `opts.max_depth` is unused.
    pub fn explain(
        &self,
        root: Option<&str>,
        target: &NodeRef,
        opts: &TraversalOpts,
    ) -> Result<Explanation, String> {
        let index = GraphIndex::new(self.code_graph(root));
        let node = index.resolve(root, target)?;
        let uses_kinds = [EdgeKind::Calls, EdgeKind::References];
        let incoming = index.incoming(&node.id);
        let outgoing = index.outgoing(&node.id);
        let used_by = entries(&index, incoming, from_of, &uses_kinds)?;
        let imported_by = entries(&index, incoming, from_of, &[EdgeKind::Imports])?;
        let subtypes = entries(&index, incoming, from_of, &[EdgeKind::Inherits])?;
        let uses = entries(&index, outgoing, to_of, &uses_kinds)?;
        let supertypes = entries(&index, outgoing, to_of, &[EdgeKind::Inherits])?;

        let inc = [&used_by, &imported_by, &subtypes];
        let out = [&uses, &supertypes];
        let sum = |lists: &[&Vec<Entry>], c| lists.iter().map(|l| count(l, c)).sum::<usize>();
        let confidence = Breakdown {
            incoming_exact: sum(&inc, Confidence::Exact),
            incoming_possible: sum(&inc, Confidence::Possible),
            outgoing_exact: sum(&out, Confidence::Exact),
            outgoing_possible: sum(&out, Confidence::Possible),
        };

        let mut possible_hidden = 0;
        let mut shown = |list| visible(list, opts.include_possible, &mut possible_hidden);
        let (used_by, uses, imported_by) = (shown(used_by), shown(uses), shown(imported_by));
        let (supertypes, subtypes) = (shown(supertypes), shown(subtypes));

        let mut budget = opts.max_nodes.unwrap_or(DEFAULT_CAP);
        let mut omitted = 0;
        let used_by = group(&used_by, &mut budget, &mut omitted);
        let uses = take(&uses, &mut budget, &mut omitted);
        let imported_by = take(&imported_by, &mut budget, &mut omitted);
        let supertypes = take(&supertypes, &mut budget, &mut omitted);
        let subtypes = take(&subtypes, &mut budget, &mut omitted);

        Ok(Explanation {
            signature: self.signature_of(root, node),
            node: node.clone(),
            used_by,
            uses,
            imported_by,
            supertypes,
            subtypes,
            confidence,
            omitted,
            possible_hidden,
        })
    }

    // the context card's signature for the one definition behind a node
    fn signature_of(&self, root: Option<&str>, node: &Node) -> Option<String> {
        if node.kind == "file" {
            return None;
        }
        let root = root
            .map(|r| r.trim_end_matches('/'))
            .filter(|r| !r.is_empty());
        let file = root
            .and_then(|r| self.id_of(&format!("{r}/{}", node.path)))
            .or_else(|| self.id_of(&node.path))?;
        let def = self.engine.graph().definitions().into_iter().find(|d| {
            d.file == file
                && d.name == node.name
                && self
                    .engine
                    .line_of(file, d.start_byte)
                    .is_some_and(|(line, _, _)| line + 1 == node.line)
        })?;
        Some(self.context(file, def.start_byte)?.signature)
    }
}
