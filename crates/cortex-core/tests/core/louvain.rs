//! louvain community detection: deterministic, canonical cluster ids,
//! direction-insensitive modularity.

use cortex_core::louvain::louvain;
use std::collections::BTreeMap;

type Edges = BTreeMap<(usize, usize), u32>;

/// two 4-cliques (0-3 and 4-7), strong edges inside, one weak bridge.
/// every edge is stored one way only (low -> high).
fn two_groups() -> Edges {
    let mut edges = Edges::new();
    for base in [0, 4] {
        for a in base..base + 4 {
            for b in a + 1..base + 4 {
                edges.insert((a, b), 10);
            }
        }
    }
    edges.insert((3, 4), 1);
    edges
}

/// renumber cluster ids by first appearance so partitions compare equal
/// regardless of the labels used.
fn canonical(clusters: &[usize]) -> Vec<usize> {
    let mut seen: Vec<usize> = Vec::new();
    clusters
        .iter()
        .map(|c| match seen.iter().position(|s| s == c) {
            Some(i) => i,
            None => {
                seen.push(*c);
                seen.len() - 1
            }
        })
        .collect()
}

#[test]
fn two_dense_groups_split_into_two_clusters() {
    assert_eq!(louvain(8, &two_groups()), vec![0, 0, 0, 0, 1, 1, 1, 1]);
}

#[test]
fn running_twice_gives_identical_output() {
    let edges = two_groups();
    assert_eq!(louvain(8, &edges), louvain(8, &edges));
}

#[test]
fn relabelling_nodes_keeps_the_same_partition() {
    let edges = two_groups();
    let original = louvain(8, &edges);
    // perm[i] is the new index of original node i
    let perm = [5usize, 2, 7, 0, 3, 6, 1, 4];
    let permuted: Edges = edges
        .iter()
        .map(|(&(a, b), &w)| ((perm[a], perm[b]), w))
        .collect();
    let result = louvain(8, &permuted);
    let mapped_back: Vec<usize> = (0..8).map(|i| result[perm[i]]).collect();
    assert_eq!(canonical(&mapped_back), canonical(&original));
}

#[test]
fn zero_nodes_gives_empty_result() {
    assert_eq!(louvain(0, &Edges::new()), Vec::<usize>::new());
}

#[test]
fn nodes_without_edges_stay_singletons() {
    assert_eq!(louvain(3, &Edges::new()), vec![0, 1, 2]);
}

#[test]
fn edge_direction_does_not_matter() {
    let edges = two_groups();
    let reversed: Edges = edges.iter().map(|(&(a, b), &w)| ((b, a), w)).collect();
    assert_eq!(louvain(8, &reversed), louvain(8, &edges));
}
