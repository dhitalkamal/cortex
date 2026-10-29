// characterization guard: overview, outline and diagnostics output (compact
// and json) on every fixture must stay byte-identical across refactors.
// goldens live in fixtures/golden; set CORTEX_BLESS=1 to rewrite them.
use super::*;
use std::path::PathBuf;

const FIXTURES: [&str; 4] = ["compact", "deps", "diag", "guard"];
const FORMATS: [&str; 2] = ["compact", "json"];
const TOOLS: [&str; 3] = ["overview", "outline", "diagnostics"];

fn fixtures_dir() -> String {
    format!("{}/fixtures", env!("CARGO_MANIFEST_DIR"))
}

// only the absolute root is replaced, nothing else is normalized
fn normalize(out: &str, root: &str) -> String {
    out.replace(root, "<root>")
}

fn golden_path(fixture: &str, tool: &str, format: &str) -> PathBuf {
    PathBuf::from(format!(
        "{}/golden/{fixture}_{tool}_{format}.txt",
        fixtures_dir()
    ))
}

#[test]
fn tool_output_matches_goldens() {
    let bless = std::env::var("CORTEX_BLESS").is_ok_and(|v| v == "1");
    let mut failures = Vec::new();
    for fixture in FIXTURES {
        let root = format!("{}/{fixture}", fixtures_dir());
        let mut server = Server::new();
        server
            .dispatch("load_project", &json!({ "root": root }))
            .unwrap();
        for tool in TOOLS {
            for format in FORMATS {
                let raw = server.dispatch(tool, &json!({ "format": format })).unwrap();
                let got = normalize(&raw, &root);
                let path = golden_path(fixture, tool, format);
                if bless {
                    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                    std::fs::write(&path, &got).unwrap();
                    continue;
                }
                match std::fs::read_to_string(&path) {
                    Ok(want) if want == got => {}
                    Ok(_) => failures.push(format!("{}: output differs", path.display())),
                    Err(e) => failures.push(format!("{}: {e}", path.display())),
                }
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
