//! Pure comparison of cortex answers against oracle answers.
//!
//! Matching is by (path, line), not column: cortex reports a symbol's start
//! byte while rust-analyzer reports the name range, and those differ on
//! qualified paths and some items. Line granularity undercounts a line with two
//! uses of the same name; that cost is accepted for robust matching.

use crate::model::{DefOutcome, Exclusion, Pos, SiteResult, UsageCounts};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::Path;

/// Repo-relative path with forward slashes, or None for anything outside root
/// (std, the cargo registry, a sibling dir that merely shares the prefix).
pub fn relativize(root: &Path, abs: &Path) -> Option<String> {
    let rel = abs.strip_prefix(root).ok()?;
    let parts: Vec<String> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    Some(parts.join("/"))
}

fn lines(ps: &[Pos]) -> BTreeSet<(&str, usize)> {
    ps.iter().map(|p| (p.path.as_str(), p.line)).collect()
}

/// `oracle` holds only in-repo targets; `oracle_external` says the oracle also
/// (or only) resolved somewhere outside the repo.
pub fn def_outcome(cortex: &[Pos], oracle: &[Pos], oracle_external: bool) -> DefOutcome {
    match (cortex.is_empty(), oracle.is_empty()) {
        (true, true) if oracle_external => DefOutcome::External,
        (true, true) => DefOutcome::BothEmpty,
        (true, false) => DefOutcome::Missed,
        // the real target is outside the repo, so any in-repo answer is wrong
        (false, true) if oracle_external => DefOutcome::Wrong,
        (false, true) => DefOutcome::Extra,
        (false, false) => {
            let (c, o) = (lines(cortex), lines(oracle));
            if c.is_disjoint(&o) {
                DefOutcome::Wrong
            } else if c.is_subset(&o) {
                DefOutcome::Agree
            } else {
                DefOutcome::Pooled
            }
        }
    }
}

/// def_outcome, plus the Import case: cortex answered only with explicit
/// imports of the name and the oracle resolved outside the repo.
pub fn def_outcome_via_import(
    cortex: &[Pos],
    oracle: &[Pos],
    oracle_external: bool,
    cortex_all_imports: bool,
) -> DefOutcome {
    if cortex_all_imports && !cortex.is_empty() && oracle.is_empty() && oracle_external {
        return DefOutcome::Import;
    }
    def_outcome(cortex, oracle, oracle_external)
}

/// A site's outcome once per-name design choices apply. Goto on `Self`
/// answers the impl header (the oracle's line) and the self type's
/// declaration, so its second line is intended, not a wrong target.
pub fn for_site(name: &str, outcome: DefOutcome) -> DefOutcome {
    match outcome {
        DefOutcome::Pooled if name == "Self" => DefOutcome::Agree,
        other => other,
    }
}

pub fn usage_counts(cortex: &[Pos], oracle: &[Pos]) -> UsageCounts {
    let c = lines(cortex);
    let o = lines(oracle);
    let tp = c.intersection(&o).count();
    UsageCounts {
        tp,
        fp: c.len() - tp,
        fn_: o.len() - tp,
    }
}

/// Whether the oracle's own goto-definition, asked at a usage cortex
/// reported, lands on the declaration (same file and line). rust-analyzer can
/// leave a use out of its references while its goto knows the link (axum's
/// async trait-impl parameters), so a use confirmed this way is a true use.
pub fn confirmed_by_goto(decl: &Pos, goto_answers: &[Pos]) -> bool {
    goto_answers
        .iter()
        .any(|a| a.path == decl.path && a.line == decl.line)
}

/// Keep both answers on a result unless the tools fully agreed.
pub fn attach_evidence(r: &mut SiteResult, cortex: Vec<Pos>, oracle: Vec<Pos>) {
    let agreed = match (r.def, r.usages) {
        (Some(d), _) => matches!(
            d,
            DefOutcome::Agree | DefOutcome::BothEmpty | DefOutcome::Import
        ),
        (None, Some(u)) => u.fp == 0 && u.fn_ == 0,
        (None, None) => true,
    };
    if !agreed {
        // sorted: the oracle answers in hash order, which varies between runs
        r.cortex = cortex;
        r.cortex.sort();
        r.oracle = oracle;
        r.oracle.sort();
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DefCounts {
    pub agree: usize,
    // absent from baselines written before pooled sites were split out
    #[serde(default)]
    pub pooled: usize,
    pub wrong: usize,
    pub missed: usize,
    pub extra: usize,
    pub both_empty: usize,
    pub external: usize,
    pub import: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub sites: usize,
    pub excluded_macro: usize,
    #[serde(default)]
    pub excluded_cfg: usize,
    #[serde(default)]
    pub excluded_oracle_blind: usize,
    #[serde(default)]
    pub excluded_trait_impl: usize,
    pub def: DefCounts,
    pub def_precision: Option<f64>,
    pub def_recall: Option<f64>,
    pub usages: UsageCounts,
    pub usage_precision: Option<f64>,
    pub usage_recall: Option<f64>,
}

fn ratio(num: usize, den: usize) -> Option<f64> {
    (den > 0).then(|| num as f64 / den as f64)
}

pub fn summarize(results: &[SiteResult]) -> Summary {
    let mut s = Summary {
        sites: results.len(),
        ..Summary::default()
    };
    for r in results {
        if r.site.in_macro {
            s.excluded_macro += 1;
            continue;
        }
        match r.excluded {
            Some(Exclusion::Cfg) => {
                s.excluded_cfg += 1;
                continue;
            }
            Some(Exclusion::OracleBlind) => {
                s.excluded_oracle_blind += 1;
                continue;
            }
            Some(Exclusion::TraitImplMember) => {
                s.excluded_trait_impl += 1;
                continue;
            }
            None => {}
        }
        if let Some(d) = r.def {
            let slot = match d {
                DefOutcome::Agree => &mut s.def.agree,
                DefOutcome::Pooled => &mut s.def.pooled,
                DefOutcome::Wrong => &mut s.def.wrong,
                DefOutcome::Missed => &mut s.def.missed,
                DefOutcome::Extra => &mut s.def.extra,
                DefOutcome::BothEmpty => &mut s.def.both_empty,
                DefOutcome::External => &mut s.def.external,
                DefOutcome::Import => &mut s.def.import,
            };
            *slot += 1;
        }
        if let Some(u) = r.usages {
            s.usages.tp += u.tp;
            s.usages.fp += u.fp;
            s.usages.fn_ += u.fn_;
        }
    }
    let d = &s.def;
    // a pooled answer found the target (recall) but also offers a wrong one
    // (precision)
    s.def_precision = ratio(d.agree, d.agree + d.pooled + d.wrong + d.extra);
    s.def_recall = ratio(d.agree + d.pooled, d.agree + d.pooled + d.wrong + d.missed);
    let u = s.usages;
    s.usage_precision = ratio(u.tp, u.tp + u.fp);
    s.usage_recall = ratio(u.tp, u.tp + u.fn_);
    s
}
