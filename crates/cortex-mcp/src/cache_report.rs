//! The map_report tool: MAP_REPORT.md written next to CODEMAP.md.

use std::path::{Path, PathBuf};

use serde_json::{json, Value};

use crate::cache::{resolve, write_artifact};
use crate::format::Format;

/// Run the map_report tool: returns the file path and a summary of the counts.
/// The report comes from a scratch agent so the live agent and the server's
/// file ids are never replaced, same as the codemap tool.
pub fn map_report_tool(
    args: &Value,
    root: Option<&str>,
    injected: Option<&PathBuf>,
) -> Result<String, String> {
    let root = root.ok_or_else(|| "no project loaded".to_string())?;
    let fmt = Format::parse(args)?;
    let dir = resolve(injected, Path::new(root));
    let mut agent = cortex_agent::Agent::new();
    agent.load_project(root);
    let file = write_artifact(&dir, "MAP_REPORT.md", &agent.map_report(root))?;
    let problems = agent.problems(None);
    let of = |kind: &str| problems.iter().filter(|p| p.kind == kind).count();
    let entry_points = agent.entry_points(None).len();
    let dead = agent.dead_code(None).len();
    let (hot, cycles) = (of("hot_spot"), of("cycle"));
    let summary = json!({
        "path": file.display().to_string(),
        "summary": {
            "entry_points": entry_points,
            "problems": problems.len(),
            "dead": dead,
            "hot_spots": hot,
            "cycles": cycles,
        }
    });
    Ok(fmt.render(&summary, || {
        format!(
            "{}\n{entry_points} entry points, {} problems, {dead} dead, {hot} hot spots, {cycles} cycles",
            file.display(),
            problems.len()
        )
    }))
}
