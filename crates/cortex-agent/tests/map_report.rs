// MAP_REPORT.md text: fixed section order, content taken from entry points,
// problems and dead code, root-relative paths, "none" for empty sections.
#[path = "common/report.rs"]
mod report;

use report::{mixed_fixture, section, summary_count, RepProj, HEADINGS};

fn rel(p: &RepProj, s: &str) -> String {
    s.replace(&format!("{}/", p.root_str()), "")
}

#[test]
fn sections_appear_once_in_the_fixed_order() {
    let p = RepProj::new(&mixed_fixture());
    let text = p.report();
    let found: Vec<&str> = text
        .lines()
        .filter(|l| l.starts_with('#') && HEADINGS.contains(l))
        .collect();
    assert_eq!(found, HEADINGS.to_vec(), "{text}");
    assert!(text.starts_with("# Map report\n"), "{text}");
    assert!(text.ends_with('\n'), "{text}");
}

#[test]
fn summary_counts_match_the_agent_queries() {
    let p = RepProj::new(&mixed_fixture());
    let text = p.report();
    let problems = p.agent.problems(None);
    let dead = p.agent.dead_code(None);
    let of = |k: &str| problems.iter().filter(|f| f.kind == k).count();
    let dead_files = dead.iter().filter(|d| d.kind == "file").count();
    assert!(of("cycle") >= 1 && of("hot_spot") >= 1 && dead_files >= 1);
    assert_eq!(summary_count(&text, "files"), 7);
    assert_eq!(
        summary_count(&text, "entry points"),
        p.agent.entry_points(None).len()
    );
    assert_eq!(summary_count(&text, "problems"), problems.len());
    assert_eq!(summary_count(&text, "dead files"), dead_files);
    let exact_defs = dead
        .iter()
        .filter(|d| d.kind == "def" && d.confidence == "exact")
        .count();
    assert_eq!(summary_count(&text, "dead defs"), exact_defs);
    assert_eq!(summary_count(&text, "hot spots"), of("hot_spot"));
    assert_eq!(summary_count(&text, "cycles"), of("cycle"));
}

#[test]
fn entry_points_section_lists_each_entry_with_path_line_and_name() {
    let p = RepProj::new(&mixed_fixture());
    let eps = p.agent.entry_points(None);
    assert!(!eps.is_empty());
    let text = p.report();
    let lines = section(&text, "## Entry points");
    assert_eq!(lines.len(), eps.len(), "{lines:?}");
    for e in &eps {
        let at = format!("{}:{}", rel(&p, &e.path), e.line);
        assert!(
            lines.iter().any(|l| l.contains(&at) && l.contains(&e.name)),
            "no line for {at} {}: {lines:?}",
            e.name
        );
    }
}

#[test]
fn problems_section_has_one_line_per_problem_with_kind_location_message_and_fix() {
    let p = RepProj::new(&mixed_fixture());
    let problems = p.agent.problems(None);
    let text = p.report();
    let lines = section(&text, "## Problems");
    assert_eq!(lines.len(), problems.len(), "{lines:?}");
    for f in &problems {
        let at = format!("{}:{}", rel(&p, &f.path), f.line);
        let msg = rel(&p, &f.message);
        let fix = format!("fix: {}", rel(&p, &f.fix));
        assert!(
            lines.iter().any(|l| l.contains(f.kind)
                && l.contains(&at)
                && l.contains(&msg)
                && l.contains(&fix)),
            "no line for {} {at}: {lines:?}",
            f.kind
        );
    }
}

#[test]
fn dead_code_section_lists_dead_files_and_defs() {
    let p = RepProj::new(&mixed_fixture());
    let dead = p.agent.dead_code(None);
    assert!(dead.iter().any(|d| d.path.ends_with("lonely.ts")));
    let text = p.report();
    let lines = section(&text, "## Dead code");
    let exact: Vec<_> = dead.iter().filter(|d| d.confidence == "exact").collect();
    let possible = dead.len() - exact.len();
    assert!(possible >= 1, "fixture needs a possible finding");
    assert_eq!(lines.len(), exact.len() + 1, "{lines:?}");
    assert_eq!(
        lines.last().copied(),
        Some(format!("{possible} possible not shown").as_str()),
        "{lines:?}"
    );
    for d in exact {
        let at = format!("{}:{}", rel(&p, &d.path), d.line);
        assert!(
            lines.iter().any(|l| l.contains(&at) && l.contains(d.kind)),
            "no line for {at}: {lines:?}"
        );
    }
}

#[test]
fn hot_spots_and_cycles_sections_name_their_files() {
    let p = RepProj::new(&mixed_fixture());
    let text = p.report();
    let hot = section(&text, "## Hot spots");
    assert_eq!(hot.len(), 1, "{hot:?}");
    assert!(hot[0].contains("hub.ts"), "{}", hot[0]);
    let cycles = section(&text, "## Cycles");
    assert_eq!(cycles.len(), 1, "{cycles:?}");
    assert!(
        cycles[0].contains("a.ts") && cycles[0].contains("b.ts"),
        "{}",
        cycles[0]
    );
}

#[test]
fn paths_are_root_relative_and_the_root_never_appears() {
    let p = RepProj::new(&mixed_fixture());
    let text = p.report();
    assert!(text.contains("lonely.ts:1"), "{text}");
    assert!(
        !text.contains(p.root_str()),
        "absolute root leaked:\n{text}"
    );
    let base = p.root.file_name().unwrap().to_str().unwrap();
    assert!(!text.contains(base), "root dir name leaked:\n{text}");
}

#[test]
fn a_clean_project_says_none_in_every_empty_section() {
    // a lone main: one entry point, no problems, no dead code
    let p = RepProj::new(&report::owned(&[
        ("Cargo.toml", "[package]\nname = \"pk\"\n"),
        ("src/main.rs", "fn main() {}\n"),
    ]));
    let text = p.report();
    for h in ["## Problems", "## Dead code", "## Hot spots", "## Cycles"] {
        assert_eq!(section(&text, h), vec!["none"], "{h}:\n{text}");
    }
    assert_ne!(section(&text, "## Entry points"), vec!["none"], "{text}");
    assert_eq!(summary_count(&text, "problems"), 0);
    assert_eq!(summary_count(&text, "cycles"), 0);
}

#[test]
fn an_empty_project_reports_all_sections_none_and_zero_counts() {
    let p = RepProj::new(&[]);
    let text = p.report();
    let found: Vec<&str> = text.lines().filter(|l| HEADINGS.contains(l)).collect();
    assert_eq!(found, HEADINGS.to_vec(), "{text}");
    for h in &HEADINGS[2..] {
        assert_eq!(section(&text, h), vec!["none"], "{h}:\n{text}");
    }
    for label in [
        "files",
        "entry points",
        "problems",
        "dead files",
        "dead defs",
        "hot spots",
        "cycles",
    ] {
        assert_eq!(summary_count(&text, label), 0, "{label}");
    }
}
