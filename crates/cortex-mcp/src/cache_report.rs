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
    let (text, counts) = agent.map_report_with_counts(root);
    let file = write_artifact(&dir, "MAP_REPORT.md", &text)?;
    let cortex_agent::MapReportCounts {
        entry_points,
        problems,
        dead,
        hot_spots: hot,
        cycles,
    } = counts;
    let summary = json!({
        "path": file.display().to_string(),
        "summary": {
            "entry_points": entry_points,
            "problems": problems,
            "dead": dead,
            "hot_spots": hot,
            "cycles": cycles,
        }
    });
    Ok(fmt.render(&summary, || {
        format!(
            "{}\n{entry_points} entry points, {problems} problems, {dead} dead, {hot} hot spots, {cycles} cycles",
            file.display()
        )
    }))
}
