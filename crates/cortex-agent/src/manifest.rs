//! On-disk manifest of the files load_project indexes, plus cache dir resolution.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// Current manifest format version.
pub const FORMAT_VERSION: u32 = 1;

const MANIFEST_FILE: &str = "manifest.json";

/// One indexed file: root-relative `/` path, size, mtime (secs), FNV-1a hex hash.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub mtime: u64,
    pub hash: String,
}

/// The manifest: a format version plus entries sorted by path.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub entries: Vec<Entry>,
}

// FNV-1a 64 over raw bytes, as 16-digit lowercase hex
fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("{h:016x}")
}

/// Cache dir for a root: <base>/<name>-<hash>, where base is the env override
/// (a base dir shared by many projects) or home/.cache/cortex.
/// The hash covers the canonical root path so equal basenames do not collide.
pub fn cache_dir_for(root: &Path, env_override: Option<&str>, home: Option<&Path>) -> PathBuf {
    let canon = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let name: String = canon
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    let name = if name.is_empty() {
        "root".to_string()
    } else {
        name
    };
    let hash = fnv1a_hex(canon.to_string_lossy().as_bytes());
    let base = match env_override {
        Some(dir) => PathBuf::from(dir),
        None => home
            .map(|h| h.join(".cache"))
            .unwrap_or_else(|| PathBuf::from(".cache"))
            .join("cortex"),
    };
    base.join(format!("{name}-{hash}"))
}

impl Manifest {
    /// Manifest of exactly the files Agent::load_project would index.
    pub fn build(root: &Path) -> Result<Manifest, String> {
        let mut files = Vec::new();
        crate::walk::collect_sources(root, &mut files);
        let mut entries = Vec::with_capacity(files.len());
        for (path, text) in files {
            let abs = Path::new(&path);
            let rel = abs
                .strip_prefix(root)
                .map_err(|e| format!("{path}: {e}"))?
                .to_string_lossy()
                .replace('\\', "/");
            // mtime is best effort: 0 when the platform or file can't say
            let mtime = std::fs::metadata(abs)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            entries.push(Entry {
                path: rel,
                size: text.len() as u64,
                mtime,
                hash: fnv1a_hex(text.as_bytes()),
            });
        }
        entries.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(Manifest {
            version: FORMAT_VERSION,
            entries,
        })
    }

    /// Write `<dir>/manifest.json`, creating dir; returns the file path.
    pub fn write(&self, dir: &Path) -> Result<PathBuf, String> {
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(MANIFEST_FILE);
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&path, text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(path)
    }

    /// Read `<dir>/manifest.json` back.
    pub fn read(dir: &Path) -> Result<Manifest, String> {
        let path = dir.join(MANIFEST_FILE);
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let m: Manifest =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        m.check_version()
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Ok(self) only when the version is FORMAT_VERSION; other versions are unusable.
    pub fn check_version(self) -> Result<Manifest, String> {
        if self.version == FORMAT_VERSION {
            Ok(self)
        } else {
            Err(format!(
                "manifest version {} != {FORMAT_VERSION}",
                self.version
            ))
        }
    }
}
