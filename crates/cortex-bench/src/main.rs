//! cortex-bench CLI.
//!
//!   cortex-bench run [--repo NAME]... [--defs N] [--usages N] [--seed S] [--out FILE]
//!   cortex-bench compare BASELINE CURRENT [--tol 0.02]
//!
//! compare exits 1 when any metric drops more than tol below the baseline.

use cortex_bench::report::{regressions, to_json, Report};
use cortex_bench::repos::{cache_dir, ensure_checkout, parse_manifest};
use cortex_bench::run::{run_repo, Opts};
use std::path::Path;
use std::process::{exit, Command};
use std::time::Duration;

const MANIFEST: &str = include_str!("../repos.json");

fn usage() -> ! {
    eprintln!(
        "usage: cortex-bench run [--repo NAME]... [--defs N] [--usages N] [--seed S] [--out FILE]"
    );
    eprintln!("       cortex-bench compare BASELINE CURRENT [--tol 0.02]");
    exit(2)
}

fn num<T: std::str::FromStr>(v: Option<String>) -> T {
    v.and_then(|s| s.parse().ok()).unwrap_or_else(|| usage())
}

fn cortex_commit() -> String {
    let dir = env!("CARGO_MANIFEST_DIR");
    let git = |args: &[&str]| {
        Command::new("git")
            .current_dir(dir)
            .args(args)
            .output()
            .ok()
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .unwrap_or_default()
    };
    let head = git(&["rev-parse", "--short=12", "HEAD"]);
    let dirty = !git(&["status", "--porcelain", "--", "../.."]).is_empty();
    if dirty {
        format!("{head}-dirty")
    } else {
        head
    }
}

fn pct(v: Option<f64>) -> String {
    v.map_or("-".into(), |x| format!("{:.1}%", x * 100.0))
}

fn print_table(r: &Report) {
    println!(
        "{:<10} {:>8} {:>8} {:>8} {:>8}   agree/pooled/wrong/missed/extra/external/import",
        "repo", "def P", "def R", "use P", "use R"
    );
    for x in &r.repos {
        let s = &x.summary;
        let d = &s.def;
        println!(
            "{:<10} {:>8} {:>8} {:>8} {:>8}   {}/{}/{}/{}/{}/{}/{}",
            x.name,
            pct(s.def_precision),
            pct(s.def_recall),
            pct(s.usage_precision),
            pct(s.usage_recall),
            d.agree,
            d.pooled,
            d.wrong,
            d.missed,
            d.extra,
            d.external,
            d.import
        );
    }
}

fn run(mut args: impl Iterator<Item = String>) {
    let mut only = Vec::new();
    let mut o = Opts {
        defs: 300,
        usages: 100,
        seed: 1,
        oracle_timeout: Duration::from_secs(900),
    };
    let mut out = None;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--repo" => only.push(args.next().unwrap_or_else(|| usage())),
            "--defs" => o.defs = num(args.next()),
            "--usages" => o.usages = num(args.next()),
            "--seed" => o.seed = num(args.next()),
            "--out" => out = Some(args.next().unwrap_or_else(|| usage())),
            _ => usage(),
        }
    }
    let repos = parse_manifest(MANIFEST).unwrap_or_else(|e| {
        eprintln!("repos.json: {e}");
        exit(2)
    });
    let cache = cache_dir();
    let oracle = Command::new("rust-analyzer")
        .arg("--version")
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    let mut report = Report {
        cortex_commit: cortex_commit(),
        oracle,
        repos: vec![],
    };
    for repo in repos
        .iter()
        .filter(|r| only.is_empty() || only.contains(&r.name))
    {
        let result = ensure_checkout(repo, &cache).and_then(|dir| run_repo(repo, &dir, &o));
        match result {
            Ok(r) => report.repos.push(r),
            Err(e) => {
                eprintln!("[{}] failed: {e}", repo.name);
                exit(1)
            }
        }
    }
    print_table(&report);
    if let Some(path) = out {
        std::fs::write(&path, to_json(&report)).unwrap_or_else(|e| {
            eprintln!("{path}: {e}");
            exit(1)
        });
    }
}

fn load(path: &str) -> Report {
    let text = std::fs::read_to_string(Path::new(path)).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        exit(2)
    });
    serde_json::from_str(&text).unwrap_or_else(|e| {
        eprintln!("{path}: {e}");
        exit(2)
    })
}

fn compare(mut args: impl Iterator<Item = String>) {
    let (Some(base), Some(cur)) = (args.next(), args.next()) else {
        usage()
    };
    let mut tol = 0.02;
    while let Some(a) = args.next() {
        match a.as_str() {
            "--tol" => tol = num(args.next()),
            _ => usage(),
        }
    }
    let (base, cur) = (load(&base), load(&cur));
    if base.oracle != cur.oracle {
        println!(
            "warning: oracle differs ({} vs {}), scores may shift",
            base.oracle, cur.oracle
        );
    }
    print_table(&cur);
    let regs = regressions(&base, &cur, tol);
    if regs.is_empty() {
        println!("no regressions against {} (tol {tol})", base.cortex_commit);
        return;
    }
    for r in &regs {
        println!("REGRESSION {r}");
    }
    exit(1)
}

fn main() {
    let mut args = std::env::args().skip(1);
    match args.next().as_deref() {
        Some("run") => run(args),
        Some("compare") => compare(args),
        _ => usage(),
    }
}
