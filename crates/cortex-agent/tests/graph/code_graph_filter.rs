// code_graph filter: EdgeKind/Confidence name helpers, CodeGraph::filtered
// (exact-only and kind filters, nodes untouched, order kept) and
// CodeGraph::counts (totals plus per-kind and per-confidence tallies).
use cortex_agent::{Agent, CodeGraph, Confidence, Edge, EdgeKind, GraphCounts};
use std::collections::BTreeMap;

fn sample() -> CodeGraph {
    let store = "class Store:\n    def save(self):\n        return 1\n";
    let app = "from store import Store\n\ndef helper():\n    return 1\n\ndef run(thing):\n    helper()\n    thing.save()\n";
    let mut agent = Agent::new();
    agent.open("store.py", store);
    agent.open("app.py", app);
    let g = agent.code_graph(None);
    // the fixture must carry every shape the tests rely on
    for kind in [EdgeKind::Calls, EdgeKind::Contains, EdgeKind::Imports] {
        assert!(
            g.edges.iter().any(|e| e.kind == kind),
            "fixture lacks {kind:?}"
        );
    }
    assert!(g.edges.iter().any(|e| e.confidence == Confidence::Possible));
    assert!(g.edges.iter().any(|e| e.confidence == Confidence::Exact));
    g
}

fn keep(g: &CodeGraph, f: impl Fn(&Edge) -> bool) -> Vec<Edge> {
    g.edges.iter().filter(|e| f(e)).cloned().collect()
}

#[test]
fn edge_kind_names_are_sorted_lowercase_and_parse_back() {
    let names: Vec<&str> = EdgeKind::ALL.iter().map(|k| k.as_str()).collect();
    assert_eq!(
        names,
        vec!["calls", "contains", "imports", "inherits", "references"]
    );
    for kind in EdgeKind::ALL {
        assert_eq!(EdgeKind::parse(kind.as_str()), Some(kind));
    }
}

#[test]
fn edge_kind_parse_rejects_anything_but_exact_lowercase_names() {
    for bad in ["Calls", "call", "", "CALLS", " calls", "calls "] {
        assert_eq!(EdgeKind::parse(bad), None, "{bad:?}");
    }
}

#[test]
fn confidence_names_are_lowercase() {
    assert_eq!(Confidence::Exact.as_str(), "exact");
    assert_eq!(Confidence::Possible.as_str(), "possible");
}

#[test]
fn filtering_with_possible_and_all_kinds_returns_the_original() {
    let g = sample();
    assert_eq!(g.filtered(true, None), g);
}

#[test]
fn exact_only_drops_exactly_the_possible_edges() {
    let g = sample();
    let f = g.filtered(false, None);
    assert_eq!(f.nodes, g.nodes);
    assert_eq!(f.edges, keep(&g, |e| e.confidence == Confidence::Exact));
    assert!(f.edges.len() < g.edges.len());
}

#[test]
fn kinds_filter_keeps_exactly_those_kinds() {
    let g = sample();
    let kinds = [EdgeKind::Calls, EdgeKind::Imports];
    let f = g.filtered(true, Some(&kinds));
    assert_eq!(f.nodes, g.nodes);
    assert_eq!(f.edges, keep(&g, |e| kinds.contains(&e.kind)));
    assert!(f.edges.iter().any(|e| e.kind == EdgeKind::Calls));
    assert!(f.edges.iter().all(|e| e.kind != EdgeKind::Contains));
}

#[test]
fn exact_only_and_kinds_combine() {
    let g = sample();
    let kinds = [EdgeKind::Calls];
    let f = g.filtered(false, Some(&kinds));
    assert_eq!(
        f.edges,
        keep(&g, |e| e.kind == EdgeKind::Calls
            && e.confidence == Confidence::Exact)
    );
    assert_eq!(f.nodes, g.nodes);
}

#[test]
fn empty_kinds_gives_no_edges_but_every_node() {
    let g = sample();
    let f = g.filtered(true, Some(&[]));
    assert_eq!(f.nodes, g.nodes);
    assert!(f.edges.is_empty());
}

#[test]
fn filtering_does_not_change_the_input() {
    let g = sample();
    let before = g.clone();
    let _ = g.filtered(false, Some(&[EdgeKind::Calls]));
    assert_eq!(g, before);
}

#[test]
fn counts_match_a_manual_tally_and_include_zero_keys() {
    let g = sample();
    let mut by_kind: BTreeMap<String, usize> = EdgeKind::ALL
        .iter()
        .map(|k| (k.as_str().to_string(), 0))
        .collect();
    let mut by_confidence: BTreeMap<String, usize> = ["exact", "possible"]
        .iter()
        .map(|k| (k.to_string(), 0))
        .collect();
    for e in &g.edges {
        *by_kind.get_mut(e.kind.as_str()).unwrap() += 1;
        *by_confidence.get_mut(e.confidence.as_str()).unwrap() += 1;
    }
    let c = g.counts();
    assert_eq!(
        c,
        GraphCounts {
            nodes: g.nodes.len(),
            edges: g.edges.len(),
            by_kind,
            by_confidence,
            ambiguous_uses: g.ambiguous.len(),
        }
    );
    assert_eq!(c.by_kind.len(), 5);
    assert_eq!(c.by_kind["inherits"], 0);
}

#[test]
fn counts_of_a_filtered_graph_follow_the_filter() {
    let g = sample();
    let f = g.filtered(false, Some(&[EdgeKind::Calls]));
    let c = f.counts();
    assert_eq!(c.nodes, g.nodes.len());
    assert_eq!(c.edges, f.edges.len());
    assert_eq!(c.by_kind["calls"], f.edges.len());
    assert_eq!(c.by_kind["contains"], 0);
    assert_eq!(c.by_kind["imports"], 0);
    assert_eq!(c.by_confidence["exact"], f.edges.len());
    assert_eq!(c.by_confidence["possible"], 0);
    assert_eq!(c.by_kind.len(), 5);
    assert_eq!(c.by_confidence.len(), 2);
}
