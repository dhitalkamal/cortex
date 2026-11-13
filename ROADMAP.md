# Cortex roadmap — the deep bets

Everything cleanly buildable on the current foundation is done (see VISION.md).
What remains are not features but foundational investments. This file is honest
about what each requires so they aren't mistaken for quick wins.

## Recently delivered (were on this list)

- **Trait associated types and methods (rust)**: `type X;` in a trait is a definition.
  find-usages on it lists every impl's `type X = ..` and that impl's uses,
  tagged `impl` (navigation only: computed on demand, never renamed or
  counted). `Self::X` in an impl means that impl's own `X`, never a sibling
  impl's, and `T::X` through a bound means the bound trait's (an outside
  bound like `S: serde::Serializer` reaches none). Trait methods work the
  same way: a trait's `fn x` lists each impl's `fn x` and its calls, tagged
  `impl`. A method called on a fn item (`handler.into_service()`) is an
  exact use of a blanket impl's method (`impl<H: Handler> Ext for H`): a fn
  has no methods of its own. Still open: renaming a trait's associated type
  or method across its impls.

- **Keyword uses (rust)**: find-usages lists `self` / `super` (in paths and in
  `pub(super)`) as uses of the module they name, and `Self` as a use of its
  impl's type, tagged `keyword`, the rust-analyzer convention. They are found
  on demand and never stored, so rename never rewrites a keyword and they never
  keep an item alive or change outline counts.

- **Rust crate model and module paths**: Cargo.toml files name the crates
  of a workspace; a file under `<crate>/src/` belongs to that crate. A path
  headed by a crate name (`axum::routing::get`) resolves into it, and
  `crate::` never leaks into another crate (every crate's modules used to
  share one key space). Module names inside paths are uses of their `mod`
  declaration (`axum::routing::get`, `use axum::{routing::{get, post}}`),
  and goto on a module opens its file. Cross-crate imports and aliases that
  the model cannot follow (crate-root `#[macro_export]` macros, `as` renames)
  bind locally, like external imports. A facade crate that re-exports
  another under a new name (`pub extern crate grep_printer as printer;`,
  `pub use a as b;`) reaches it: `grep::printer::JSON` resolves.

- **Rust enum variants**: variants are definitions contained by their enum,
  reached through qualified paths only (`Enum::V`, `m::Enum::V`, `Self::V`,
  in expressions, tuple patterns, and struct-like literals and patterns).
  goto, find-usages and rename see them; outline, overview and codemap do
  not. A bare name never resolves to a variant (variants live in their own
  index map), so a project `Ok` variant cannot capture prelude `Ok(..)`.
  Bare variants brought in by `use E::{A, B}` or `use E::*` are a follow-up.

- **Rust field-access types**: a field read is typed by the field's declared
  type, so chains resolve (`self.config.hyperlink.open()`). Rust auto-deref
  applies (`&T`, `Box`, `Rc`, `Arc` reach `T`; `Option` and `Vec` do not); a
  qualified type counts only through a project path (`crate::m::T`, a project
  module), never an external crate's same-named type; same-named structs
  answer from the use's own file or only when they agree. Goto-definition
  only: find-usages still counts receivers typed while indexing.

- **Rust struct fields**: named fields (and struct-like enum variant fields)
  are definitions contained by their struct or variant. `self.f`, reads on a
  typed or inferred receiver, struct literals (shorthand too) and patterns
  resolve to them; goto, find-usages and rename see them, outline, overview
  and codemap do not. A field use reaches fields only (a `len` field and a
  `len()` method stay apart), never by bare name, and same-named structs in
  other modules are told apart by resolving the type name at the use. Reads
  on a receiver of unknown type are omitted rather than guessed. Rename
  expands shorthand (`Point { x }` becomes `Point { col: x }`).

- **Type awareness** — a shallow recursive expression typer: typed params,
  typed/struct-literal lets, call/associated-fn return types, and method-chain
  returns (`a.b().c()`), container-keyed and cross-file. It powers method-call
  resolution and extract-function parameter _and_ return inference. Now spans
  Rust, Python, TypeScript, Java, and Go (per-language binding/return queries
  plus constructor and member-access handling; Go methods keyed by receiver type,
  `var` locals typed from their initializer; method lookup stays within one
  language).
- **More inspections** — duplicate definition, shadowed import, and unused
  parameter (a tree-based lint behind `Engine::diagnostics()`).
- **Visibility model**: every definition carries an `exported` bit (Rust `pub`,
  TS/JS `export`, Go capitalization, non-`private` Java, non-underscore Python),
  reported by the overview and per-symbol cards as the module's API surface. It
  does not expand unused-detection: the engine's open-world view can't prove a
  top-level definition unused, so that stays whole-program work, not visibility.
- **More languages**: Java and C, then C++, Ruby, and Kotlin, added through the
  lazy registry with no changes to the engine, agent, MCP, or UI. Switched off
  in 0.1.0 (skipped by `load_project`, refused by `open_file`) until each gets
  cross-file name linking; see "Re-enable switched-off languages" below.
- **Whole-program loading**: `load_project` indexes an entire directory tree
  (skipping build/vendor/vcs dirs) so find-usages, resolution, dependencies, and
  the overview see the complete program. The engine stays a VFS: the pure
  index-policy and bulk `load_files` are in core, the filesystem walk in the
  agent.
