#![allow(dead_code)]

use cortex_core::Engine;

pub const A_RS: &str = "fn helper(x: i32) -> i32 { x + 1 }\nfn main() { helper(1); }\n";
pub const B_RS: &str = "use crate::helper;\nfn compute() -> i32 { helper(10) + helper(20) }\n";
pub const M_PY: &str = "def helper(x):\n    return x + 1\n\ndef run():\n    return helper(41)\n";

pub fn def_at(engine: &Engine, file: u32, name: &str) -> usize {
    engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == file && d.name == name)
        .unwrap_or_else(|| panic!("no def {name}"))
        .start_byte
}
