//! Clusters and hubs sections appended to the codemap text. Bounded by
//! construction: SECTIONS_BUDGET chars at most, whatever the project size.

use crate::Agent;
use crate::codemap::MAX_CHARS;
use crate::codemap_clusters::Cluster;
use crate::codemap_hubs::Hubs;

/// Upper bound on the rendered sections, in chars.
pub(crate) const SECTIONS_BUDGET: usize = 2000;

const MAX_CLUSTERS: usize = 12;
const MAIN_FILES: usize = 3;
const MAX_HUBS: usize = 5;
// longest name or path shown, so one huge path cannot eat the budget
const MAX_NAME: usize = 80;

// cut a name to MAX_NAME chars with a ".." marker
fn clip(s: &str) -> String {
    if s.chars().count() <= MAX_NAME {
        return s.to_string();
    }
    let head: String = s.chars().take(MAX_NAME - 2).collect();
    format!("{head}..")
}

// comma list of at most `max` items, then "(N more)" for the rest
fn list(items: &[String], max: usize) -> String {
    let mut line = items
        .iter()
        .take(max)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if items.len() > max {
        line.push_str(&format!(" ({} more)", items.len() - max));
    }
    line
}

// `name (n)` entries for the top MAX_HUBS hubs
fn pairs(v: &[(String, usize)]) -> String {
    v.iter()
        .take(MAX_HUBS)
        .map(|(k, n)| format!("{} ({n})", clip(k)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Render the `clusters` and `hubs` sections, empty when there are no
/// clusters. Each section starts with its own line and every line ends
/// with a newline.
pub(crate) fn render(mut clusters: Vec<Cluster>, hubs: Hubs) -> String {
    if clusters.is_empty() {
        return String::new();
    }
    // name order, member list as tiebreak, so output is deterministic
    clusters.sort_by(|a, b| a.name.cmp(&b.name).then_with(|| a.files.cmp(&b.files)));
    let mut out = String::from("clusters\n");
    for c in clusters.iter().take(MAX_CLUSTERS) {
        let main: Vec<String> = c.files.iter().map(|f| clip(f)).collect();
        out.push_str(&format!(
            "cluster {}\nfiles: {}\nmain files: {}\n",
            clip(&c.name),
            c.files.len(),
            list(&main, MAIN_FILES)
        ));
    }
    if clusters.len() > MAX_CLUSTERS {
        out.push_str(&format!(
            "({} more clusters)\n",
            clusters.len() - MAX_CLUSTERS
        ));
    }
    out.push_str(&format!(
        "hubs\nhub files: {}\nhub symbols: {}\n",
        pairs(&hubs.files),
        pairs(&hubs.symbols)
    ));
    // worst case is well under the budget, but never exceed it: cut at a
    // line boundary as a last resort
    if out.chars().count() > SECTIONS_BUDGET {
        let mut cut = String::new();
        for l in out.lines() {
            if cut.chars().count() + l.chars().count() + 1 > SECTIONS_BUDGET {
                break;
            }
            cut.push_str(l);
            cut.push('\n');
        }
        return cut;
    }
    out
}

impl Agent {
    /// Modules map plus the clusters and hubs sections, at most MAX_CHARS
    /// in total. Without clusters this equals `codemap`.
    pub fn codemap_full(&self, root: &str) -> String {
        let sections = render(self.clusters(root), self.hubs(root, MAX_HUBS));
        // modules get whatever the bounded sections leave of the total cap
        let limit = MAX_CHARS - sections.chars().count();
        let mut out = crate::codemap_rollup::fit(self.modules(root), limit);
        out.push_str(&sections);
        out
    }
}
