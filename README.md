# Cortex

A native, incremental **code-intelligence engine** with two equal front-ends —
a human editor and an AI agent — driving **one shared semantic graph**.

The bet: most of an IDE's value is a semantic model of code (resolution,
analysis, navigation, refactoring). Build that once, expose it identically to a
person and to an LLM, and neither is a second-class citizen. See
[VISION.md](VISION.md) for the thesis and [ROADMAP.md](ROADMAP.md) for what's
next.

## What it does today

- **Languages** (lazy-activated, one registry entry each): Rust, Python,
  TypeScript, Go, JavaScript, Java, C, C++, Ruby, Kotlin.
- **Resolution**: lexical scope + shadowing, typed symbols, language isolation,
  import-gated and module-aware cross-file resolution.
- **Analysis** (live, on every keystroke): unresolved-reference, unused
  definition, unused import — each with a quick-fix (create / remove).
- **Navigation**: go-to-definition, find-usages, call hierarchy, type hierarchy,
  dependency graph, project overview.
- **Whole-program loading**: point it at a project root and it indexes every
  source file (skipping build/vendor/vcs dirs), so navigation and resolution see
  the complete program, not just hand-opened files.
- **Refactoring**: scope-aware rename (updates imports too), extract-function,
  inline-variable.
- **Editing**: a live GPUI window — incremental per keystroke, selection,
  click-to-line, undo/redo, Alt+Enter quick-fix, Alt+M extract.
- **AI surface**: all of the above over an MCP server.

The incremental engine is proven **O(edit)** by a differential test (400 random
edits, byte-identical to a full reparse) and a latency benchmark (~1.2 ms per
keystroke on a 168 KB file).

## Layout

| Crate          | What it is                                                          |
| -------------- | ------------------------------------------------------------------- |
| `cortex-core`  | The engine: VFS, incremental parse, resolution, analysis, refactors |
| `cortex-spike` | Latency benchmark + a demo of the graph                             |
| `cortex-ui`    | The native GPUI editor                                              |
| `cortex-agent` | The AI-native API over the engine                                   |
| `cortex-mcp`   | An MCP server exposing the API as tools                             |

## Build & test

```sh
cargo build
cargo test          # 28 tests
cargo run --release -p cortex-spike   # demo + latency benchmark
```

## Run the editor

`cortex-ui` uses GPUI, which compiles Metal shaders on macOS — install the
toolchain once with `xcodebuild -downloadComponent MetalToolchain`, then:

```sh
cargo run -p cortex-ui
```

Type to edit; the structure panel and problems bar update live. Arrows +
Shift-select, Cmd/Ctrl+Z undo, Alt+Enter quick-fix, Alt+M extract.

## Drive it as an AI (MCP)

`cortex-mcp` speaks MCP over stdio. Register it (a `.mcp.json` at the repo root
is included for project scope), then an agent can call `open_file`, `context`,
`find_usages`, `callers`/`callees`, `subtypes`/`supertypes`, `dependencies`,
`overview`, `diagnostics`, `rename`, `extract`, `inline`, `apply_quick_fix`, and
`load_project` (index a whole directory tree at once).

```sh
cargo build --release -p cortex-mcp   # binary at target/release/cortex-mcp
```

## Status

A working spike, not a product. Honest limits (types, full path-aware imports,
Salsa) are documented in [ROADMAP.md](ROADMAP.md).
