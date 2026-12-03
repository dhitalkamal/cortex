// integration tests for cortex-mcp argument handling: stdio server, codemap, unknown flags, version extras.
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(10);

struct Run {
    status: Option<ExitStatus>,
    stdout: String,
    stderr: String,
}

fn spawn(args: &[&str]) -> Child {
    Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

// poll try_wait until the deadline, then kill so a hang fails instead of blocking forever.
// `_keep` holds the stdin pipe open until the child is done.
fn finish(mut child: Child, _keep: Option<std::process::ChildStdin>) -> Run {
    let start = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().unwrap() {
            break Some(s);
        }
        if start.elapsed() > DEADLINE {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stdout = String::new();
    let mut stderr = String::new();
    child
        .stdout
        .take()
        .unwrap()
        .read_to_string(&mut stdout)
        .unwrap();
    child
        .stderr
        .take()
        .unwrap()
        .read_to_string(&mut stderr)
        .unwrap();
    Run {
        status,
        stdout,
        stderr,
    }
}

// stdin stays open and idle: a process that reads it blocks until the deadline
fn run_with_idle_stdin(args: &[&str]) -> Run {
    let mut child = spawn(args);
    let pipe = child.stdin.take();
    finish(child, pipe)
}

fn scratch(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("cortex-args-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn no_arguments_serves_mcp_over_stdio_and_answers_initialize() {
    let mut child = spawn(&[]);
    let mut stdin = child.stdin.take().unwrap();
    let request = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"cli-args-test","version":"0"}}}"#;
    writeln!(stdin, "{request}").unwrap();
    drop(stdin);
    let run = finish(child, None);
    let status = run.status.expect("server hung after stdin closed");
    assert!(status.success(), "exit status was {status}: {}", run.stderr);
    let line = run
        .stdout
        .lines()
        .find(|l| !l.trim().is_empty())
        .unwrap_or_else(|| panic!("no response on stdout, stderr: {}", run.stderr));
    let response: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(response["id"], serde_json::json!(1), "{line}");
    assert!(response.get("result").is_some(), "{line}");
}

#[test]
fn codemap_with_a_root_prints_the_path_of_an_existing_codemap() {
    let root = scratch("cm-root");
    std::fs::write(root.join("solo.py"), "def solo():\n    return 1\n").unwrap();
    let cache = scratch("cm-cache");
    let home = scratch("cm-home");
    let out = Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .args(["codemap", root.to_str().unwrap()])
        .env("CORTEX_CACHE_DIR", &cache)
        .env("HOME", &home)
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.status.success(), "{:?}", out.status);
    let printed = String::from_utf8(out.stdout).unwrap();
    let path = PathBuf::from(printed.trim_end_matches('\n'));
    assert_eq!(path.file_name().unwrap(), "CODEMAP.md", "{printed}");
    assert!(path.is_file(), "{printed}");
}

fn assert_usage_error(flag: &str) {
    let run = run_with_idle_stdin(&[flag]);
    let status = run
        .status
        .unwrap_or_else(|| panic!("{flag} hung instead of exiting"));
    assert_eq!(status.code(), Some(2), "{flag}: stderr {}", run.stderr);
    assert_eq!(run.stdout, "", "{flag}: stdout must be empty");
    let err = run.stderr.to_lowercase();
    assert!(err.contains("usage"), "{flag}: {:?}", run.stderr);
    assert!(err.contains("cortex-mcp"), "{flag}: {:?}", run.stderr);
}

#[test]
fn unknown_long_flag_prints_usage_and_exits_2_without_reading_stdin() {
    assert_usage_error("--bogus");
}

#[test]
fn unknown_short_flag_prints_usage_and_exits_2_without_reading_stdin() {
    assert_usage_error("-x");
}

#[test]
fn help_flag_prints_usage_and_exits_2_without_reading_stdin() {
    assert_usage_error("--help");
}

fn assert_version_line_ignoring_extras(args: &[&str]) {
    let run = run_with_idle_stdin(args);
    let status = run.status.expect("version flag hung instead of exiting");
    assert!(status.success(), "exit status was {status}");
    assert_eq!(run.stderr, "", "stderr must be empty");
    let prefix = format!("cortex-mcp {} (", env!("CARGO_PKG_VERSION"));
    let line = run.stdout.strip_suffix('\n').expect("trailing newline");
    let commit = line
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("line does not match `{prefix}<commit>)`: {line:?}"));
    let is_hex = !commit.is_empty()
        && commit.len() <= 40
        && commit.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    assert!(is_hex || commit == "unknown", "bad commit: {commit:?}");
    // extras must not change the output
    let plain = run_with_idle_stdin(&args[..1]);
    assert_eq!(run.stdout, plain.stdout);
}

#[test]
fn version_flag_ignores_extra_arguments() {
    assert_version_line_ignoring_extras(&["--version", "extra", "args"]);
}

#[test]
fn short_version_flag_ignores_extra_arguments() {
    assert_version_line_ignoring_extras(&["-V", "extra", "args"]);
}
