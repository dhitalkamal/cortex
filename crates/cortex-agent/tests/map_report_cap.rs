// the report never exceeds MAP_REPORT_MAX_CHARS, even with thousands of
// findings: per-section item caps, "... and N more" lines, true summary counts,
// and no line is ever cut in the middle.
#[path = "common/report.rs"]
mod report;

use cortex_agent::MAP_REPORT_MAX_CHARS;
use report::{section, summary_count, RepProj, HEADINGS};

const FILES: usize = 3000;

// thousands of python files nothing imports: dead files, each a problem too.
fn dead_files_project() -> RepProj {
    let files: Vec<(String, String)> = (0..FILES)
        .map(|i| {
            (
                format!("pkg/u{i}.py"),
                format!("def f{i}():\n    return {i}\n"),
            )
        })
        .collect();
    RepProj::new(&files)
}

// thousands of rust test fns, each an entry point.
fn entry_points_project() -> RepProj {
    let mut files = vec![(
        "Cargo.toml".to_string(),
        "[package]\nname = \"pk\"\n".to_string(),
    )];
    for i in 0..FILES {
        files.push((
            format!("tests/t{i}.rs"),
            format!("#[test]\nfn case{i}() {{}}\n"),
        ));
    }
    RepProj::new(&files)
}

fn more_count(lines: &[&str]) -> usize {
    let last = lines.last().expect("empty section");
    let n = last
        .strip_prefix("... and ")
        .and_then(|r| r.strip_suffix(" more"))
        .unwrap_or_else(|| panic!("last line is not a more line: {last}"));
    n.parse().unwrap()
}

#[test]
fn the_cap_is_a_sane_positive_limit() {
    assert!(std::hint::black_box(MAP_REPORT_MAX_CHARS) >= 2000);
}

#[test]
fn thousands_of_dead_files_stay_under_the_cap() {
    let p = dead_files_project();
    let text = p.report();
    assert!(
        text.len() <= MAP_REPORT_MAX_CHARS,
        "{} > {MAP_REPORT_MAX_CHARS}",
        text.len()
    );
    for h in HEADINGS {
        assert!(text.lines().any(|l| l == h), "missing {h}");
    }
    assert!(text.ends_with('\n'));
}

#[test]
fn summary_counts_stay_the_true_totals_when_items_are_capped() {
    let p = dead_files_project();
    let text = p.report();
    let dead = p.agent.dead_code(None);
    let dead_files = dead.iter().filter(|d| d.kind == "file").count();
    assert!(dead_files >= FILES - 1, "{dead_files}");
    assert_eq!(summary_count(&text, "files"), FILES);
    assert_eq!(summary_count(&text, "dead files"), dead_files);
    assert_eq!(summary_count(&text, "dead defs"), dead.len() - dead_files);
    assert_eq!(
        summary_count(&text, "problems"),
        p.agent.problems(None).len()
    );
}

#[test]
fn capped_problems_end_with_an_accurate_and_n_more_line() {
    let p = dead_files_project();
    let text = p.report();
    let total = p.agent.problems(None).len();
    let lines = section(&text, "## Problems");
    let (items, more) = lines.split_at(lines.len() - 1);
    assert!(!items.is_empty() && items.len() < total, "{}", items.len());
    assert!(more[0].starts_with("... and "), "{}", more[0]);
    assert_eq!(items.len() + more_count(&lines), total);
}

#[test]
fn capped_dead_code_ends_with_an_accurate_and_n_more_line() {
    let p = dead_files_project();
    let text = p.report();
    let total = p.agent.dead_code(None).len();
    let lines = section(&text, "## Dead code");
    assert!(lines.len() - 1 < total);
    assert_eq!(lines.len() - 1 + more_count(&lines), total);
}

#[test]
fn no_item_line_is_cut_mid_line() {
    let p = dead_files_project();
    let text = p.report();
    // every dead file problem ends with the same fix text, so a cut line shows
    for l in section(&text, "## Problems") {
        assert!(
            l.starts_with("... and ") || l.ends_with("fix: remove"),
            "cut line: {l}"
        );
    }
    for l in section(&text, "## Dead code") {
        assert!(l.starts_with("... and ") || l.contains(".py:"), "cut: {l}");
    }
}

#[test]
fn thousands_of_entry_points_are_capped_too() {
    let p = entry_points_project();
    let text = p.report();
    assert!(text.len() <= MAP_REPORT_MAX_CHARS, "{}", text.len());
    let total = p.agent.entry_points(None).len();
    assert!(total >= FILES, "{total}");
    assert_eq!(summary_count(&text, "entry points"), total);
    let lines = section(&text, "## Entry points");
    assert!(lines.len() - 1 < total);
    assert_eq!(lines.len() - 1 + more_count(&lines), total);
    assert!(text.ends_with('\n'));
}

#[test]
fn a_small_project_is_not_capped_and_has_no_more_line() {
    let p = RepProj::new(&report::mixed_fixture());
    let text = p.report();
    assert!(!text.is_empty());
    assert!(!text.lines().any(|l| l.starts_with("... and ")), "{text}");
}
