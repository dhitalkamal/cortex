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
`overview`, `diagnostics`, `rename`, `extract`, `inline`, `apply_quick_fix`, and
`load_project` (index a whole directory tree at once). The name-based tools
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

Or take a prebuilt binary from a release (Linux x86_64, macOS arm64). The repo
is private, so the download needs access to it:

```sh
gh release download v0.1.0 -R dhitalkamal/cortex -p '*aarch64-apple-darwin.tar.gz'
tar -xzf cortex-mcp-v0.1.0-aarch64-apple-darwin.tar.gz
install cortex-mcp-v0.1.0-aarch64-apple-darwin/cortex-mcp ~/.local/bin/
```

Releases are built by `.github/workflows/release.yml` when a `v*` tag is
pushed; it refuses a tag that does not match the workspace version
(`scripts/release-check.sh`) and leaves the release as a draft to publish by
hand.

The bundled `.mcp.json` runs `cortex-mcp` from PATH, so it works on any machine
after the `cargo install` above.

## Status

A working spike, not a product. Honest limits (types, full path-aware imports,
Salsa) are documented in [ROADMAP.md](ROADMAP.md).

The native GPUI editor (`cortex-ui`) was removed on 2026-10-28 to keep the
engine light for agent use: it pulled in about 640 of the 687 locked packages,
needed the macOS Metal toolchain, and depended on an unpinned git checkout of
zed. It is in git history if a human editor front-end comes back.
