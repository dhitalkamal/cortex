// helpers for problems tests: root-relative problems from a DeadProj (it owns
// the temp dir and the agent), plus a line-padding fixture builder.
#![allow(dead_code)]

use cortex_agent::Problem;

use crate::dead::DeadProj;

pub fn prob(
    path: &str,
    line: usize,
    kind: &'static str,
    message: &str,
    fix: &str,
    evidence: &str,
) -> Problem {
    Problem {
        path: path.to_string(),
        line,
        kind,
        message: message.to_string(),
        fix: fix.to_string(),
        evidence: evidence.to_string(),
    }
}

// every string field with the temp root stripped, so tests write short paths.
fn relative(p: &DeadProj, f: Problem) -> Problem {
    let prefix = format!("{}/", p.root.to_str().unwrap());
    let strip = |s: String| s.replace(&prefix, "");
    Problem {
        path: strip(f.path),
        line: f.line,
        kind: f.kind,
        message: strip(f.message),
        fix: strip(f.fix),
        evidence: strip(f.evidence),
    }
}

pub fn all(p: &DeadProj, sub: Option<&str>) -> Vec<Problem> {
    let abs = sub.map(|s| p.root.join(s).to_str().unwrap().to_string());
    p.agent
        .problems(abs.as_deref())
        .into_iter()
        .map(|f| relative(p, f))
        .collect()
}

pub fn of_kind(p: &DeadProj, kind: &str) -> Vec<Problem> {
    all(p, None)
        .into_iter()
        .filter(|f| f.kind == kind)
        .collect()
}

// `head` followed by comment lines until the file has exactly `total` lines.
pub fn padded(head: &str, comment: &str, total: usize) -> String {
    let mut text = head.to_string();
    let have = text.lines().count();
    for _ in have..total {
        text.push_str(comment);
        text.push('\n');
    }
    text
}
