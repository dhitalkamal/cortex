use cortex_core::{Engine, Intent};

const A_RS: &str = "\
fn helper(x: i32) -> i32 { x + 1 }
fn main() { let y = helper(41); println!(\"{}\", y); }
";

const B_RS: &str = "\
use crate::helper;
fn compute() -> i32 { helper(10) + helper(20) }
";

const M_PY: &str = "\
def helper(x):
    return x + 1

def run():
    return helper(41)
";

/// Show the graph answering go-to-definition / find-usages across files and a
/// cross-file Rename intent rewriting every occurrence at once.
pub fn run() {
    let mut engine = Engine::new();
    let a = engine.open("a.rs", A_RS);
    let b = engine.open("b.rs", B_RS);
    let m = engine.open("m.py", M_PY);

    println!(
        "=== Cortex semantic graph ({} symbols) ===",
        engine.graph().symbol_count()
    );

    // Language-scoped find-usages: the Rust `helper` and the Python `helper`
    // are distinct symbols now.
    let rust_helper = def_named(&engine, a, "helper");
    let py_helper = def_named(&engine, m, "helper");
    println!(
        "\nRust   helper (a.rs): {} usage(s)",
        engine.graph().usages(&rust_helper).len()
    );
    println!(
        "Python helper (m.py): {} usage(s)",
        engine.graph().usages(&py_helper).len()
    );

    // Go-to-definition from a call in b.rs resolves to the Rust def, never the
    // identically-named Python one.
    let call = engine
        .graph()
        .references()
        .into_iter()
        .find(|r| r.file == b && r.name == "helper")
        .unwrap();
    let target = engine.graph().resolve(&call);
    println!(
        "\ngo-to-def: 'helper' call in b.rs -> def in file#{} (language-scoped)",
        target.first().map(|d| d.file).unwrap()
    );

    // Rename the Rust helper by cursor position; the Python helper is untouched.
    println!("\n--- Intent::Rename (Rust helper -> assist) ---");
    let r = engine.apply(Intent::Rename {
        file: a,
        byte: rust_helper.start_byte,
        to: "assist".into(),
    });
    println!(
        "rewrote {} occurrence(s) across {} file(s) in {:?}",
        r.occurrences,
        r.files_touched,
        r.total()
    );
    println!("\nb.rs after rename:\n{}", engine.text(b).trim_end());
    println!("\nm.py (untouched):\n{}", engine.text(m).trim_end());
}

fn def_named(engine: &Engine, file: u32, name: &str) -> cortex_core::Symbol {
    engine
        .graph()
        .definitions()
        .into_iter()
        .find(|d| d.file == file && d.name == name)
        .expect("definition present")
}
