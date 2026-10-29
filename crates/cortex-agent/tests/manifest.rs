// tests for the cache dir resolution and manifest building.
use std::path::{Path, PathBuf};

use cortex_agent::manifest::{cache_dir_for, Manifest};

// unique scratch dir under the system temp dir, removed first if stale
fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-manifest-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn put(root: &Path, rel: &str, text: &str) {
    let p = root.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, text).unwrap();
}

// the name-hash leaf of the home-based dir, the shape the env base must reuse too
fn home_leaf(root: &Path) -> std::ffi::OsString {
    let d = cache_dir_for(root, None, Some(Path::new("/home/u")));
    d.file_name().unwrap().to_os_string()
}

#[test]
fn env_override_is_a_base_with_name_hash_subdir() {
    let root = scratch("env-root");
    let dir = cache_dir_for(
        &root,
        Some("/tmp/cortex-explicit"),
        Some(Path::new("/home/u")),
    );
    assert_eq!(
        dir,
        PathBuf::from("/tmp/cortex-explicit").join(home_leaf(&root))
    );
}

#[test]
fn two_roots_sharing_one_env_base_get_different_dirs() {
    let a = scratch("envshare-a").join("app");
    let b = scratch("envshare-b").join("app");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let da = cache_dir_for(&a, Some("/tmp/shared"), None);
    let db = cache_dir_for(&b, Some("/tmp/shared"), None);
    assert_ne!(da, db);
    assert_eq!(da.parent().unwrap(), Path::new("/tmp/shared"));
    assert_eq!(db.parent().unwrap(), Path::new("/tmp/shared"));
}

#[test]
fn default_dir_is_home_cache_name_dash_hex_hash() {
    let base = scratch("shape");
    let root = base.join("my proj!");
    std::fs::create_dir_all(&root).unwrap();
    let dir = cache_dir_for(&root, None, Some(Path::new("/home/u")));
    let parent = dir.parent().unwrap().to_path_buf();
    assert_eq!(parent, PathBuf::from("/home/u/.cache/cortex"));
    let leaf = dir.file_name().unwrap().to_str().unwrap().to_string();
    let (name, hash) = leaf.rsplit_once('-').unwrap();
    assert_eq!(name, "my_proj_");
    assert!(hash.len() >= 8, "hash too short: {hash}");
    assert!(
        hash.chars().all(|c| c.is_ascii_hexdigit()),
        "not hex: {hash}"
    );
}

#[test]
fn same_root_gives_same_dir() {
    let root = scratch("determ");
    let home = Path::new("/home/u");
    assert_eq!(
        cache_dir_for(&root, None, Some(home)),
        cache_dir_for(&root, None, Some(home))
    );
}

#[test]
fn same_basename_different_roots_differ() {
    let a = scratch("collide-a").join("app");
    let b = scratch("collide-b").join("app");
    std::fs::create_dir_all(&a).unwrap();
    std::fs::create_dir_all(&b).unwrap();
    let home = Path::new("/home/u");
    assert_ne!(
        cache_dir_for(&a, None, Some(home)),
        cache_dir_for(&b, None, Some(home))
    );
}

// FNV-1a 64 as lowercase 16-digit hex, computed independently of the implementation
fn fnv1a_hex(bytes: &[u8]) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{h:016x}")
}

#[test]
fn build_records_indexed_files_sorted_with_size_and_hash() {
    let root = scratch("build");
    put(&root, "src/b.rs", "fn b() {}\n");
    put(&root, "a.rs", "fn a() {}\n");
    put(&root, "src/deep/c.rs", "fn c() { let x = 1; }\n");
    put(&root, "notes.txt", "not source");
    put(&root, "target/gen.rs", "fn ignored() {}\n");
    put(&root, ".hidden/h.rs", "fn hidden() {}\n");
    let m = Manifest::build(&root).unwrap();
    let got: Vec<(String, u64, String)> = m
        .entries
        .iter()
        .map(|e| (e.path.clone(), e.size, e.hash.clone()))
        .collect();
    let want = vec![
        ("a.rs".to_string(), 10, fnv1a_hex(b"fn a() {}\n")),
        ("src/b.rs".to_string(), 10, fnv1a_hex(b"fn b() {}\n")),
        (
            "src/deep/c.rs".to_string(),
            22,
            fnv1a_hex(b"fn c() { let x = 1; }\n"),
        ),
    ];
    assert_eq!(got, want);
    assert_eq!(m.version, 1);
}

#[test]
fn write_then_read_round_trips_via_manifest_json() {
    let root = scratch("rt-root");
    put(&root, "a.rs", "fn a() {}\n");
    let dir = scratch("rt-cache");
    let m = Manifest::build(&root).unwrap();
    let path = m.write(&dir).unwrap();
    assert_eq!(path, dir.join("manifest.json"));
    assert_eq!(Manifest::read(&dir).unwrap(), m);
}
