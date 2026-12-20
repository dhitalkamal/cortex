# Cortex

A native, incremental **code-intelligence engine** for AI agents: **one shared
semantic graph** of your code, served over MCP.

The bet: most of an IDE's value is a semantic model of code (resolution,
analysis, navigation, refactoring). Build that once and hand it to an LLM, so an
agent gets exact answers about code instead of grepping text. See
[VISION.md](VISION.md) for the thesis and [ROADMAP.md](ROADMAP.md) for what's
next.

## What it does today

- **Languages** (lazy-activated, one registry entry each): Rust, Python,
  TypeScript (ts, tsx), JavaScript (js, jsx), Go. Java, C, C++, Ruby and
  Kotlin grammars are present but switched off: nothing links names across
  their files yet, so `load_project` skips them and `open_file` refuses them
  rather than report false errors and empty navigation.
- **Resolution**: lexical scope + shadowing, typed symbols, language isolation,
  import-gated and module-aware cross-file resolution.
- **Analysis** (live, on every keystroke): unresolved-reference, unused
  definition, unused import — each with a quick-fix (create / remove).
- **Navigation**: go-to-definition, find-usages (call sites plus the import
  lines that bring a symbol in), call hierarchy, type hierarchy,
  dependency graph, project overview.
- **Whole-program loading**: point it at a project root and it indexes every
  source file (skipping build/vendor/vcs dirs), so navigation and resolution see
  the complete program, not just hand-opened files.
- **Refactoring**: scope-aware rename (updates imports too), extract-function,
  inline-variable.
