//! Types shared by the sampler, the lsp client and the scorer.
//!
//! Positions use the cortex convention throughout: repo-relative path with
//! forward slashes, 1-based line, 1-based byte column. The lsp client converts
//! at its boundary (it negotiates utf-8 offsets, so col = character + 1).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct Pos {
    pub path: String,
    pub line: usize,
    pub col: usize,
}

/// What a sampled identifier is, read from syntax alone (never from cortex),
/// so the sample does not inherit cortex's blind spots.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    /// the name being declared (fn/struct/let pattern ...): scores find-usages
    Decl,
    /// any other identifier: scores goto-definition
    Ref,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Site {
    pub pos: Pos,
    /// byte offset of the identifier start in the file, what cortex queries take
    pub byte: usize,
    pub name: String,
    pub role: Role,
    /// inside a macro invocation token tree; excluded from scores because the
    /// oracle runs with proc macros and build scripts disabled
    pub in_macro: bool,
}

/// A location as the lsp server reported it, before relativizing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RawLoc {
    pub abs_path: std::path::PathBuf,
    /// 0-based line and 0-based utf-8 byte offset, straight from the wire
    pub line0: u32,
    pub char0: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum DefOutcome {
    /// every cortex definition line is one the oracle reports
    Agree,
    /// cortex names an oracle line but also lines the oracle lacks: the
    /// right target is in there, next to a wrong one
    Pooled,
    /// both answered, no overlap
    Wrong,
    /// oracle found an in-repo definition, cortex returned nothing
    Missed,
    /// cortex answered, oracle found nothing
    Extra,
    /// neither answered (keywords, labels, unresolvable names)
    BothEmpty,
    /// oracle points outside the repo (std, dependencies); cortex is silent
    /// there by design, so these never count against it
    External,
    /// oracle points outside the repo and cortex stopped at the in-repo `use`
    /// that names the item: the right answer for a repo-only index, not scored
    Import,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageCounts {
    pub tp: usize,
    pub fp: usize,
    pub fn_: usize,
}

/// Why a sampled site was left out of the score.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Exclusion {
    /// the oracle does not analyze the file (not in its cargo workspace, or a
    /// module behind a cfg it has not enabled)
    OracleBlind,
    /// under a cfg the oracle has not enabled
    Cfg,
    /// a usage query on a member of `impl Trait for T` (see regions.rs)
    TraitImplMember,
}

/// One scored site, kept in the json so a regression can be traced to code.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SiteResult {
    pub site: Site,
    pub def: Option<DefOutcome>,
    pub usages: Option<UsageCounts>,
    /// both tools' answers, kept only where they disagree so the json stays
    /// small and every miss can be traced
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cortex: Vec<Pos>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub oracle: Vec<Pos>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excluded: Option<Exclusion>,
}
