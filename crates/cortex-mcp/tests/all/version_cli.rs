// integration tests for `cortex-mcp --version`: one line, exit 0, never starts the server.
use std::io::Read;
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

const DEADLINE: Duration = Duration::from_secs(10);

struct Run {
    status: Option<std::process::ExitStatus>,
    stdout: String,
    stderr: String,
}

fn spawn(flag: &str, stdin: Stdio) -> Child {
    Command::new(env!("CARGO_BIN_EXE_cortex-mcp"))
        .arg(flag)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap()
}

// poll try_wait until the deadline, then kill so a hang fails instead of blocking forever.
// `_keep` holds the stdin pipe open (never written) until the child is done.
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

fn run_with_null_stdin(flag: &str) -> Run {
    finish(spawn(flag, Stdio::null()), None)
}

fn run_with_open_pipe_stdin(flag: &str) -> Run {
    let mut child = spawn(flag, Stdio::piped());
    let pipe = child.stdin.take();
    finish(child, pipe)
}

// whole-output check: "cortex-mcp <version> (<hex commit or unknown>)\n"
fn assert_version_line(run: &Run) {
    let status = run.status.expect("version flag hung instead of exiting");
    assert!(status.success(), "exit status was {status}");
    assert_eq!(run.stderr, "", "stderr must be empty");
    let line = run
        .stdout
        .strip_suffix('\n')
        .unwrap_or_else(|| panic!("stdout must end with a newline: {:?}", run.stdout));
    assert!(
        !line.contains('\n'),
        "stdout must be one line: {:?}",
        run.stdout
    );
    let prefix = format!("cortex-mcp {} (", env!("CARGO_PKG_VERSION"));
    let commit = line
        .strip_prefix(&prefix)
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or_else(|| panic!("line does not match `{prefix}<commit>)`: {line:?}"));
    let is_hex = !commit.is_empty()
        && commit.len() <= 40
        && commit.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'));
    assert!(
        is_hex || commit == "unknown",
        "commit must be short hex or unknown: {commit:?}"
    );
}

#[test]
fn version_flag_prints_one_line_with_crate_version_and_commit_when_stdin_is_closed() {
    assert_version_line(&run_with_null_stdin("--version"));
}

#[test]
fn version_flag_exits_without_reading_stdin_when_stdin_is_an_open_idle_pipe() {
    assert_version_line(&run_with_open_pipe_stdin("--version"));
}

#[test]
fn short_version_flag_prints_one_line_with_crate_version_and_commit_when_stdin_is_closed() {
    assert_version_line(&run_with_null_stdin("-V"));
}

#[test]
fn short_version_flag_exits_without_reading_stdin_when_stdin_is_an_open_idle_pipe() {
    assert_version_line(&run_with_open_pipe_stdin("-V"));
}