- **Code graph**: the whole project as one graph of files and definitions,
  with `calls`, `contains`, `imports`, `inherits` and `references` edges. Each
  edge has a confidence (exact, or possible for a name-only match) and the
  file:line that proves it. On top of it: forward call trees (`flow`), a
  one-card briefing on any node (`explain`), the shortest chain between two
  nodes (`path`), the blast radius of a change (`affected`), a report of entry
  points, dead code, hot spots and import cycles (`map_report`), and a 3D map
  of the project that opens offline (`map_page`). Possible edges are left out
  unless asked for. See [Code graph](#code-graph).
- **HTTP links**: matches frontend http calls (fetch, axios, requests, ...)
  to the backend routes that serve them (express, next, flask, ...), within
  one project or across two loaded projects (`http_links`).
- **AI surface**: all of the above over an MCP server.

The incremental engine is proven **O(edit)** by a differential test (400 random
edits, byte-identical to a full reparse) and a latency benchmark (~1.2 ms per
keystroke on a 168 KB file).

## Layout

| Crate          | What it is                                                          |
| -------------- | ------------------------------------------------------------------- |
| `cortex-core`  | The engine: VFS, incremental parse, resolution, analysis, refactors |
| `cortex-spike` | Latency benchmark + a demo of the graph                             |
| `cortex-agent` | The AI-native API over the engine                                   |
| `cortex-mcp`   | An MCP server exposing the API as tools                             |
| `cortex-bench` | Accuracy harness: goto-definition and find-usages vs rust-analyzer  |

## Build & test

```sh
cargo build
cargo test --workspace
cargo run --release -p cortex-spike   # demo + latency benchmark
cargo run --release -p cortex-bench -- run --out /tmp/now.json   # accuracy
cargo run --release -p cortex-bench -- compare crates/cortex-bench/baseline.json /tmp/now.json
```

## Drive it as an AI (MCP)

`cortex-mcp` speaks MCP over stdio. Register it (a `.mcp.json` at the repo root
is included for project scope), then an agent can call `open_file`, `context`,
`find_usages`, `callers`/`callees`, `subtypes`/`supertypes`, `dependencies`,
`overview`, `diagnostics`, `rename`, `extract`, `inline`, `apply_quick_fix`, the
graph tools (`map_export`, `map_report`, `map_page`, `flow`, `explain`, `path`,
`affected`, `http_links`), and `load_project` (index a whole directory tree at
once). The name-based tools
(`goto_definition`, `find_usages`, `context`, `rename`) accept a `symbol` that is
only used in `path`, not defined there; an optional `line` picks one use.
A relative `path` is read against the `load_project` root, the same base the
tools print paths relative to, so output can be passed straight back in.

The refactor tools (`rename`, `extract`, `inline`, `apply_quick_fix`) change
cortex's in-memory copy only; their results say `"on_disk": false`. Review a
file with `source`, then write it with `save`. `save` takes one `path`, writes
only inside the loaded project, and refuses (with the reason) a file that has
no unsaved edits or that changed on disk since cortex read it, so it never
overwrites someone else's change.

```sh
cargo build --release -p cortex-mcp   # binary at target/release/cortex-mcp
cargo install --path crates/cortex-mcp --locked   # puts cortex-mcp on PATH
```

Or take a prebuilt binary from a release (Linux x86_64, macOS arm64). Download
it from the [Releases page](https://github.com/dhitalkamal/cortex/releases), or
with the `gh` CLI:

```sh
gh release download v0.3.0 -R dhitalkamal/cortex -p '*aarch64-apple-darwin.tar.gz'
tar -xzf cortex-mcp-v0.3.0-aarch64-apple-darwin.tar.gz
install cortex-mcp-v0.3.0-aarch64-apple-darwin/cortex-mcp ~/.local/bin/
```

Releases are built by `.github/workflows/release.yml` when a `v*` tag is
pushed; it refuses a tag that does not match the workspace version
(`scripts/release-check.sh`) and leaves the release as a draft to publish by
hand.

The bundled `.mcp.json` runs `cortex-mcp` from PATH, so it works on any machine
after the `cargo install` above.

## Code graph

`map_export` writes MAP.json to the cache dir: nodes (files and definitions,
with ids like `path#name@line`) and edges (`from`, `to`, `kind`,
`confidence`, and the `path`, `line`, `column` of the use). It is one json
line, meant for jq or a script, and the same project gives byte-identical
output on every run.

Confidence is `exact` when cortex resolved the use (an import, a typed
receiver, a lexical scope) and `possible` when it only matched a member name,
the same uses find_usages marks `[maybe]`. A member use that matches more
than 3 definitions by name gives no possible edges, and with no exact edge
either it is listed under `ambiguous`. `map_export`, `flow`, `explain`,
`path` and `affected` leave possible edges out unless `include_possible` is
true.

`flow`, `explain`, `path` and `affected` take a node as `path` plus
`symbol` (and `line` when the name is defined twice), or as an `id`. With
`path` alone the node is the file itself.

`map_report` calls a top-level function, type or constant dead when no chain
of exact uses from an entry point reaches it. It lists those that nothing
refers to, and counts the ones something still refers to (other dead code, an
import, a name-only use) as "N possible not shown". Public API (a lib
crate's items, Go exports, package exports) counts as an entry point, so a
library shows little dead code.

What changed and what is known not to work yet is in
[CHANGELOG.md](CHANGELOG.md).

## Status

0.3.0 sharpens TypeScript alias and Rust receiver resolution and speeds up map_report; 0.2.0 added the code graph; 0.1.0 was the first release.

Cortex is built for AI agents driving it over MCP, and it is early: tool names and output formats may still change before 1.0.

What is measured, and what is not:

- Rust go-to-definition and find-usages are scored against rust-analyzer on six
  pinned open-source repos (`cortex-bench`, numbers in
  `crates/cortex-bench/baseline.json`).
- Python, TypeScript, JavaScript and Go have no oracle comparison yet. They
  were checked by a consistency tour over open-source repos (go-to-definition
  lands on the definition, callers and callees agree, a rename leaves nothing
  dangling), which found and fixed the bugs listed in the git history, but
  there are no accuracy numbers for them.
- Tested on macOS and Linux. Windows is untested.

Type inference is shallow on purpose; uses it cannot type are reported as
`[maybe]` instead of guessed. Honest limits and next steps are in
[ROADMAP.md](ROADMAP.md).

The native GPUI editor (`cortex-ui`) was removed on 2026-10-28 to keep the
engine light for agent use: it pulled in about 640 of the 687 locked packages,
needed the macOS Metal toolchain, and depended on an unpinned git checkout of
zed. It is in git history if a human editor front-end comes back.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option.
