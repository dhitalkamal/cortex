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

/// The injected dir verbatim, else env override or home-based dir for `root`.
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

// write CODEMAP.md into the dir, creating it first, returning its path
fn write_codemap(dir: &Path, text: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    let file = dir.join("CODEMAP.md");
    std::fs::write(&file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    Ok(file)
}

const CODEMAP_MANIFEST: &str = "codemap-manifest.json";

// manifest recorded at the last CODEMAP generation, None when absent or unreadable
fn read_recorded(dir: &Path) -> Option<cortex_agent::manifest::Manifest> {
    let text = std::fs::read_to_string(dir.join(CODEMAP_MANIFEST)).ok()?;
    let m: cortex_agent::manifest::Manifest = serde_json::from_str(&text).ok()?;
    // an other-version record is treated as absent
    m.check_version().ok()
}

// record the manifest in its own file, apart from the one load_project writes
fn write_recorded(dir: &Path, m: &cortex_agent::manifest::Manifest) -> Result<(), String> {
    let file = dir.join(CODEMAP_MANIFEST);
    let text = serde_json::to_string_pretty(m).map_err(|e| e.to_string())?;
    std::fs::write(&file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

/// Run the codemap tool: returns `<path>\n<N modules, M files>`. CODEMAP.md is
/// rewritten only when the project changed since the last generation or the
/// file is missing; a changed project is reloaded into a fresh agent first,
/// because load_files skips paths that are already loaded.
pub fn codemap_tool(
    agent: &mut cortex_agent::Agent,
    root: Option<&str>,
    injected: Option<&PathBuf>,
) -> Result<String, String> {
    let root = root.ok_or_else(|| "no project loaded".to_string())?;
    let dir = resolve(injected, Path::new(root));
    let current = cortex_agent::manifest::Manifest::build(Path::new(root))?;
    let file = dir.join("CODEMAP.md");
    let fresh = file.exists() && read_recorded(&dir).as_ref() == Some(&current);
    if !fresh {
        *agent = cortex_agent::Agent::new();
        agent.load_project(root);
        write_codemap(&dir, &agent.codemap(root))?;
        write_recorded(&dir, &current)?;
    }
    let (modules, files) = agent.codemap_counts(root);
    Ok(format!(
        "{}\n{modules} modules, {files} files",
        file.display()
    ))
}
