//! Cache dir resolution and the files the server writes there.

use std::path::{Path, PathBuf};

// under cfg(test) every Server gets a per-process tempdir so tests never
// touch the real cache; otherwise None defers to env/home resolution
pub fn default_cache_dir() -> Option<PathBuf> {
    if cfg!(test) {
        Some(std::env::temp_dir().join(format!("cortex-mcp-cache-{}", std::process::id())))
    } else {
        None
    }
}

/// The injected dir verbatim, else <env base or home cache>/<name>-<hash> for `root`.
pub fn resolve(injected: Option<&PathBuf>, root: &Path) -> PathBuf {
    match injected {
        Some(d) => d.clone(),
        None => {
            let env = std::env::var("CORTEX_CACHE_DIR").ok();
            let home = std::env::var_os("HOME").map(PathBuf::from);
            cortex_agent::manifest::cache_dir_for(root, env.as_deref(), home.as_deref())
        }
    }
}

// write one named artifact into the dir, creating it first, returning its path
pub(crate) fn write_artifact(dir: &Path, name: &str, text: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let file = dir.join(name);
    std::fs::write(&file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    Ok(file)
}

// manifest.json holds the state CODEMAP.md reflects, None when absent,
// unreadable, or of another version
fn read_recorded(dir: &Path) -> Option<cortex_agent::manifest::Manifest> {
    cortex_agent::manifest::Manifest::read(dir).ok()
}

/// Run the map_page tool: writes MAP.html next to CODEMAP.md and returns
/// `<path>\n<N nodes, M edges>`. The page embeds the real map data
/// (`map_page_json`) and is built from a scratch agent so the live agent is
/// untouched.
pub fn map_page_tool(root: Option<&str>, injected: Option<&PathBuf>) -> Result<String, String> {
    let root = root.ok_or_else(|| "no project loaded".to_string())?;
    let dir = resolve(injected, Path::new(root));
    let mut scratch = cortex_agent::Agent::new();
    scratch.load_project(root);
    let data = scratch.map_page_json(root);
    let count = |k: &str| data[k].as_array().map_or(0, Vec::len);
    let summary = format!("{} nodes, {} edges", count("nodes"), count("edges"));
    let html = cortex_agent::map_page::map_html_from(&data)?;
    let file = write_artifact(&dir, "MAP.html", &html)?;
    Ok(format!("{}\n{summary}", file.display()))
}

/// Run the codemap tool: returns `<path>\n<N modules, M files>`. CODEMAP.md and
/// graph.html are rewritten together only when the project changed since the
/// last generation or either file is missing; a changed project is loaded into a scratch agent, so the
/// live agent and the server file ids are never replaced.
pub fn codemap_tool(
    agent: &mut cortex_agent::Agent,
    root: Option<&str>,
    injected: Option<&PathBuf>,
) -> Result<String, String> {
    let root = root.ok_or_else(|| "no project loaded".to_string())?;
    let dir = resolve(injected, Path::new(root));
    let current = cortex_agent::manifest::Manifest::build(Path::new(root))?;
    let file = dir.join("CODEMAP.md");
    let fresh = file.exists()
        && dir.join("graph.html").exists()
        && read_recorded(&dir).as_ref() == Some(&current);
    let (modules, files) = if fresh {
        agent.codemap_counts(root)
    } else {
        // regenerate from a scratch agent so the live agent and the server's
        // path -> FileId map stay consistent (opened files, hand edits survive)
        let mut scratch = cortex_agent::Agent::new();
        scratch.load_project(root);
        write_artifact(&dir, "CODEMAP.md", &scratch.codemap_full(root))?;
        write_artifact(&dir, "graph.html", &scratch.graph_html(root))?;
        current.write(&dir)?;
        scratch.codemap_counts(root)
    };
    Ok(format!(
        "{}\n{modules} modules, {files} files",
        file.display()
    ))
}
