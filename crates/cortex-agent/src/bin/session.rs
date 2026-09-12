//! A simulated agent session against the Cortex AI-native API, showing the two
//! properties that make the engine AI-native: token-efficient semantic context
//! instead of file dumps, and edits that go through the intent protocol.

use cortex_agent::Agent;

const A_RS: &str = "\
fn helper(x: i32) -> i32 { x + 1 }

fn main() {
    let y = helper(41);
    println!(\"{}\", y);
}
";

const B_RS: &str = "\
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

/// A realistically-sized module: `authorize` defined once, buried among many
/// unrelated functions, and called from a few of them.
fn service_module(n: usize) -> String {
    let mut s = String::from("fn authorize(user: u32) -> bool { user != 0 }\n");
    for i in 0..n {
        if i > 0 && i % 40 == 0 {
            s.push_str(&format!("fn f{i}(u: u32) -> bool {{ authorize(u) }}\n"));
        } else {
            s.push_str(&format!("fn f{i}(x: i32) -> i32 {{ x + {i} }}\n"));
        }
    }
    s
}

fn indent(s: String) -> String {
    s.trim_end()
        .lines()
        .map(|l| format!("    {l}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn main() {
    let mut agent = Agent::new();
    println!("=== Cortex AI-native API — simulated agent session ===\n");

    // Turn 1 — token-efficient context. The agent asks the engine what
    // `authorize` is instead of reading and re-parsing the whole module.
    let service = service_module(150);
    let svc = agent.open("service.rs", &service);
    let at = agent.locate(svc, "authorize").expect("authorize defined");
    let ctx = agent.context(svc, at).expect("context");
    let card = serde_json::to_string_pretty(&ctx).unwrap();
    println!("AGENT \u{25b6} context(service.rs @ authorize)\nENGINE \u{25c0}\n{card}");

    let saved = service.len().saturating_sub(card.len()) * 100 / service.len();
    println!(
        "\n  [{}-byte card vs the {}-byte file an agent would otherwise read \u{2014} {}% smaller, and it pinpoints the exact call sites]",
        card.len(),
        service.len(),
        saved
    );

    // Turn 2 — scope-safe edit by intent. The agent names a symbol and a new
    // name; the engine resolves scope and rewrites. It cannot dangle a
    // reference or touch the wrong symbol, because it never edits text.
    let a = agent.open("a.rs", A_RS);
    let b = agent.open("b.rs", B_RS);
    let m = agent.open("m.py", M_PY);
    let helper = agent.locate(a, "helper").expect("helper defined");

    println!("\nAGENT \u{25b6} rename(a.rs @ helper -> normalize)");
    let report = agent.rename(a, helper, "normalize");
    println!(
        "ENGINE \u{25c0}\n{}",
        serde_json::to_string_pretty(&report).unwrap()
    );
    println!(
        "\n  b.rs (Rust, same symbol) now:\n{}",
        indent(agent.source(b))
    );
    println!(
        "\n  m.py (Python, same name, different symbol) untouched:\n{}",
        indent(agent.source(m))
    );

    // Turn 3 — the graph is consistent immediately; a follow-up query proves it.
    let renamed = agent.locate(a, "normalize").expect("renamed");
    let after = agent.context(a, renamed).expect("context");
    println!(
        "\nAGENT \u{25b6} find_usages(a.rs @ normalize)\nENGINE \u{25c0} {} site(s), graph consistent post-edit",
        after.usage_count
    );
}
