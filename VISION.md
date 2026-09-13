# Cortex

A code-intelligence engine for a world where **both humans and AI write code**.

Cortex is the semantic core of a native, IntelliJ-class IDE — but it inverts the
40-year-old assumption every existing engine is built on.

## The assumption everyone else makes

PSI (IntelliJ), rust-analyzer, and every LSP client assume:

> **Text is the source of truth. The semantic model is a disposable derivative,
> re-parsed from text after every edit.**

That was right when the only author was a human typing characters. It is wrong
now. When an AI is a first-class author, text-as-truth is the bottleneck: the AI
emits text, the engine parses it back into meaning, the AI reads it back as text,
guesses the structure, edits by string patches, and breaks things — because
meaning is destroyed and reconstructed through the narrow straw of text on every
turn.

## What Cortex does instead — four pillars

1. **Code-as-graph, canonical and queryable — but interactive.**
   Offline code databases (Glean, Kythe, CodeQL) prove code-as-a-queryable-graph.
   Interactive engines (rust-analyzer) prove keystroke-latency incrementalism.
   Nobody has fused them. Cortex is a live semantic graph that is _both_ the
   editor's real-time brain _and_ a queryable knowledge base.

2. **Intents, not diffs — one edit protocol for humans and AI.**
   A keystroke, a refactoring, and an AI change all become _semantic intents_
   the engine validates and applies. An AI emits intents, not text — so it
   cannot produce a syntactically broken or reference-dangling edit.

3. **First-class incompleteness and multiplicity.**
   Holes, drafts, and candidate variants are native graph concepts. The model
   stays valid and queryable while code is half-formed — the normal state in an
   AI-authored world.

4. **Provenance and trust, in the model.**
   Every node knows who authored it (human / which AI / confidence). Review and
   audit become queries.

## Two equal consumers

|        | Human                    | AI                       |
| ------ | ------------------------ | ------------------------ |
| Reads  | text projection          | compact semantic queries |
| Writes | keystrokes → intents     | intents directly         |
| Sees   | diagnostics, hierarchies | the same                 |
| Trust  | git blame, review        | native provenance        |

One engine. Two front-ends. The AI-native property falls out of the
architecture; it is not a feature bolted on.

## The honest risks (what this spike de-risks)

1. **Keystroke latency on a live cross-language graph at scale** — the core
   research risk. Glean is fast but offline; rust-analyzer is interactive but
   single-language and text-derived. `cortex-spike` measures parse + extract +
   index latency under repeated edits to tell us if pillar #1 holds.
2. **Projectional editing failed before** (JetBrains MPS) — humans hate editing
   structure. Our line: humans always edit _text_; the graph updates behind it.
   We never force structured editing on a human.
3. **Scope** — this is a multi-year north star. We ship a usable editor on a thin
   engine and deepen the graph underneath.

## Status

`cortex-spike` — an incremental Tree-sitter-backed cross-file symbol graph with
intent-based edits (including a cross-file `Rename` intent).

Pillar-#1 latency, measured. Per-keystroke edit keeping the graph consistent,
broken down by stage (p50):

| Repo size            | reparse | changed_ranges | re-extract | shift | **total** p50 / p99 |
| -------------------- | ------- | -------------- | ---------- | ----- | ------------------- |
| 168 KB (8k symbols)  | 0.64 ms | 0.53 ms        | ~0 ms      | 0.01  | **1.18 / 1.61 ms**  |
| 701 KB (32k symbols) | 3.47 ms | 2.73 ms        | ~0 ms      | 0.06  | **6.26 / 7.72 ms**  |

**Symbol re-extraction is O(edit)** — flat at ~0 ms regardless of file size — and
the offset shift is O(n) but negligible (0.06 ms at 32k). The parse streams
straight from the rope with no `String` snapshot.

**Correctness note (a bug the differential test caught):** an earlier version
computed the re-extract window by snapping the edit position alone, dropping
`changed_ranges`, on the assumption that was "self-correcting." It is not — a
single edit can restructure how _downstream_ text parses (an unbalanced brace),
producing symbols outside the edited item. `tests/engine.rs` compares 400
incremental edits against a full reparse and flagged the divergence; the fix
restores `changed_ranges` to report the true changed extent. No benchmark would
have found this — only the property test did.

**The two residual linear costs are both tree-sitter's**: incremental `parse()`
and `changed_ranges`, and both are _position-independent_ (editing the first,
middle, or last function of a 701 KB file costs the same). tree-sitter reuses
subtrees but still does work proportional to total file size; it cannot alone
deliver size-independent latency. This is the empirical case for the custom
Salsa-backed parse/query layer (the path rust-analyzer took by not depending on
tree-sitter for this).

