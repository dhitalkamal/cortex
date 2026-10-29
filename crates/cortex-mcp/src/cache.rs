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

/// Run the codemap tool: build, write, and return `<path>\n<N modules, M files>`.
pub fn codemap_tool(
    agent: &cortex_agent::Agent,
    root: Option<&str>,
    injected: Option<&PathBuf>,
) -> Result<String, String> {
    let root = root.ok_or_else(|| "no project loaded".to_string())?;
    let dir = resolve(injected, Path::new(root));
    let file = write_codemap(&dir, &agent.codemap(root))?;
    let (modules, files) = agent.codemap_counts(root);
    Ok(format!(
        "{}\n{modules} modules, {files} files",
        file.display()
    ))
}
