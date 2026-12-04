//! candidate lists in the index are ordered by file id, then start byte,
//! whatever order the graph's hash map happens to iterate in.

use cortex_core::graph::Graph;
use cortex_core::index::Index;
use cortex_core::{Engine, Lang, Symbol, SymbolRole};

const FILES: u32 = 32;

/// small seeded generator so shuffles are reproducible
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
}

fn shuffled(n: usize, seed: u64) -> Vec<usize> {
    let mut order: Vec<usize> = (0..n).collect();
    let mut rng = Lcg(seed);
    for i in (1..n).rev() {
        order.swap(i, (rng.next() as usize) % (i + 1));
    }
    order
}

/// every symbol of the engine's graph, grouped per file id
fn per_file(engine: &Engine, files: &[u32]) -> Vec<(u32, Vec<Symbol>)> {
    let g = engine.graph();
    let mut all = g.definitions();
    all.extend(g.references());
    all.extend(g.imports_named("helper"));
    files
        .iter()
        .map(|f| (*f, all.iter().filter(|s| s.file == *f).cloned().collect()))
        .collect()
}

fn build(files: &[(u32, Vec<Symbol>)], order: &[usize]) -> Graph {
    let mut g = Graph::new();
    for &i in order {
        let (id, symbols) = &files[i];
        g.set_file(*id, symbols.clone());
        g.set_file_lang(*id, Lang::Rust);
        g.set_file_module(*id, vec![format!("m{id}")]);
    }
    g
}

fn key(s: &Symbol) -> (u32, usize) {
    (s.file, s.start_byte)
}

fn orders() -> Vec<Vec<usize>> {
    let n = FILES as usize + 1;
    let mut orders = vec![(0..n).collect(), (0..n).rev().collect()];
    orders.extend((1..=6).map(|seed| shuffled(n, seed)));
    orders
}

#[test]
fn cross_file_candidates_are_ordered_by_file_then_start_byte() {
    let mut engine = Engine::new();
    let mut ids = Vec::new();
    for i in 0..FILES {
        ids.push(engine.open(&format!("d{i:02}.rs"), "fn helper() -> i32 { 1 }\n"));
    }
    let user = engine.open(
        "user.rs",
        "use crate::helper;\nfn run() -> i32 { helper() }\n",
    );
    ids.push(user);

    let files = per_file(&engine, &ids);
    let reference = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == user && r.name == "helper")
        .unwrap();
    let mut expected: Vec<(u32, usize)> = files
        .iter()
        .flat_map(|(_, syms)| syms.iter())
        .filter(|s| s.role == SymbolRole::Def && s.name == "helper")
        .map(key)
        .collect();
    expected.sort();
    assert_eq!(expected.len(), FILES as usize);

    // each fresh graph gets a fresh hash seed, so repeat across graphs
    for _round in 0..3 {
        for order in orders() {
            let graph = build(&files, &order);
            let index = Index::new(&graph);
            let got: Vec<(u32, usize)> = index.resolve(&reference).iter().map(|s| key(s)).collect();
            assert_eq!(got, expected, "insertion order {order:?}");
        }
    }
}

#[test]
fn same_file_module_level_defs_are_ordered_by_start_byte() {
    let mut src = String::new();
    for i in 0..FILES {
        src.push_str(&format!("fn helper() -> i32 {{ {i} }}\n"));
    }
    src.push_str("fn run() -> i32 { helper() }\n");
    let mut engine = Engine::new();
    let file = engine.open("a.rs", &src);

    let files = per_file(&engine, &[file]);
    let reference = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.name == "helper")
        .unwrap();
    let mut expected: Vec<(u32, usize)> = files[0]
        .1
        .iter()
        .filter(|s| s.role == SymbolRole::Def && s.name == "helper")
        .map(key)
        .collect();
    expected.sort();
    assert_eq!(expected.len(), FILES as usize);

    // the symbols within a file are handed over in shuffled order too
    for seed in 1..=8 {
        let symbols: Vec<Symbol> = shuffled(files[0].1.len(), seed)
            .iter()
            .map(|&i| files[0].1[i].clone())
            .collect();
        let graph = build(&[(file, symbols)], &[0]);
        let index = Index::new(&graph);
        let got: Vec<(u32, usize)> = index.resolve(&reference).iter().map(|s| key(s)).collect();
        assert_eq!(got, expected, "symbol shuffle seed {seed}");
    }
}