Practically a non-issue at real file sizes: a 168 KB file costs ~1.2 ms and
typical files (<50 KB) far less — the engine reparses only the one edited file.
The linear term only bites on pathologically large single files, mitigated later
by the Salsa layer (and, cheaply, a per-file parse budget).

Also observed: editing inside a Rust block comment (`/*…*/`) is ~10× slower to
reparse — the grammar's external scanner defeats incremental reuse.

Resolution is lexically scoped and language-aware. A definition can be scoped
(a nested function is visible only within its enclosing block); a reference
resolves to the nearest enclosing scoped definition, and only otherwise to a
module-level one, preferring the reference's own file, never crossing languages.
So a nested `helper` shadows an outer `helper` for calls inside its scope. Rename
targets the symbol under a cursor and rewrites only its resolved occurrences.
Scope ranges shift with edits on the incremental path; the differential test
validates that across 400 random edits.

Cross-file resolution is import-gated: a reference resolves to a definition in
another file only if the referencing file imports that name (Rust `use`, Python
`from … import`, TS `import { … }`). Without an import and without a local
definition, the reference is unresolved — no more connecting every file's
`helper` to every other file's `helper`. Rename updates matching imports too, so
it doesn't leave a stale `use`.

Imports are path-aware (Rust). Each file carries a module path derived from its
filesystem path — `src/foo/bar.rs` → `["foo","bar"]`, `src/lib.rs`/`main.rs` →
`[]` (the crate root), a flat `a.rs` → `["a"]`, with entry files (`mod`/`lib`/
`main`/`index`/`__init__`) collapsing to their directory. An import's prefix
resolves against that tree: `crate::foo::helper` targets module `["foo"]`,
`super::helper` climbs from the current module, `self::` stays in it. A file
whose module path matches the target wins, so `use crate::foo::helper` picks
`src/foo.rs` even when three other files also define `helper`. When no open file
matches the target — a flat set of files with no crate root — resolution falls
back to the old permissive "any same-language file" rule, so structure-less
projects still resolve. The model lives in a small `module` module and now spans
three ecosystems: Rust `::` paths, Python dotted and dot-relative packages
(`from foo.bar import x`, `from .foo import x`, climbing dots against the file's
package, `__init__` folded to its directory), and TypeScript relative specifiers
(`import {x} from './foo'` / `'../a/b'`, resolved against the file's directory).
Each still matches a target module path against the open files and keeps the
permissive fallback, and resolution never crosses languages even when two share a
module path. Remaining: explicit `mod` declarations and TS `tsconfig` path
aliases (see ROADMAP.md).

On-the-fly analysis builds directly on resolution, and lives in its own
`inspect` module so inspections can grow without bloating the graph. Five so
far: an unresolved reference (a `resolve` that comes back empty) is an error; a
scoped (nested) definition with zero usages is an unused-definition warning; an
import whose name no reference in its file resolves through is an unused-import
warning; an import whose name is also defined locally is reported as shadowed
(taking precedence over "unused", so one import yields one diagnostic); and two
module-level items sharing a name and container in one file are a
duplicate-definition error (Rust-only, where it is an unambiguous compile error;
methods of the same name in different `impl`s are correctly not flagged). The
first three have quick-fixes (create / remove).
Unused is deliberately limited to scoped definitions. A top-level definition
cannot be proven unused here even with the visibility model below: the engine has
an open-world view (only the opened files), so a private top-level item with no
usages might still be used in a file not yet opened, or be an entry point. A
lexically-scoped local, by contrast, cannot be referenced from another file, so
zero usages is conclusive. Whole-program loading (below) supplies the closed
world that makes top-level unused provable, so in that mode the inspection also
flags a private, unused top-level function or type. It stays conservative: only
in whole-program mode, only private (not exported) free functions and types (not
methods, which may satisfy a trait/interface), and never an attributed item
(`#[test]`, `#[no_mangle]`) or a conventional entry point (`main`/`init`), since
those are reached by a harness the graph doesn't see. Diagnostics are derived
from the live graph, shown in the window's problems bar, and exposed to the agent
over MCP. More inspections layer on the same mechanism.

Some inspections need syntax the graph doesn't index — an unused parameter, for
instance, turns on whether a name appears anywhere in a function body, and bare
identifier uses aren't graph symbols. Those live as tree-based lints in the
engine, and `Engine::diagnostics()` is the facade the agent and editor call: the
graph's semantic set plus the syntax lints. Unused-parameter is conservative —
free functions only (a method may be bound by a trait signature) and names not
prefixed with `_` (the intentional-unused convention).

Call hierarchy: `callers(f)` are the definitions whose body contains a reference
resolving to `f`; `callees(f)` are the definitions the references inside `f`'s
body resolve to. Computed on demand from the graph + syntax trees (no stored
state), exposed to the agent over MCP — the "who calls this / what does this
call" an agent wants before changing a function.

Type hierarchy is the same idea over inheritance edges read from the trees:
`subtypes(t)` are the types that implement/extend `t` (Rust `impl T for …`,
Python/TS class inheritance), `supertypes(t)` the reverse. Also on-demand, also
over MCP.

Type inference is a shallow, best-effort layer over the trees, built for the
explicit cases that unlock real navigation rather than for completeness. A
variable's type is read from a typed parameter (`c: Config`), a typed or
struct-literal `let` (`let e = Config {}`), or a `let` whose initializer's type
is inferred recursively. That recursion is a small expression typer: a call
returns its callee's declared return type, and a method call returns the
receiver's method's return type — so `let w = c.build()` gives `w: Widget` and
the chain `w.render().show()` types each link, resolving `.show` on the `Frame`
that `render()` returns. Return types are container-keyed (`Config::build` vs
`Other::build` don't collide) and gathered across all same-language files, so the
callee may live elsewhere. Because definitions carry their `impl`/class
container, a method call resolves by inferring the receiver's type and looking up
the method on that type — even when receiver, callee, and type are spread across
files. References are transparent: a `&Config` parameter and a `(&c)` receiver
both resolve, since `&`/`&mut`/parentheses pass the inner type through. This is
deliberately partial — no generics or field-access types yet — but it is the
foundation those extend.

The same typer now drives Python, TypeScript, Java, and Go, not just Rust. The
three inputs are per-language queries (typed params, annotated and initializer
bindings, declared return types) over each grammar's own nodes: Python
`c: Config` / `x = make()` / `def build(self) -> Widget`, TypeScript
`c: Config` / `const x = make()` / `build(): Widget`, Java
`Config c` / `Config d = ...` / `Widget build()`, Go
`c Config` / `x := make()` / `func (c Config) build() Widget`. The expression
typer reads each language's call and member-access shapes (Python `call` +
`attribute`, TypeScript `call_expression` + `member_expression`, Java
`method_invocation`, Go `selector_expression`) and treats construction as the
constructed type (Python `Config()`, TypeScript `new Config()`, Java
`new Config()`, Go `Config{}`), so method-call resolution and chains
(`Config().build().render()`) light up for all five. Go methods are keyed by
their receiver type (pointer receivers unwrapped), and `var` (java) locals are
typed from their initializer, not the placeholder keyword. JavaScript rides the
same machinery but, lacking type annotations, infers only from construction
(`const c = new Config()` types `c`), so method calls on a constructed value
resolve while annotation-driven chains do not. Method lookup is constrained to
the caller's language, so a Python `Config.level` and a TypeScript `Config.level`
never cross.

Dependency analysis falls out of resolution: file A depends on file B when a
reference in A resolves to a definition in B. `dependencies_of` / `dependents_of`
give the module graph — what an agent asks to understand a codebase's shape
without reading every file.

Project overview composes it all: per file, its definitions (name + kind, each
tagged public or not) and its dependencies, plus the project's problem count, a
compact architecture map an agent consumes instead of reading the whole tree.
Exposed over MCP as `overview`.

Whole-program loading turns these project-wide reports from "the files you opened"
into "the whole codebase". The engine stays a pure VFS - it never reads the
filesystem, only path-plus-text - so the filesystem walk lives one layer out in
the agent, which discovers indexable sources (skipping build, vendor, and vcs
directories by a shared rule) and hands them to `Engine::load_files` as one
program. After a `load_project`, find-usages, resolution, the dependency graph,
and the overview all see the complete program with nothing opened by hand,
exposed over MCP as `load_project`.

Every definition carries a visibility bit, computed per language at extraction:
Rust `pub`, a TypeScript/JavaScript `export`, a Go capitalized name, a
non-`private` Java member, a non-underscore Python name (dunders excepted). It
defaults to exported whenever visibility is unknown, so nothing public is ever
mistaken for private. This is the model of what a module actually exposes; the
overview and the agent's per-symbol cards report it as an API-surface flag. It
deliberately does not expand unused-detection, for the open-world reason above.

Extract-function is a refactoring over the intent protocol: a selected range
becomes a new function and the selection is replaced with a call to it — Alt+M in
the editor, `extract` over MCP. Both halves of the signature are now inferred:
identifiers used in the selection whose type is known become typed parameters
(`c: Config`), and when the selection is a single inferable expression its type
becomes the return (`fn go(c: Config) -> Widget`). Selections ending in `;` are
statements and correctly get no return type. The structural transform and
re-indexing were always correct; the signature is now correct too.

Inline-variable is the inverse, also over the intent protocol: at a local
binding, each in-scope use is replaced by the parenthesized initializer and the
declaration line is removed (`inline` over MCP). It is deliberately conservative,
returning a no-op rather than a wrong edit whenever the binding is shadowed by a
nested redeclaration, reassigned after its declaration, or a member access rather
than a plain local. It works across the languages with an initializer-binding
query (Rust `let`, TS/JS `const`/`let`, Python assignment, Go `:=`, Java local).
Inline-function and change-signature are the natural next refactors on this path.

Quick-fixes close the analyze→act loop: an unresolved-reference diagnostic offers
"Create function/struct `name`", generated per language and applied through the
same `Intent` path humans and the agent share. In the window it is Alt+Enter on
the reference; over MCP it is `apply_quick_fix`. Applying it clears the
diagnostic on the next incremental recompute.

Full block-level variable scoping and the Salsa query layer come
next. On Salsa specifically: the two residual linear costs are tree-sitter's own
`parse` and `changed_ranges`; Salsa memoizes _derived_ queries, so it would not
remove those without also replacing the parser — a later architectural bet, not
a latency fix.

Definitions carry a kind — function, method, struct, enum, trait, class,
interface — so the structure view is a real outline (glyph + kind per row) and
the agent's context/outline report the true kind. Adding a kind is a capture in
the tags query (`@def.struct`, `@def.class`, …); the kind flows to the UI and
agent unchanged. Type names are also captured as references (`@ref.type`), so
structs/enums/classes have real usage counts and go-to-definition works on
them — a type name at its own definition site is captured as both and the
self-reference is filtered out.

Rust, Python, TypeScript, Go, JavaScript, Java, C, C++, Ruby, and Kotlin are
supported, and each new
one proved the lazy-registry claim: a `Lang` variant, an extension mapping, a
grammar, a tags query, and the stub/wrap strings — nothing in resolution, the
incremental engine, the agent API, the MCP server, or the UI changed, and a file
in the new language immediately worked end-to-end (context, find-usages, rename,
diagnostics, hierarchies) through all of them. Java and C were added this way in
one commit each, then C++, Ruby, and Kotlin the same way (C++ reuses the C
grammar's node shapes; Ruby resolves the explicit-parens call form, since a bare
`helper` is lexically a variable read; Kotlin's grammar crate ships no highlights
query, so a minimal one is authored inline). Type inference now covers Rust,
Python, TypeScript, Java, Go, and (constructor-only) JavaScript (method-call
resolution and chains); the
remaining deep layers (most inspections, and type inference for the other
languages) stay
Rust-focused, so those languages get structure, navigation, and highlighting but
not yet type-aware resolution.

A native GPUI window (`cortex-ui`) renders an IntelliJ-style structure + source
view driven entirely by the engine's graph — the human half of the one-engine,
two-consumers thesis, on screen. It is a live editor with text selection: keystrokes and Shift-movement drive
`Intent::Edit` per edit, typing replaces the selection, and the structure panel
updates as you type, so the incremental engine runs under a real cursor.
Keystroke→edit logic (cursor, selection, replace-on-type) lives in a GPUI-free
`edit` module with unit tests; the view only wires input to it. Clicking a source
line places the cursor there and switches the active file; the source uses a
monospace font. Undo/redo (Cmd/Ctrl+Z, +Shift to redo) is a snapshot history in
the `edit` module — pure and unit-tested; the view captures state before a
mutation and restores it on undo. Column-precise click and drag-select need per-glyph text
measurement (GPUI mouse events carry only window coordinates) and are deferred. GPUI is
a git dependency on zed-industries/zed; it builds on stable Rust but needs the
macOS Metal Toolchain component installed.

The AI half is `cortex-agent`: the same graph exposed as agent-callable tools
(context, goto-definition, find-usages, rename, edit) — the methods map 1:1 to
MCP tools. Two properties, demonstrated by `cortex-session`: (1) a semantic
context card for a symbol is ~86% smaller than the file an agent would otherwise
read and pinpoints exact usage sites; (2) the agent edits by intent, never text,
so it cannot dangle a reference or hit a same-named symbol in another language.
`cortex-mcp` exposes those tools over MCP (newline-delimited JSON-RPC 2.0 on
stdio), so a live MCP client — Claude Code included — drives the engine
directly. Verified end-to-end: initialize, tools/list, open_file, outline,
context, rename, source. Registered via `.mcp.json` at the repo root.

## Layout

- `crates/cortex-core` — the engine: VFS, incremental parse, symbol extraction,
  semantic graph, intent protocol.
- `crates/cortex-spike` — a runnable demo + latency benchmark.
- `crates/cortex-ui` — a native GPUI window rendering the engine's graph.
- `crates/cortex-agent` — the AI-native API + a simulated agent session.
- `crates/cortex-mcp` — an MCP server exposing the API as tools over stdio.
