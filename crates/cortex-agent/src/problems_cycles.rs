//! Import cycles: one shortest representative cycle per strongly connected
//! component of the file dependency graph, found from its smallest path.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use cortex_core::index::{Index, Resolution};
use cortex_core::FileId;

use crate::agent::Agent;
use crate::problems::Problem;
use crate::problems_edges::import_edges;

const FIX_TAIL: &str = "by moving the shared code into a new module";

// file graph over sorted paths, so node numbers never depend on load order
struct Graph {
    paths: Vec<String>,
    out: Vec<BTreeSet<usize>>,
    // first import line per edge; edges without one report line 1
    lines: BTreeMap<(usize, usize), usize>,
}

pub(crate) fn cycles(agent: &Agent, index: &Index, res: &Resolution) -> Vec<Problem> {
    let g = build(agent, res, &import_edges(agent, index));
    let mut found = Vec::new();
    for comp in sccs(&g.out) {
        if comp.len() < 2 {
            continue;
        }
        let start = comp[0];
        if let Some(cycle) = shortest_cycle(&g.out, &comp, start) {
            found.push(problem(&g, &cycle));
        }
    }
    found
}

fn build(agent: &Agent, res: &Resolution, edges: &BTreeMap<(FileId, FileId), usize>) -> Graph {
    let mut named: Vec<(String, FileId)> = agent
        .engine
        .open_files()
        .into_iter()
        .filter_map(|f| agent.engine.path_of(f).map(|p| (p, f)))
        .collect();
    named.sort();
    let pos: BTreeMap<FileId, usize> = named.iter().enumerate().map(|(i, n)| (n.1, i)).collect();
    let mut out: Vec<BTreeSet<usize>> = named
        .iter()
        .map(|(_, f)| {
            res.dependencies_of(*f)
                .into_iter()
                .filter_map(|d| pos.get(&d).copied())
                .collect()
        })
        .collect();
    let mut lines = BTreeMap::new();
    for ((from, to), line) in edges {
        if let (Some(&a), Some(&b)) = (pos.get(from), pos.get(to)) {
            out[a].insert(b);
            lines.insert((a, b), *line);
        }
    }
    for (i, set) in out.iter_mut().enumerate() {
        set.remove(&i);
    }
    Graph {
        paths: named.into_iter().map(|n| n.0).collect(),
        out,
        lines,
    }
}

// breadth-first from `start` inside its component: the first node with an
// edge back to start closes the shortest cycle (ties go to the smaller path)
fn shortest_cycle(out: &[BTreeSet<usize>], comp: &[usize], start: usize) -> Option<Vec<usize>> {
    let members: BTreeSet<usize> = comp.iter().copied().collect();
    let mut parent: BTreeMap<usize, usize> = BTreeMap::new();
    let mut queue = VecDeque::from([start]);
    while let Some(u) = queue.pop_front() {
        if u != start && out[u].contains(&start) {
            let mut path = vec![u];
            let mut cur = u;
            while cur != start {
                cur = parent[&cur];
                path.push(cur);
            }
            path.reverse();
            return Some(path);
        }
        for &v in out[u].iter().filter(|v| members.contains(v)) {
            if v != start && !parent.contains_key(&v) {
                parent.insert(v, u);
                queue.push_back(v);
            }
        }
    }
    None
}

fn problem(g: &Graph, cycle: &[usize]) -> Problem {
    let line = |a: usize, b: usize| g.lines.get(&(a, b)).copied().unwrap_or(1);
    let start = cycle[0];
    let last = cycle[cycle.len() - 1];
    let names: Vec<&str> = cycle
        .iter()
        .chain(std::iter::once(&start))
        .map(|i| g.paths[*i].as_str())
        .collect();
    let closing = format!("{} -> {}", g.paths[last], g.paths[start]);
    Problem {
        path: g.paths[start].clone(),
        line: line(start, cycle[1]),
        kind: "cycle",
        message: format!("import cycle: {}", names.join(" -> ")),
        fix: format!("break the cycle at {closing} {FIX_TAIL}"),
        evidence: format!("{}:{}", g.paths[last], line(last, start)),
    }
}

// iterative tarjan: components of nodes, each sorted ascending, in order
fn sccs(out: &[BTreeSet<usize>]) -> Vec<Vec<usize>> {
    let n = out.len();
    let mut idx = vec![usize::MAX; n];
    let mut low = vec![0; n];
    let mut on = vec![false; n];
    let (mut stack, mut comps, mut counter) = (Vec::new(), Vec::new(), 0);
    for root in 0..n {
        if idx[root] != usize::MAX {
            continue;
        }
        // frames: node, its successors, next successor to visit
        let mut work = vec![(root, out[root].iter().copied().collect::<Vec<_>>(), 0)];
        idx[root] = counter;
        low[root] = counter;
        counter += 1;
        stack.push(root);
        on[root] = true;
        while let Some((u, succ, i)) = work.last_mut() {
            let u = *u;
            if *i < succ.len() {
                let v = succ[*i];
                *i += 1;
                if idx[v] == usize::MAX {
                    idx[v] = counter;
                    low[v] = counter;
                    counter += 1;
                    stack.push(v);
                    on[v] = true;
                    work.push((v, out[v].iter().copied().collect(), 0));
                } else if on[v] {
                    low[u] = low[u].min(idx[v]);
                }
                continue;
            }
            work.pop();
            if let Some((p, _, _)) = work.last() {
                low[*p] = low[*p].min(low[u]);
            }
            if low[u] == idx[u] {
                let mut comp = Vec::new();
                while let Some(w) = stack.pop() {
                    on[w] = false;
                    comp.push(w);
                    if w == u {
                        break;
                    }
                }
                comp.sort_unstable();
                comps.push(comp);
            }
        }
    }
    comps.sort();
    comps
}
