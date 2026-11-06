// maps and sets keep their element types: `map.get(k)` is an Option of the
// value, `for (k, v) in &map` binds a key/value tuple, `set` iterates its
// items. A map never answers member lookups itself.
#[path = "common/proj.rs"]
mod proj;

use proj::Proj;

const LIB: &str = "\
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub struct Item;
impl Item {
    pub fn describe(&self) -> u8 { 0 }
}
pub struct Key;
impl Key {
    pub fn join(&self) -> u8 { 0 }
}
pub fn describe() -> u8 { 0 }
pub fn join() -> u8 { 0 }
pub struct Cfg {
    items: HashMap<String, Item>,
    keyed: BTreeMap<(Key, String), Item>,
    set: BTreeSet<Item>,
}
fn by_get(c: &Cfg) {
    if let Some(g) = c.items.get(\"k\") { g.describe(); }
}
fn by_values(c: &Cfg) {
    for v in c.items.values() { v.describe(); }
}
fn by_pairs(c: &Cfg) {
    for (name, p) in &c.items { p.describe(); }
}
fn by_key_tuple(c: &Cfg) {
    for ((key, _), q) in &c.keyed { key.join(); q.describe(); }
}
fn by_set(c: &Cfg) {
    for s in &c.set { s.describe(); }
}
fn bare(c: &Cfg) {
    c.items.describe();
    c.keyed.join();
}
";

fn lines(at: &str) -> Vec<usize> {
    let p = Proj::new(&[
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("src/lib.rs", LIB),
    ]);
    p.goto("src/lib.rs", at)
        .into_iter()
        .map(|(_, l)| l)
        .collect()
}

#[test]
fn map_values_and_pairs() {
    assert_eq!(lines("g.|describe(); }"), vec![5]);
    assert_eq!(lines("v.|describe(); }"), vec![5]);
    assert_eq!(lines("p.|describe(); }"), vec![5]);
}

#[test]
fn tuple_keys_and_sets() {
    assert_eq!(lines("key.|join();"), vec![9]);
    assert_eq!(lines("q.|describe();"), vec![5]);
    assert_eq!(lines("s.|describe(); }"), vec![5]);
}

#[test]
fn a_map_never_answers_for_itself() {
    assert!(lines("c.items.|describe();").is_empty());
    assert!(lines("c.keyed.|join();").is_empty());
}
