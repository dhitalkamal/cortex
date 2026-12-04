use cortex_bench::report::{regressions, Pool, RepoReport, Report};
use cortex_bench::score::Summary;

fn repo(name: &str, dp: f64, dr: f64, up: f64, ur: f64) -> RepoReport {
    RepoReport {
        name: name.into(),
        sha: "s".into(),
        seed: 1,
        pool: Pool::default(),
        summary: Summary {
            def_precision: Some(dp),
            def_recall: Some(dr),
            usage_precision: Some(up),
            usage_recall: Some(ur),
            ..Summary::default()
        },
        results: vec![],
    }
}

fn report(repos: Vec<RepoReport>) -> Report {
    Report {
        cortex_commit: "c".into(),
        oracle: "ra".into(),
        repos,
    }
}

#[test]
fn no_regression_within_tolerance() {
    let base = report(vec![repo("rg", 0.9, 0.8, 0.9, 0.7)]);
    let cur = report(vec![repo("rg", 0.89, 0.81, 0.9, 0.7)]);
    assert!(regressions(&base, &cur, 0.02).is_empty());
}

#[test]
fn a_drop_past_tolerance_is_named() {
    let base = report(vec![repo("rg", 0.9, 0.8, 0.9, 0.7)]);
    let cur = report(vec![repo("rg", 0.9, 0.7, 0.9, 0.7)]);
    let r = regressions(&base, &cur, 0.02);
    assert_eq!(r.len(), 1);
    assert!(r[0].contains("rg") && r[0].contains("def_recall"), "{r:?}");
}

#[test]
fn a_repo_missing_from_the_current_run_is_a_regression() {
    let base = report(vec![repo("rg", 0.9, 0.8, 0.9, 0.7)]);
    let cur = report(vec![]);
    let r = regressions(&base, &cur, 0.02);
    assert!(
        r.iter().any(|m| m.contains("rg") && m.contains("missing")),
        "{r:?}"
    );
}

#[test]
fn a_metric_that_lost_its_data_is_a_regression() {
    let base = report(vec![repo("rg", 0.9, 0.8, 0.9, 0.7)]);
    let mut cur = report(vec![repo("rg", 0.9, 0.8, 0.9, 0.7)]);
    cur.repos[0].summary.usage_recall = None;
    let r = regressions(&base, &cur, 0.02);
    assert!(r.iter().any(|m| m.contains("usage_recall")), "{r:?}");
}

#[test]
fn report_round_trips_through_json() {
    let r = report(vec![repo("rg", 0.9, 0.8, 0.9, 0.7)]);
    let back: Report = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
    assert_eq!(back.repos[0].summary.def_recall, Some(0.8));
}

fn site_result(def: Option<cortex_bench::model::DefOutcome>) -> cortex_bench::model::SiteResult {
    use cortex_bench::model::{Pos, Role, Site, SiteResult};
    SiteResult {
        site: Site {
            pos: Pos {
                path: "a.rs".into(),
                line: 1,
                col: 1,
            },
            byte: 0,
            name: "x".into(),
            role: Role::Ref,
            in_macro: false,
        },
        def,
        usages: None,
        cortex: vec![],
        oracle: vec![],
        excluded: None,
    }
}

#[test]
fn json_puts_each_result_on_its_own_line_and_round_trips() {
    use cortex_bench::model::DefOutcome;
    use cortex_bench::report::to_json;
    let mut r = report(vec![repo("rg", 0.9, 0.8, 0.9, 0.7)]);
    r.repos[0].results = vec![
        site_result(Some(DefOutcome::Wrong)),
        site_result(Some(DefOutcome::Missed)),
    ];
    let text = to_json(&r);
    let lines: Vec<&str> = text.lines().filter(|l| l.contains("\"site\"")).collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(lines[0].contains("Wrong") && lines[1].contains("Missed"));
    let back: Report = serde_json::from_str(&text).unwrap();
    assert_eq!(back.repos[0].results.len(), 2);
    assert_eq!(back.repos[0].summary.def_recall, Some(0.8));
}

#[test]
fn only_disagreements_are_kept() {
    use cortex_bench::model::{DefOutcome, Exclusion, UsageCounts};
    use cortex_bench::report::disagreements;
    let mut excluded = site_result(Some(DefOutcome::Wrong));
    excluded.excluded = Some(Exclusion::Cfg);
    let mut clean_usage = site_result(None);
    clean_usage.usages = Some(UsageCounts {
        tp: 3,
        fp: 0,
        fn_: 0,
    });
    let mut bad_usage = site_result(None);
    bad_usage.usages = Some(UsageCounts {
        tp: 3,
        fp: 0,
        fn_: 1,
    });
    let kept = disagreements(vec![
        site_result(Some(DefOutcome::Agree)),
        site_result(Some(DefOutcome::External)),
        site_result(Some(DefOutcome::Import)),
        site_result(Some(DefOutcome::BothEmpty)),
        site_result(Some(DefOutcome::Missed)),
        excluded,
        clean_usage,
        bad_usage,
    ]);
    assert_eq!(kept.len(), 2);
    assert_eq!(kept[0].def, Some(DefOutcome::Missed));
    assert_eq!(kept[1].usages.unwrap().fn_, 1);
}
