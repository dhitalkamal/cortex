// hot spots: top 5 source files by fan-in times line count, fan-in >= 2 only.
#[path = "common/dead.rs"]
mod dead;
#[path = "common/problems.rs"]
mod probs;

use cortex_agent::Problem;
use dead::DeadProj;
use probs::{of_kind, padded, prob};

fn hub(n: usize) -> String {
    padded("export const v = 1;\n", "// pad", n)
}

fn consumer(hubs: &[&str]) -> String {
    let mut s = String::new();
    for h in hubs {
        s.push_str(&format!("import {{ v as v_{h} }} from \"./{h}\";\n"));
    }
    s
}

fn hot(path: &str, fan_in: usize, lines: usize) -> Problem {
    prob(
        path,
        1,
        "hot_spot",
        &format!("{fan_in} files depend on it, {lines} lines"),
        "split by responsibility so fewer files depend on all of it",
        &format!("{path}:1"),
    )
}

fn load(files: &[(String, String)]) -> DeadProj {
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    DeadProj::new(&refs)
}

#[test]
fn ranks_by_fan_in_times_size_caps_at_five_and_skips_single_importers() {
    // scores: h1 4*10=40, h2 2*100=200, h3 3*30=90, h4 4*20=80, h5 2*50=100,
    // h6 3*12=36 (sixth, dropped), h7 1*400 (fan-in 1, excluded).
    let hubs: [(&str, usize); 7] = [
        ("h1", 10),
        ("h2", 100),
        ("h3", 30),
        ("h4", 20),
        ("h5", 50),
        ("h6", 12),
        ("h7", 400),
    ];
    let imports: [(&str, Vec<&str>); 4] = [
        ("c1.ts", vec!["h1", "h2", "h3", "h4", "h7"]),
        ("c2.ts", vec!["h1", "h2", "h3", "h4", "h6"]),
        ("c3.ts", vec!["h1", "h3", "h4", "h5", "h6"]),
        ("c4.ts", vec!["h1", "h4", "h5", "h6"]),
    ];
    let mut files: Vec<(String, String)> = hubs
        .iter()
        .map(|(n, l)| (format!("{n}.ts"), hub(*l)))
        .collect();
    for (name, hs) in &imports {
        files.push((name.to_string(), consumer(hs)));
    }
    let p = load(&files);
    assert_eq!(
        of_kind(&p, "hot_spot"),
        vec![
            hot("h1.ts", 4, 10),
            hot("h2.ts", 2, 100),
            hot("h3.ts", 3, 30),
            hot("h4.ts", 4, 20),
            hot("h5.ts", 2, 50),
        ]
    );
}

#[test]
fn equal_scores_are_cut_by_path() {
    let names = ["t1", "t2", "t3", "t4", "t5", "t6"];
    let mut files: Vec<(String, String)> =
        names.iter().map(|n| (format!("{n}.ts"), hub(10))).collect();
    files.push(("c1.ts".into(), consumer(&names)));
    files.push(("c2.ts".into(), consumer(&names)));
    let p = load(&files);
    assert_eq!(
        of_kind(&p, "hot_spot"),
        vec![
            hot("t1.ts", 2, 10),
            hot("t2.ts", 2, 10),
            hot("t3.ts", 2, 10),
            hot("t4.ts", 2, 10),
            hot("t5.ts", 2, 10),
        ]
    );
}

#[test]
fn a_file_imported_by_one_file_is_not_a_hot_spot() {
    let p = DeadProj::new(&[("big.ts", &hub(300)), ("c1.ts", &consumer(&["big"]))]);
    assert_eq!(of_kind(&p, "hot_spot"), vec![]);
}

#[test]
fn fan_in_counts_distinct_files_not_import_statements() {
    let p = DeadProj::new(&[
        ("big.ts", &hub(300)),
        (
            "c1.ts",
            "import { v } from \"./big\";\nimport { v as w } from \"./big\";\nexport const x = v + w;\n",
        ),
    ]);
    assert_eq!(of_kind(&p, "hot_spot"), vec![]);
}
