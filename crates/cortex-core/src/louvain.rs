//! Deterministic Louvain community detection over a weighted graph.
//!
//! Input edges are direction-insensitive: w(a,b) and w(b,a) are summed.
//! Everything iterates in index order over Vec/BTreeMap, so the output depends
//! only on the graph, and cluster ids are canonical (renumbered from 0 by
//! smallest member node index).

use std::collections::BTreeMap;

/// one level of the graph: neighbor lists without self edges, plus the
/// internal degree of each node (twice the weight of edges folded inside it).
struct Level {
    adj: Vec<Vec<(usize, u64)>>,
    inner: Vec<u64>,
}

impl Level {
    fn len(&self) -> usize {
        self.adj.len()
    }

    /// weighted degree: neighbor weights plus internal degree.
    fn degree(&self, i: usize) -> u64 {
        self.adj[i].iter().map(|&(_, w)| w).sum::<u64>() + self.inner[i]
    }
}

/// cluster id per node, 0..n. Nodes without edges stay singletons.
pub fn louvain(n: usize, edges: &BTreeMap<(usize, usize), u32>) -> Vec<usize> {
    // symmetrize: fold both directions into one (low, high) key, drop loops
    let mut sym: BTreeMap<(usize, usize), u64> = BTreeMap::new();
    for (&(a, b), &w) in edges {
        if a != b && a < n && b < n && w > 0 {
            *sym.entry((a.min(b), a.max(b))).or_insert(0) += u64::from(w);
        }
    }
    let mut adj = vec![Vec::new(); n];
    for (&(a, b), &w) in &sym {
        adj[a].push((b, w));
        adj[b].push((a, w));
    }
    // sorted neighbor lists keep later passes independent of insert order
    for list in &mut adj {
        list.sort_unstable();
    }
    let mut level = Level {
        adj,
        inner: vec![0; n],
    };

    // membership[v] = node of the current level that original node v maps to
    let mut membership: Vec<usize> = (0..n).collect();
    loop {
        let comm = local_moving(&level);
        let (comm, count) = renumber(&comm);
        if count == level.len() {
            break;
        }
        for m in &mut membership {
            *m = comm[*m];
        }
        level = aggregate(&level, &comm, count);
    }
    renumber(&membership).0
}

/// move nodes between communities in index order until a full pass moves none.
fn local_moving(level: &Level) -> Vec<usize> {
    let n = level.len();
    let degree: Vec<u64> = (0..n).map(|i| level.degree(i)).collect();
    let m2: i128 = degree.iter().map(|&d| i128::from(d)).sum();
    let mut comm: Vec<usize> = (0..n).collect();
    // total degree of each community
    let mut tot = degree.clone();
    // scratch: weight from the current node into each neighboring community
    let mut link = vec![0u64; n];
    let mut touched: Vec<usize> = Vec::new();

    loop {
        let mut moved = false;
        for i in 0..n {
            let own = comm[i];
            touched.clear();
            for &(j, w) in &level.adj[i] {
                let c = comm[j];
                if link[c] == 0 {
                    touched.push(c);
                }
                link[c] += w;
            }
            touched.sort_unstable();

            // take i out of its community, then rank candidates by the
            // modularity gain scaled to an integer: w_ic * 2m - tot_c * k_i
            tot[own] -= degree[i];
            let score = |c: usize, link: &[u64], tot: &[u64]| -> i128 {
                i128::from(link[c]) * m2 - i128::from(tot[c]) * i128::from(degree[i])
            };
            let mut best = own;
            let mut best_score = score(own, &link, &tot);
            // ascending ids and strict '>' means ties go to the lowest id;
            // staying put wins unless a move is strictly better
            for &c in &touched {
                if c == own {
                    continue;
                }
                let s = score(c, &link, &tot);
                if s > best_score {
                    best = c;
                    best_score = s;
                }
            }
            tot[best] += degree[i];
            if best != own {
                comm[i] = best;
                moved = true;
            }
            for &c in &touched {
                link[c] = 0;
            }
        }
        if !moved {
            return comm;
        }
    }
}

/// renumber labels 0.. by first appearance in node order, which equals the
/// smallest member index. Returns the new labels and the label count.
fn renumber(labels: &[usize]) -> (Vec<usize>, usize) {
    let mut map: BTreeMap<usize, usize> = BTreeMap::new();
    let out = labels
        .iter()
        .map(|&l| {
            let next = map.len();
            *map.entry(l).or_insert(next)
        })
        .collect();
    (out, map.len())
}

/// collapse each community into one node of the next level.
fn aggregate(level: &Level, comm: &[usize], count: usize) -> Level {
    let mut inner = vec![0u64; count];
    let mut links: BTreeMap<(usize, usize), u64> = BTreeMap::new();
    for i in 0..level.len() {
        inner[comm[i]] += level.inner[i];
        for &(j, w) in &level.adj[i] {
            let (a, b) = (comm[i], comm[j]);
            if a == b {
                // seen from both ends, so this adds twice the edge weight
                inner[a] += w;
            } else {
                // ordered (a, b) is hit once per edge from i's side
                *links.entry((a, b)).or_insert(0) += w;
            }
        }
    }
    let mut adj = vec![Vec::new(); count];
    for (&(a, b), &w) in &links {
        adj[a].push((b, w));
    }
    Level { adj, inner }
}
