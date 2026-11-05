use cortex_bench::repos::{ensure_checkout, parse_manifest, Repo};
use std::path::{Path, PathBuf};
use std::process::Command;

const SHA: &str = "0123456789abcdef0123456789abcdef01234567";

#[test]
fn manifest_parses_entries() {
    let json =
        format!(r#"[{{"name":"rg","url":"https://example.com/rg","sha":"{SHA}","lang":"rust"}}]"#);
    let repos = parse_manifest(&json).unwrap();
    assert_eq!(repos.len(), 1);
    assert_eq!(repos[0].name, "rg");
    assert_eq!(repos[0].sha, SHA);
}

#[test]
fn manifest_rejects_a_short_or_non_hex_sha() {
    let bad = r#"[{"name":"rg","url":"u","sha":"main","lang":"rust"}]"#;
    assert!(parse_manifest(bad).unwrap_err().contains("sha"));
}

#[test]
fn manifest_rejects_duplicate_names() {
    let e = format!(r#"{{"name":"rg","url":"u","sha":"{SHA}","lang":"rust"}}"#);
    let json = format!("[{e},{e}]");
    assert!(parse_manifest(&json).unwrap_err().contains("duplicate"));
}

#[test]
fn manifest_rejects_a_name_that_could_escape_the_cache() {
    let json = format!(r#"[{{"name":"../x","url":"u","sha":"{SHA}","lang":"rust"}}]"#);
    assert!(parse_manifest(&json).unwrap_err().contains("name"));
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("cortex-bench-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn checkout_fetches_the_pinned_sha_and_reuses_the_cache() {
    let src = scratch("src");
    git(&src, &["init", "-q"]);
    git(&src, &["config", "uploadpack.allowAnySHA1InWant", "true"]);
    std::fs::write(src.join("a.rs"), "fn first() {}\n").unwrap();
    git(&src, &["add", "."]);
    git(
        &src,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qm",
            "one",
        ],
    );
    let pinned = git(&src, &["rev-parse", "HEAD"]);
    // a later commit must not be what we get back
    std::fs::write(src.join("a.rs"), "fn second() {}\n").unwrap();
    git(
        &src,
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "commit",
            "-qam",
            "two",
        ],
    );

    let cache = scratch("cache");
    let repo = Repo {
        name: "demo".into(),
        url: format!("file://{}", src.display()),
        sha: pinned.clone(),
        lang: "rust".into(),
    };
    let dir = ensure_checkout(&repo, &cache).unwrap();
    assert_eq!(git(&dir, &["rev-parse", "HEAD"]), pinned);
    assert_eq!(
        std::fs::read_to_string(dir.join("a.rs")).unwrap(),
        "fn first() {}\n"
    );

    // second call must not refetch: break the url and expect success anyway
    let offline = Repo {
        url: "file:///nonexistent".into(),
        ..repo
    };
    assert_eq!(ensure_checkout(&offline, &cache).unwrap(), dir);

    let _ = std::fs::remove_dir_all(&src);
    let _ = std::fs::remove_dir_all(&cache);
}