- **Top-level unused-detection**: in whole-program mode (the closed world above),
  a private, unused, un-attributed top-level free function or type is flagged.
  Conservative by construction: exported API, methods (may satisfy a
  trait/interface), attributed items (`#[test]`/`#[no_mangle]`), and entry points
  (`main`/`init`) are all left alone. Open-world (hand-opened files) is unchanged.

## 1. A project / module model → full path-aware imports

**Where we are.** The module model now spans three ecosystems. Rust `::` paths
(`crate`/`super`/`self`/bare), Python dotted and dot-relative packages
(`from foo.bar import x`, `from .foo import x`, with `__init__` folded to its
directory), and TypeScript relative specifiers (`import {x} from './foo'` /
`'../a/b'`) each resolve an import to a target module path, select the matching
open file, and keep the permissive fallback for flat, structure-less sets.
Resolution never crosses languages even when two files share a module path.

Rust path-qualified references resolve through the same tree, not just `use`
imports: `crate::a::f()`, `super::f()`, `self::sub::f()`, and a bare `a::f()`
(tried as a `use`d module, then a child of the current module, then the crate
root). `pub use` re-exports are followed (cycle-safe), `Type::assoc()` reaches
the method in `impl Type`, and `crate::m::Type` in type positions counts as a
usage. find-usages, goto-definition and rename all see these sites. A qualified
path or path head that matches nothing in the project (`std::fs::read`, another
crate, an enum variant) stays silent instead of being reported unresolved.

Rust names defined outside what cortex indexes are not reported either: a
`use` of another crate (`use serde_json::Value`) binds the name like Python and
TS imports do, generic params (`<T: Clone>`) are bindings scoped to their item,
`_` / `Self` and the prelude's `Fn` / `FnMut` / `FnOnce` / `drop` are builtin,
and associated type names (`Iterator<Item = u32>`, `type Out;`) are not type uses.
Rust locals are bindings: `let` names (in scope after their statement), fn and
closure params, and match / `if let` / `for` patterns. `use path::*` of a
project module brings in that module's items and imports; a glob of another
crate stays unresolved by design.
Rust uses that are not calls or paths count too, as quiet references (never
reported unresolved): fn values, consts and statics (now definitions), names in
macro arguments and attributes, a macro's own name, `{name}` format captures, and
the head of `Type::Variant { .. }`. Module imports (`use crate::m;`) resolve to
themselves; common method traits (`Write`, `BufRead`, ...) are never reported
unused, since telling their uses apart needs types.

**What still remains.**

- **TS `tsconfig` path aliases** and non-relative (bare) resolution: relative
  specifiers work, but `paths`/`baseUrl` mappings and node_modules are not read.
- **Explicit `mod` declarations**: `#[path = ".."] mod name;` is read (the file
  becomes `declaring::name`, so `super` and `use super::*` work); a plain
  `mod foo;` still relies on the filesystem convention, which matches it
  (`src/index.rs` is module `index`; only lib/main/mod stand for their
  directory in rust). Inline `mod x { .. }` bodies are their own namespace
  for imports: `use super::f` in `mod tests` neither shadows `f` nor goes
  unused.

(The visibility model that decides what a module exposes is done; see Recently
delivered. Making unused-detection safe for top-level items is separate: it needs
whole-program loading, not visibility, because of the open-world view.)

**Why the rest is deferred.** tsconfig alias resolution plus explicit `mod`/path
overrides is a genuine subsystem, not one rule.

## 2. The Salsa-backed incremental query layer

**Where we are.** The engine is manually O(edit): incremental reparse +
windowed re-extraction, validated byte-for-byte against full reparse by the
differential test. Derived queries (resolution, diagnostics, hierarchies) are
recomputed on demand, not memoized.

**What Salsa would add.** Demand-driven memoization so derived queries recompute
only when their inputs change — valuable once the derived-query set is large or
expensive.

**Why it's not a latency fix (measured).** The two residual linear costs are
tree-sitter's own `parse` and `changed_ranges`, and both are
position-independent. Salsa memoizes _derived_ queries; it would not remove
those without also replacing the parser — a rust-analyzer-scale effort. At real
file sizes the parse floor is sub-millisecond, so this is premature until a
measured need appears (very large single files, or an expensive query set).

**Prerequisite.** Restructure the engine around Salsa inputs (file text) and
derived queries (parse → symbols → resolution → diagnostics). A significant but
mechanical refactor; the current module boundaries (parse / symbols / graph /
quickfix / hierarchy / inherit / inspect / infer) map cleanly onto query
functions.

## Deeper type inference (extends the type layer, per-language)

- Generics and references (`&T`, `Box<T>`).
- Type inference for the remaining languages (Python, TS, Java, Go, and
  constructor-only JS are done; C/C++ next, plus annotation-free inference for JS
  beyond construction).

- Deepen Python/TS inference beyond the explicit cases: TS generics and union
  types, Python typing generics, and field/attribute-access types.

## Smaller, cleanly-buildable follow-ups

- Re-enable switched-off languages (Java, C, C++, Ruby, Kotlin): each needs its
  own cross-file linking (Java packages and classpath, C/C++ headers, Ruby
  requires, Kotlin packages) before diagnostics and navigation are trustworthy.
- More languages after that: the registry part is ~10 lines each, the linking
  part is the real work.
- Agent: richer refactor tools over the intent path. Inline-variable is done
  (conservative: no-ops on shadowing/reassignment); inline-function and
  change-signature are next.
