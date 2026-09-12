use std::time::{Duration, Instant};

use cortex_core::{Engine, Intent};

const FUNCS: usize = 4000;
const ITERS: usize = 400;

fn big_source() -> String {
    let mut s = String::with_capacity(FUNCS * 48);
    for i in 0..FUNCS {
        // Each function calls the previous one, so there is a real cross-file
        // -sized reference graph to re-extract on every edit.
        s.push_str(&format!(
            "fn f{i}(x: i32) -> i32 {{ f{prev}(x) + {i} }}\n",
            prev = i.saturating_sub(1)
        ));
    }
    s
}

fn percentile(sorted: &[u128], p: f64) -> u128 {
    if sorted.is_empty() {
        return 0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx]
}

fn report(label: &str, mut micros: Vec<u128>) {
    micros.sort_unstable();
    let sum: u128 = micros.iter().sum();
    let mean = sum as f64 / micros.len() as f64;
    println!(
        "  {label:<20} p50 {:>6.2}ms  p99 {:>6.2}ms  mean {:>6.2}ms",
        percentile(&micros, 0.50) as f64 / 1000.0,
        percentile(&micros, 0.99) as f64 / 1000.0,
        mean / 1000.0,
    );
}

/// Measure the cost of keeping the semantic graph consistent under a stream of
/// edits — the pillar-#1 latency claim.
pub fn run() {
    let src = big_source();
    println!(
        "=== Latency benchmark ({} functions, {} KB, {} edits) ===",
        FUNCS,
        src.len() / 1024,
        ITERS * 2
    );

    let mut engine = Engine::new();
    let t0 = Instant::now();
    let file = engine.open("big.rs", &src);
    let cold: Duration = t0.elapsed();
    println!(
        "  cold open (full parse + index): {:.2}ms, {} symbols",
        cold.as_secs_f64() * 1000.0,
        engine.graph().symbol_count()
    );

    // Edit inside a function body in the middle of the file — the realistic
    // per-keystroke case, and the one incremental extraction must handle.
    let anchor = src.find("fn f2000(").expect("mid function present");
    let off = src[anchor..].find("{ ").expect("function brace") + anchor + 2;
    let marker = "1 + ";

    let mut parse = Vec::with_capacity(ITERS * 2);
    let mut diff = Vec::with_capacity(ITERS * 2);
    let mut extract = Vec::with_capacity(ITERS * 2);
    let mut shift = Vec::with_capacity(ITERS * 2);
    let mut total = Vec::with_capacity(ITERS * 2);

    let mut record = |r: cortex_core::IntentResult| {
        parse.push(r.parse.as_micros());
        diff.push(r.diff.as_micros());
        extract.push(r.extract.as_micros());
        shift.push(r.shift.as_micros());
        total.push(r.total().as_micros());
    };

    for _ in 0..ITERS {
        record(engine.apply(Intent::Edit {
            file,
            start: off,
            old_end: off,
            text: marker.to_string(),
        }));
        record(engine.apply(Intent::Edit {
            file,
            start: off,
            old_end: off + marker.len(),
            text: String::new(),
        }));
    }

    println!("  incremental edit latency (graph kept consistent):");
    report("reparse", parse);
    report("changed_ranges", diff);
    report("re-extract", extract);
    report("shift+rebuild", shift);
    report("total", total);
}
