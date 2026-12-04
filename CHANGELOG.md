# Changelog

## 0.3.0

Sharper links: TypeScript path aliases resolve through `extends`, jsconfig
and file targets, Rust member uses in macros and on `let` receivers link to
the right type, and map_report is about ten times faster on large repos.

### Improved

- map_report computes entry points, resolution and dead code once per report
  and reads importers from maps built in one pass: on a 3,913-file TypeScript
  monorepo it drops from about 50 s to about 5 s, with byte-identical output.
- TypeScript and JavaScript path aliases now follow `extends`. A file resolves
  `@/x` through the effective config of its nearest tsconfig.json or
  jsconfig.json, including `baseUrl` and `paths` inherited from a base config.
  Relative `extends`, `extends` arrays (later entries win) and workspace
  package names (a package.json in the project) are followed. `paths` is
  replaced whole by the nearest config that defines it, and targets resolve
  against the effective `baseUrl`, else the directory of the config that
  defined `paths`.
- jsconfig.json is read like tsconfig.json, and .js and .jsx files resolve
  aliases too. When both files sit in one directory, tsconfig.json wins.
- The project walk reads jsconfig.json and every `tsconfig*.json` or
  `jsconfig*.json` file, so bases such as tsconfig.base.json are found.
- Rust method calls and field reads on a `let` binding are linked exactly
  when the initializer's type is known: `Type::new()`-style path calls, a
  project free fn with a declared return type, or a struct literal. The type
  must resolve to one project type at the use; shadowed bindings and
  return types from outside the project stay unlinked. On ripgrep this
  turns 601 possible member links into exact ones.

### Fixed

- A `paths` target that names a file (`libs/ui/src/index.ts`) now resolves.
  The extension (.d.ts, .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs) is
  dropped before the target is matched to a module, where before it never
  matched any file.
- Aliases that look like npm packages (`@ui/button`, `@amplication/ui/x`) are
  no longer treated as external when a `paths` rule matches them. find-usages,
  the code graph importers and dead code now see these importers.
- Rust member uses inside macro calls (`assert!(r.is_ok())`, `println!`,
  `matches!`) resolve like the same expression outside a macro. Before, the
  flat token list was matched by bare name to every same-named definition
  and labeled exact; on ripgrep that removed 1,017 exact edges, mostly
  wrong. An unknown receiver now gives possible edges only.

### Changed

- find_usages lists more [maybe] lines for macro calls on an unknown
  receiver, the same as for calls outside a macro.
- goto_definition on an npm package import line returns that import line,
  as goto on a use of the import already did (before: no results).
- A file now uses only the paths of the nearest tsconfig or jsconfig that owns
  it; add `extends` to inherit an outer config's aliases.

Not supported yet: `extends` that names an npm package in node_modules (for
example `@tsconfig/node18`) is treated as missing and skipped, as are
`${configDir}`, `rootDirs`, `typeRoots` and project `references`. A base with
another name (`configs/base.json`) is only seen when handed to the engine
directly, not by the project walk.

## 0.2.0

The code graph release: cortex now exports the whole project as one graph,
answers graph questions (flow, explain, path, affected), reports entry points
and dead code, links frontend http calls to backend routes, and draws the
project as a 3D map. Every edge carries a kind, a confidence and the file:line
that proves it, and the output is byte-identical across runs.

### New tools

- `map_export`: writes MAP.json, the whole code graph as one json line. Nodes
  are files and definitions; edges are `calls`, `contains`, `imports`,
  `inherits` and `references`, each with `confidence` (exact or possible) and
  evidence (path, line, column). Filters: `root`, `kinds`,
  `include_possible`.
- `map_report`: writes MAP_REPORT.md: entry points, problems, dead code, hot
  spots and import cycles.
- `map_page`: writes MAP.html, a self-contained 3D force graph of files and
  their dependencies that opens offline. The 3D library is embedded, so the
  page makes no network requests. Projects over 150 files start grouped by
  directory.
- `flow`: forward call tree from a function, method or file.
- `explain`: one-card briefing on a node: signature, users, uses, importers,
  supertypes and subtypes, with a confidence breakdown.
- `path`: shortest chain of edges from one node to another.
- `affected`: blast radius of a change, grouped by file with depth.
- `http_links`: matches outgoing http calls (fetch, axios, requests, ...) to
  the routes that serve them (express, next, flask, ...), within one project
  or across a frontend and a second loaded backend project.

### Changed behavior

- **Possible edges are off by default.** A possible edge is a name-only match
  (a member use whose receiver type is unknown), the same uses find_usages
  marks `[maybe]`. `map_export`, `flow`, `explain`, `path` and `affected`
  leave them out unless `include_possible` is true. `flow`, `explain` and
  `affected` say how many they hid; `path` says when a path exists only
  through possible edges.
- **Possible edges are capped at 3 candidates.** A member use that matches
  more than 3 definitions by name gives no possible edges. If it has no exact
  edge either, it is listed once under `ambiguous` in MAP.json. A use typed
  to one of 1 to 3 candidates keeps its possible edges, so the graph agrees
  with find_usages.
