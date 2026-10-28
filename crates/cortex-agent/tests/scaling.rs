// scaling checks: operations over the whole program must grow roughly linearly
// with project size, not quadratically or worse.
mod common;

use std::time::{Duration, Instant};

// best of 3 timings of overview() on a freshly loaded n-file project.
fn best_overview_time(files: usize) -> Duration {
    let (agent, _project) = common::load_generated(files, "overview");
    (0..3)
        .map(|_| {
            let start = Instant::now();
            let report = agent.overview();
            let took = start.elapsed();
            std::hint::black_box(report);
            took
        })
        .min()
        .unwrap()
}

#[test]
fn overview_time_grows_linearly_with_file_count() {
    let n = 40;
    // floor keeps a tiny post-fix base time from making the ratio pure noise.
    let floor = Duration::from_millis(5);

    let small = best_overview_time(n);
    let large = best_overview_time(4 * n);
    let ratio = large.as_secs_f64() / small.max(floor).as_secs_f64();
    eprintln!(
        "overview: n={n} {small:?}, 4n={} {large:?}, ratio={ratio:.1}",
        4 * n
    );

    // linear is ~4x, quadratic 16x, cubic 64x; 10x leaves room for noise.
    assert!(
        ratio < 10.0,
        "overview grew {ratio:.1}x for 4x files (small {small:?}, large {large:?})"
    );
    // absolute cap so a regression shows up even if the base were also slow.
    assert!(
        large < Duration::from_secs(2),
        "overview at {} files took {large:?}",
        4 * n
    );
}

// best of 3 timings of outline() on a freshly loaded n-file project.
fn best_outline_time(files: usize) -> Duration {
    let (agent, _project) = common::load_generated(files, "outline");
    (0..3)
        .map(|_| {
            let start = Instant::now();
            let report = agent.outline();
            let took = start.elapsed();
            std::hint::black_box(report);
            took
        })
        .min()
        .unwrap()
}

#[test]
fn outline_time_grows_linearly_with_file_count() {
    let n = 80;
    // floor keeps a tiny post-fix base time from making the ratio pure noise.
    let floor = Duration::from_millis(5);

    let small = best_outline_time(n);
    let large = best_outline_time(4 * n);
    let ratio = large.as_secs_f64() / small.max(floor).as_secs_f64();
    eprintln!(
        "outline: n={n} {small:?}, 4n={} {large:?}, ratio={ratio:.1}",
        4 * n
    );

    // linear is ~4x, quadratic 16x; 10x leaves room for noise.
    assert!(
        ratio < 10.0,
        "outline grew {ratio:.1}x for 4x files (small {small:?}, large {large:?})"
    );
    // absolute cap so a regression shows up even if the base were also slow.
    assert!(
        large < Duration::from_millis(500),
        "outline at {} files took {large:?}",
        4 * n
    );
}

#[test]
fn outline_usage_counts_are_correct_on_a_tiny_project() {
    // overwrite two generated files with a known shape: helper is called twice
    // from m1.rs, never from m0.rs; caller is never called.
    let project = common::generate_project(2, "outline_counts");
    let src = project.root.join("src");
    std::fs::write(
        src.join("m0.rs"),
        "pub fn helper(x: i32) -> i32 {\n    x + 1\n}\n",
    )
    .unwrap();
    std::fs::write(
        src.join("m1.rs"),
        "use crate::m0::helper;\n\npub fn caller(x: i32) -> i32 {\n    helper(x) + helper(x + 1)\n}\n",
    )
    .unwrap();

    let mut agent = cortex_agent::Agent::new();
    assert_eq!(agent.load_project(project.root.to_str().unwrap()), 2);

    let mut counts: Vec<(String, usize)> = agent
        .outline()
        .into_iter()
        .filter(|d| d.name == "helper" || d.name == "caller")
        .map(|d| (d.name, d.usage_count))
        .collect();
    counts.sort();
    assert_eq!(
        counts,
        vec![("caller".to_string(), 0), ("helper".to_string(), 2)]
    );
}
