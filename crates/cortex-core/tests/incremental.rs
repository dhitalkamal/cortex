use cortex_core::{Engine, Intent};

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 33
    }
    fn below(&mut self, n: usize) -> usize {
        if n == 0 {
            0
        } else {
            (self.next() as usize) % n
        }
    }
}

const FUZZ_SRC: &str = "fn alpha() -> i32 { beta() + 1 }\n\
fn beta() -> i32 { gamma() }\n\
fn gamma() -> i32 { 0 }\n\
fn delta() -> i32 { alpha() + beta() }\n";

const INSERTS: [&str; 8] = ["x", " ", "fn q() {}\n", "()", "// c\n", "beta", "0", ";"];

/// The core guarantee of the O(edit) engine: applying edits incrementally must
/// yield exactly the graph a full re-parse of the final text would. Stress it
/// with a deterministic stream of insertions and deletions (ASCII only, so
/// every byte offset is a char boundary), comparing against ground truth.
#[test]
fn incremental_matches_full_reparse() {
    let mut text = String::from(FUZZ_SRC);
    let mut engine = Engine::new();
    let file = engine.open("f.rs", &text);
    let mut rng = Rng(0x0BADC0DE_CAFEF00D);

    for step in 0..400 {
        let len = text.len();
        let start = rng.below(len + 1);
        if len > 24 && rng.below(3) == 0 {
            let del = rng.below((len - start).min(6) + 1);
            let old_end = start + del;
            text.replace_range(start..old_end, "");
            engine.apply(Intent::Edit {
                file,
                start,
                old_end,
                text: String::new(),
            });
        } else {
            let ins = INSERTS[rng.below(INSERTS.len())];
            text.insert_str(start, ins);
            engine.apply(Intent::Edit {
                file,
                start,
                old_end: start,
                text: ins.to_string(),
            });
        }

        if step % 5 == 0 {
            let mut fresh = Engine::new();
            fresh.open("f.rs", &text);
            assert_eq!(
                engine.graph().definitions(),
                fresh.graph().definitions(),
                "definitions diverged at step {step}\n--- text ---\n{text}"
            );
            assert_eq!(
                engine.graph().references(),
                fresh.graph().references(),
                "references diverged at step {step}\n--- text ---\n{text}"
            );
        }
    }
}
