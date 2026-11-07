# cortex-bench

Measures how often cortex agrees with rust-analyzer on goto-definition and
find-usages, on pinned public repos. Dev tool only, never published.

## Run

```sh
cargo run --release -p cortex-bench -- run --out /tmp/now.json
cargo run --release -p cortex-bench -- compare crates/cortex-bench/baseline.json /tmp/now.json
```

`run` options: `--repo NAME` (repeatable), `--defs N` (default 300),
`--usages N` (default 100), `--seed S` (default 1). `compare` exits 1 when any
metric drops more than `--tol` (default 0.02) below the baseline. A PR that
improves accuracy should commit a refreshed `baseline.json`.

Needs `git` and `rust-analyzer` on PATH (`rustup component add rust-analyzer`).
Checkouts are cached in `~/.cache/cortex-bench` (override with
`CORTEX_BENCH_CACHE`). The repos and their pinned commits are in `repos.json`:
ripgrep, axum and fd, which most fixes were tuned on, plus bat, tower and
just, added later as a held-out check that those fixes generalize. A full run
of all six takes about 70 seconds on an M-series laptop; `--repo` narrows it.

## Safety

The benchmark repos are third-party code. Nothing in them is built or run:
rust-analyzer starts with build scripts, proc macros and flycheck off, git
fetches use `core.hooksPath=/dev/null`, and checkouts are only read.

## How sites are picked

Every identifier in every file cortex indexed is a candidate, read from
tree-sitter, never from cortex, so positions cortex cannot see still count as
misses. A seeded sample is drawn: reference sites score goto-definition,
declaration sites score find-usages. Each site is ranked by a seeded hash of
its own path and byte, so a change to the candidate pool (a site
reclassified, a file edited) moves only the sites it touches and before/after
runs stay comparable. Every binding a pattern introduces (`let (a, b)`,
`Some(x)`, match arms, `for`, closures) is a declaration; a capitalized name
in a pattern is a const or variant, so a reference.

## What is scored

goto-definition outcomes, matched by (path, line):

- agree: every line cortex names is one the oracle names too (the oracle
  may name more, e.g. cfg twins)
- pooled: cortex names an oracle line but also lines the oracle lacks, such
  as a same-named type's member next to the real one. Goto on `Self` is
  exempt: it answers the impl header and the self type's declaration by
  design, so that pair scores as agree
- wrong: both answered, no overlap; also cortex answering in-repo when the
  real target is outside the repo
- missed: oracle found an in-repo target, cortex returned nothing
- extra: cortex answered, oracle found nothing
- external: oracle points outside the repo (std, dependencies), cortex is
  silent by design; not scored
- import: oracle points outside the repo and cortex stopped at the in-repo
  `use` that names the item, the right answer for a repo-only index; not scored

precision = agree / (agree + pooled + wrong + extra), recall = (agree +
pooled) / (agree + pooled + wrong + missed): a pooled answer found the
target but also offers a wrong one. find-usages compares the sets of (path, line) both tools report;
cortex "maybe" usages are left out. rust-analyzer can leave a use out of its
references while its own goto knows the link (axum's async trait-impl
parameters), so a cortex usage the references miss is still counted as true
when rust-analyzer's goto-definition, asked at that use, lands on the
declaration.

## What is not scored, and why

rust-analyzer is ground truth only inside its own view. Scoring outside it
would measure the oracle, not cortex. Excluded, and counted in the report:

- macro regions: macro_rules bodies, macro arguments, attributes
- code under a cfg the oracle does not enable (anything but `cfg(test)`)
- oracle-blind files: a declaration in the file does not resolve to itself,
  so the file is outside rust-analyzer's workspace or behind a cfg'd module
  (axum's examples are separate cargo projects, for instance)
- usages of members of `impl Trait for T`: calls through trait dispatch
  cannot be pinned to one impl, and the two tools answer different questions

These exclusions apply both to sampled sites and to individual answers from
either tool.

## Reproducibility

Runs are deterministic: the same commit, seed and rust-analyzer version give a
byte-identical report. Scores are only comparable under the same
rust-analyzer version, which the report records.
