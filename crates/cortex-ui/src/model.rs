//! The demo files the editor opens on startup.

pub const SOURCES: [(&str, &str); 3] = [("a.rs", A_RS), ("b.rs", B_RS), ("m.py", M_PY)];

const A_RS: &str = "\
struct Config { level: i32 }

enum Mode { On, Off }

fn helper(x: i32) -> i32 { x + 1 }

fn set(m: Mode) {}

fn build(c: Config) -> Config { c }

fn main() {
    fn dead() -> i32 { 0 }
    let y = helper(41);
    ghost(y);
}
";

const B_RS: &str = "\
use crate::helper;
use crate::extra;

fn compute() -> i32 {
    helper(10) + helper(20)
}
";

const M_PY: &str = "\
def helper(x):
    return x + 1

def run():
    return helper(41)
";