- **supertypes no longer lists type arguments.** In `class A implements
  B<C>`, only B is a supertype now; C used to be listed too.
- **Dead code lists exact findings only.** A definition is dead when no chain
  of exact uses from an entry point reaches it. MAP_REPORT.md lists it when
  nothing refers to it at all; one that something still refers to (other dead
  code, an import, a name-only use) is counted in "N possible not shown"
  instead. Dead code covers top-level functions, types and constants, never
  methods, and skips test files and Python module constants.
- **More entry points.** Live roots now include package.json `main`,
  `module`, `bin`, `exports` and `scripts` targets (with `dist/`, `lib/` and
  `build/` paths mapped back to `src/`), files named by CI workflows,
  exported definitions of files imported by relative path from mdx content,
  framework and route files, and public API: Rust items in a lib crate, Go
  exports outside package main, Python `__init__.py`, and TS package exports.
  A library with a large public API shows little dead code.
- **http links to a variable base are possible only.** A call like
  `` `${API}/users` `` drops the leading placeholder and matches `/users`, but
  the link is labelled possible, since the base is not known. Scheme matching
  is case-insensitive, and template or concatenated urls with no fixed path
  give no link.
- **TypeScript path aliases use the nearest matching tsconfig.** A file
  resolves a `paths` alias through the closest tsconfig.json above it that
  has a rule for that alias, so in a monorepo `@/` in apps/web no longer
  lands in apps/admin. Only the first target of each `paths` entry is used.
- **Workspace packages resolve inside their own directory.** An import of a
  workspace package (`@scope/utils`) whose package.json has an `exports`
  object resolves to that package's files only, with `dist/` export targets
  mapped back to `src/`. Relative imports are narrowed by the importing
  file's directory.
- **Python imports of modules outside the project stay unresolved.**
  `import json` resolves only to a `json` module at a source root (the project
  root or the directory above the top-level package, such as `src/`), not to
  any `json.py` deeper in the tree. A dotted import matches a module path on
  whole segments. A name imported from a module cortex cannot find (stdlib,
  third party) binds to its import line instead of an unrelated same-named
  definition, with no link.
- **Python imports follow re-exports.** `from pkg import X`, where
  `pkg/__init__.py` or another module only re-exports X, now reaches the
  definition of X.
- **pytest fixtures link only where pytest would inject them.** A test or
  fixture parameter links to a fixture of that name in the same file, in a
  `conftest.py` at or above it, or one imported into the test module, and no
  longer to a same-named fixture in an unrelated test file.

### Known gaps

- Rust: a method call on a receiver of the wrong type can resolve to a
  same-named method of another type (for example `matches_all`), and a field
  read can be taken for a same-named method.
- TypeScript: tsconfig `extends` is not followed, so `paths` that come only
  from an extended config are ignored. jsconfig.json is not read.
- TypeScript: `export { a as b }` renames, destructuring defaults, interface
  `extends` and side-effect imports (`import "./x"`) give no edge.
- Python: `import pkg.mod` where `pkg` has no `__init__.py` (a namespace
  package) does not reach `pkg/mod.py`; `from pkg.mod import f` does.
  Fixtures brought in only through `pytest_plugins` or an aliased import
  (`import fixtures as f`) are not linked.
- http_links: calls through a wrapper object (for example `agent.get(...)` in
  react-redux-realworld) are not seen.
- Dead code: definitions used only from sphinx autodoc, config strings or
  tsconfig aliases in docs can be reported dead.
- Workspace packages whose package.json has only `main` or a string
  `exports` are not narrowed to their own directory.
- map_report takes about 45 s on makeplane/plane (about 3,900 source files),
  against 2.6 s to load and 3.2 s to export. MAP_REPORT.md is capped at
  20,000 characters; long sections end in "... and N more".
- rename accepts reserved words as the new name (it rejects empty names and
  names with spaces or punctuation).

### Measured

Compared with graphify 0.9.111 (AST mode, no LLM) on seven pinned public
repos: four RealWorld apps (react-redux and dojo frontends, express, flask
and gin backends), makeplane/plane and BurntSushi/ripgrep. 30 random
non-structural edges per tool per repo were judged against the source by
reviewer agents reading each use site:

| | correct | wrong | unclear |
|---|---|---|---|
| cortex | 208 | 2 | 0 |
| graphify | 177 | 4 | 29 |

graphify's unclear edges point at package.json dependency lines or at
placeholder nodes with no file. cortex's two wrong edges are the Rust gaps
listed above.

On plane (about 3,900 source files): cortex loads in 2.6 s, exports MAP.json in
3.2 s and writes MAP_REPORT.md in 45 s; graphify takes 54 s. MAP.json is
62 MB against graphify's 36 MB, since every edge carries its evidence site.
The Rust accuracy bench against rust-analyzer is unchanged.
