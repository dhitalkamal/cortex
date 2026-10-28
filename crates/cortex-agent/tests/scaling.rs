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
