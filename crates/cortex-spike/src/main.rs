//! Cortex spike: demonstrates the cross-file semantic graph and intent-based
//! edits, then benchmarks incremental edit latency (pillar #1).

mod bench;
mod demo;

fn main() {
    demo::run();
    println!();
    bench::run();
}
