//! Run reports and the baseline comparison.

use crate::model::SiteResult;
use crate::score::Summary;
use serde::{Deserialize, Serialize};

/// What the sample was drawn from, so a shift in the pool is visible next to a
/// shift in the scores.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Pool {
    pub files: usize,
    /// .rs files cortex did not index (gitignored, unsupported); their sites
    /// are never sampled
    pub files_not_indexed: usize,
    pub ref_sites: usize,
    pub decl_sites: usize,
    pub macro_sites: usize,
    /// sites under a cfg the oracle does not enable; never sampled
    #[serde(default)]
    pub cfg_sites: usize,
    /// files whose self-probe came back empty; their sites are never sampled
    #[serde(default)]
    pub oracle_blind_files: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct RepoReport {
    pub name: String,
    pub sha: String,
    pub seed: u64,
    pub pool: Pool,
    pub summary: Summary,
    pub results: Vec<SiteResult>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Report {
    pub cortex_commit: String,
    /// `rust-analyzer --version`; scores are only comparable under one oracle
    #[serde(default)]
    pub oracle: String,
    pub repos: Vec<RepoReport>,
}

fn metrics(s: &Summary) -> [(&'static str, Option<f64>); 4] {
    [
        ("def_precision", s.def_precision),
        ("def_recall", s.def_recall),
        ("usage_precision", s.usage_precision),
        ("usage_recall", s.usage_recall),
    ]
}

/// Every metric that dropped more than `tol` below the baseline, plus repos or
/// metrics that disappeared. Empty means no regression.
pub fn regressions(base: &Report, cur: &Report, tol: f64) -> Vec<String> {
    let mut out = Vec::new();
    for b in &base.repos {
        let Some(c) = cur.repos.iter().find(|c| c.name == b.name) else {
            out.push(format!("{}: missing from the current run", b.name));
            continue;
        };
        for ((name, was), (_, now)) in metrics(&b.summary).into_iter().zip(metrics(&c.summary)) {
            match (was, now) {
                (Some(w), Some(n)) if n < w - tol => {
                    out.push(format!("{}: {name} {w:.3} -> {n:.3}", b.name));
                }
                (Some(w), None) => out.push(format!("{}: {name} {w:.3} -> no data", b.name)),
                _ => {}
            }
        }
    }
    out
}

/// Results worth keeping in a report: scored sites where the tools disagree.
/// Agreements and exclusions are already counted in the summary, and a
/// regression shows up as a site newly appearing here.
pub fn disagreements(results: Vec<SiteResult>) -> Vec<SiteResult> {
    use crate::model::DefOutcome::{Extra, Missed, Pooled, Wrong};
    results
        .into_iter()
        .filter(|r| r.excluded.is_none())
        .filter(|r| {
            matches!(r.def, Some(Wrong | Missed | Extra | Pooled))
                || r.usages.is_some_and(|u| u.fp > 0 || u.fn_ > 0)
        })
        .collect()
}

/// Pretty json with every result on one line, so a refreshed baseline diffs
/// as "these sites started or stopped disagreeing".
pub fn to_json(r: &Report) -> String {
    let mut v = serde_json::to_value(r).expect("report serializes");
    let mut blocks = Vec::new();
    if let Some(repos) = v["repos"].as_array_mut() {
        for (i, repo) in repos.iter_mut().enumerate() {
            let rows: Vec<String> = repo["results"]
                .as_array()
                .map(|a| a.iter().map(|x| x.to_string()).collect())
                .unwrap_or_default();
            repo["results"] = serde_json::Value::String(format!("@@results{i}@@"));
            blocks.push(rows);
        }
    }
    let mut out = serde_json::to_string_pretty(&v).expect("value serializes");
    for (i, rows) in blocks.iter().enumerate() {
        let body = if rows.is_empty() {
            "[]".to_string()
        } else {
            format!("[\n        {}\n      ]", rows.join(",\n        "))
        };
        out = out.replace(&format!("\"@@results{i}@@\""), &body);
    }
    out + "\n"
}
