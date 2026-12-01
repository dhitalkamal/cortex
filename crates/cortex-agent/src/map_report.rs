//! MAP_REPORT.md text: summary counts plus entry points, problems, dead code,
//! hot spots and cycles, capped so a huge project still fits one read.

use crate::agent::Agent;
use crate::map_report_lines::{capped, dead_section, Stripper};
use crate::problems::Problem;

/// Hard cap on the report text, in chars. The per-section budgets below sum
/// to less, so the cap holds without cutting any line.
pub const MAP_REPORT_MAX_CHARS: usize = 20_000;

const ENTRY_BUDGET: usize = 4_000;
const PROBLEM_BUDGET: usize = 6_000;
const DEAD_BUDGET: usize = 4_000;
const HOT_BUDGET: usize = 2_500;
const CYCLE_BUDGET: usize = 2_500;

impl Agent {
    /// The MAP_REPORT.md text for the loaded project under `root`: root
    /// relative paths, fixed section order, "none" for empty sections.
    pub fn map_report(&self, root: &str) -> String {
        let s = Stripper::new(root);
        let entries = self.entry_points(None);
        let problems = self.problems(None);
        let (dead, possible): (Vec<_>, Vec<_>) = self
            .dead_code(None)
            .into_iter()
            .partition(|d| d.confidence == "exact");
        let dead_files = dead.iter().filter(|d| d.kind == "file").count();

        let spot_line = |p: &Problem| s.strip(&format!("{}:{} {}", p.path, p.line, p.message));
        let entry_lines: Vec<String> = entries
            .iter()
            .map(|e| s.strip(&format!("{}:{} {} {}", e.path, e.line, e.kind, e.name)))
            .collect();
        let problem_lines: Vec<String> = problems
            .iter()
            .map(|p| {
                s.strip(&format!(
                    "{} {}:{} {} fix: {}",
                    p.kind, p.path, p.line, p.message, p.fix
                ))
            })
            .collect();
        let dead_lines: Vec<String> = dead
            .iter()
            .map(|d| {
                s.strip(&format!(
                    "{}:{} {} {} ({})",
                    d.path, d.line, d.kind, d.name, d.confidence
                ))
            })
            .collect();
        let of = |kind: &str| -> Vec<String> {
            problems
                .iter()
                .filter(|p| p.kind == kind)
                .map(spot_line)
                .collect()
        };
        let hot_lines = of("hot_spot");
        let cycle_lines = of("cycle");

        let mut out = String::from("# Map report\n\n## Summary\n");
        let counts = [
            ("files", self.overview().files.len()),
            ("entry points", entries.len()),
            ("problems", problems.len()),
            ("dead files", dead_files),
            ("dead defs", dead.len() - dead_files),
            ("hot spots", hot_lines.len()),
            ("cycles", cycle_lines.len()),
        ];
        for (label, n) in counts {
            out.push_str(&format!("- {label}: {n}\n"));
        }
        let sections = [
            ("Entry points", capped(&entry_lines, ENTRY_BUDGET)),
            ("Problems", capped(&problem_lines, PROBLEM_BUDGET)),
            (
                "Dead code",
                dead_section(&dead_lines, possible.len(), DEAD_BUDGET),
            ),
            ("Hot spots", capped(&hot_lines, HOT_BUDGET)),
            ("Cycles", capped(&cycle_lines, CYCLE_BUDGET)),
        ];
        for (title, lines) in sections {
            out.push_str(&format!("\n## {title}\n"));
            for l in lines {
                out.push_str(&l);
                out.push('\n');
            }
        }
        out
    }
}
