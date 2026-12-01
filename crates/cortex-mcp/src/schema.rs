use serde_json::{json, Value};

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
        "annotations": crate::tool_hints::hints(name),
    })
}

fn name_schema() -> Value {
    json!({
        "type": "object",
        "properties": { "name": { "type": "string", "description": "a type name" } },
        "required": ["name"]
    })
}

fn symbol_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "an open file's path" },
            "symbol": { "type": "string", "description": "name of the definition" }
        },
        "required": ["path", "symbol"]
    })
}

/// The input of a tool that looks `symbol` up by name in `path`: defined or
/// only used there, with an optional `line` choosing among several uses.
fn lookup_schema() -> Value {
    let mut schema = symbol_schema();
    schema["properties"]["symbol"]["description"] = json!("a name defined or used in the file");
    schema["properties"]["line"] = json!({
        "type": "integer",
        "description": "optional 1-based line picking which occurrence of the name, when it appears more than once"
    });
    schema
}

/// Input of the call-hierarchy tools: a definition by name, with an optional
/// `line` choosing among same-named defs (a field and a method, two impls).
fn call_schema() -> Value {
    let mut schema = symbol_schema();
    schema["properties"]["line"] = json!({
        "type": "integer",
        "description": "optional 1-based line of the definition, when the name is defined more than once in the file"
    });
    schema
}

/// Add the optional `format` property (compact or json) to an input schema.
/// Never listed in `required`.
fn with_format(mut schema: Value) -> Value {
    schema["properties"]["format"] = json!({
        "type": "string",
        "enum": ["compact", "json"],
        "description": "output style: compact lines (default) or full json"
    });
    schema
}

/// Add the optional `path` prefix filter and `limit` line cap properties.
/// Never listed in `required`.
fn with_scope(mut schema: Value) -> Value {
    schema["properties"]["path"] = json!({
        "type": "string",
        "description": "only paths starting with this prefix (root-relative, or absolute under the root); empty means no filter"
    });
    schema["properties"]["limit"] = json!({
        "type": "integer",
        "minimum": 1,
        "description": "max lines in compact output, default 200; json ignores it"
    });
    schema
}

/// Input of `flow`: the start node by id, or by file with an optional symbol
/// and line, plus the traversal switches. Nothing is `required` because
/// either `id` or `path` will do.
fn flow_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "file of the start node; without symbol the file itself (its top-level calls)" },
            "symbol": { "type": "string", "description": "name of the definition to start from" },
            "line": { "type": "integer", "description": "1-based definition line, to pick among same-named defs" },
            "id": { "type": "string", "description": "exact node id (path#name@line), instead of path and symbol" },
            "include_references": { "type": "boolean", "description": "also follow plain uses of a definition, not only calls (default false)" },
            "include_possible": { "type": "boolean", "description": "also follow name-only member matches, labelled possible (default false)" },
            "max_depth": { "type": "integer", "minimum": 0, "description": "levels below the start, default 4" },
            "max_nodes": { "type": "integer", "minimum": 1, "description": "steps shown, default 200; deepest levels are cut first" }
        }
    })
}

/// Input of `explain`: the node by id, or by file with an optional symbol and
/// line, plus the possible-edge switch and the entry cap.
fn explain_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "file of the node; without symbol the file itself" },
            "symbol": { "type": "string", "description": "name of the definition to explain" },
            "line": { "type": "integer", "description": "1-based definition line, to pick among same-named defs" },
            "id": { "type": "string", "description": "exact node id (path#name@line), instead of path and symbol" },
            "include_possible": { "type": "boolean", "description": "also list name-only member matches, labelled possible (default false)" },
            "max_nodes": { "type": "integer", "minimum": 1, "description": "entries listed across all sections, default 40" }
        }
    })
}

/// Input of `affected`: the node by id, or by file with an optional symbol
/// and line, plus the possible-edge switch, depth and node caps.
fn affected_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "file of the node; without symbol the file itself" },
            "symbol": { "type": "string", "description": "name of the definition whose dependents to find" },
            "line": { "type": "integer", "description": "1-based definition line, to pick among same-named defs" },
            "id": { "type": "string", "description": "exact node id (path#name@line), instead of path and symbol" },
            "include_possible": { "type": "boolean", "description": "also walk name-only member matches, labelled possible (default false)" },
            "max_depth": { "type": "integer", "minimum": 1, "description": "how many hops away to look, default 5" },
            "max_nodes": { "type": "integer", "minimum": 1, "description": "nodes listed, deepest dropped first, default 200" }
        }
    })
}

/// Input of `path`: both ends by id, or by file with a symbol and line.
fn path_schema() -> Value {
    json!({
        "type": "object",
        "properties": {
            "path": { "type": "string", "description": "file of the start node; without symbol the file itself" },
            "symbol": { "type": "string", "description": "name of the definition to start from" },
            "line": { "type": "integer", "description": "1-based definition line, to pick among same-named defs" },
            "id": { "type": "string", "description": "exact start node id (path#name@line), instead of path and symbol" },
            "to_path": { "type": "string", "description": "file of the end node; without to_symbol the file itself" },
            "to_symbol": { "type": "string", "description": "name of the definition to reach" },
            "to_line": { "type": "integer", "description": "1-based definition line of the end, to pick among same-named defs" },
            "to_id": { "type": "string", "description": "exact end node id (path#name@line), instead of to_path and to_symbol" },
            "include_possible": { "type": "boolean", "description": "also follow name-only member matches, labelled possible (default false)" },
            "max_depth": { "type": "integer", "minimum": 0, "description": "most hops, default 12" }
        }
    })
}

/// The agent-callable tools. Each maps to one `Agent` method.
pub fn tool_schemas() -> Vec<Value> {
    vec![
        tool(
            "open_file",
            "Register a source file (Rust, Python, TypeScript/TSX, JavaScript, Go, Java, C/C++, Ruby, Kotlin) in the engine so it can be queried and edited.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "text": { "type": "string" }
                },
                "required": ["path", "text"]
            }),
        ),
        tool(
            "codemap",
            "Write CODEMAP.md to the cache dir: per directory module the file count, top 3 most-used definitions, and module dependencies. Returns the path and a summary line.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "map_export",
            "Write MAP.json to the cache dir: the whole code graph of the loaded project as one compact json line, for tools and scripts rather than reading inline. Keys in order: version, cortex, root, counts (nodes, edges, by_kind, by_confidence, ambiguous_uses), nodes (files and definitions with ids and locations), edges (from, to, kind, confidence, and the file:line evidence), ambiguous (member uses with more than 3 candidate targets: from, name, candidates, path, line, column). The file is large: read it with tools (jq, python, grep), never print it whole. Use it for questions that span the project, such as who calls what or which files import a module. Returns the path and a count summary (format=\"json\" returns the header only). Rewritten only when the project or arguments changed.",
            json!({
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "only files under this directory, root-relative or absolute; default the whole project" },
                    "include_possible": { "type": "boolean", "description": "keep edges whose target is a guess (confidence possible); default false" },
                    "kinds": {
                        "type": "array",
                        "items": { "type": "string", "enum": ["calls", "contains", "imports", "inherits", "references"] },
                        "description": "keep only these edge kinds; default all"
                    },
                    "format": { "type": "string", "enum": ["compact", "json"], "description": "compact: path and summary (default); json: the header with path" }
                }
            }),
        ),
        tool(
            "map_page",
            "Write MAP.html to the cache dir: a self-contained 3D force graph of the project's files and their dependencies that opens offline in a browser. Returns the path and a summary line.",
            json!({ "type": "object", "properties": {} }),
        ),
        tool(
            "map_report",
            "Write MAP_REPORT.md to the cache dir, next to CODEMAP.md: entry points, problems, dead code, hot spots and import cycles of the loaded project. Returns the path and a summary line (format=\"json\" for the path and counts as JSON).",
            with_format(json!({ "type": "object", "properties": {} })),
        ),
        tool(
            "load_project",
            "Load an entire project from a directory: index every source file so find-usages, resolution, dependencies, and the overview see the whole program. Skips build/vendor/vcs dirs.",
            json!({
                "type": "object",
                "properties": { "root": { "type": "string", "description": "project root directory" } },
                "required": ["root"]
            }),
        ),
        tool(
            "outline",
            "List every definition across open files with its usage count. Output is compact by default: one line per definition (format=\"json\" for full JSON).",
            with_scope(with_format(json!({ "type": "object", "properties": {} }))),
        ),
        tool(
            "overview",
            "A compact architecture map: every file's definitions, dependencies, and the project's problem count. Output is compact by default: one line per file (format=\"json\" for full JSON).",
            with_scope(with_format(json!({ "type": "object", "properties": {} }))),
        ),
        tool(
            "context",
            "Compact semantic card for a symbol: signature, definition site, and every resolved usage. Use this instead of reading whole files. Output is compact by default: a short text card (format=\"json\" for full JSON).",
            with_format(lookup_schema()),
        ),
        tool(
            "find_usages",
            "Every reference that resolves to a symbol (scope- and language-aware), then the import lines that bring it into other files, marked '[import]' (json: kind \"import\"). Output is compact by default: one 'path:line:col: snippet' line per hit (format=\"json\" for full JSON).",
            with_format(lookup_schema()),
        ),
        tool(
            "flow",
            "Forward call tree from a function, method or file: what it calls, then what those call, with the call site as evidence. Cycles end in a [cycle] leaf; possible (name-only) edges are hidden and counted unless include_possible. Output is compact by default: one indented line per step (format=\"json\" for full JSON).",
            with_format(flow_schema()),
        ),
        tool(
            "explain",
            "One-card briefing on a function, method, type or file: signature, who uses it (grouped by file), what it uses, who imports it, and its supertypes and subtypes, each with its evidence site and a confidence breakdown. Possible (name-only) edges are hidden and counted unless include_possible. Output is compact by default: plain lines (format=\"json\" for full JSON).",
            with_format(explain_schema()),
        ),
        tool(
            "affected",
            "Blast radius of a change: every function, type or file that depends on a node, directly or transitively, through calls, references, imports and inherits, grouped by file with its depth and first-hop evidence. Possible (name-only) edges are not walked unless include_possible; a hint counts what they would add. Output is compact by default: a header and one line per node (format=\"json\" for full JSON).",
            with_format(affected_schema()),
        ),
        tool(
            "path",
            "Shortest chain of calls, references, imports and inherits edges from one node to another, with the evidence site of each hop. Possible (name-only) edges are off unless include_possible; a hint says when they would connect. Output is compact by default: a header and one line per step (format=\"json\" for full JSON).",
            with_format(path_schema()),
        ),
        tool(
            "callers",
            "Call hierarchy (incoming): the definitions that call this function. Output is compact by default: one 'path:line:col: snippet' line per hit (format=\"json\" for full JSON).",
            with_format(call_schema()),
        ),
        tool(
            "callees",
            "Call hierarchy (outgoing): the definitions this function calls. Output is compact by default: one 'path:line:col: snippet' line per hit (format=\"json\" for full JSON).",
            with_format(call_schema()),
        ),
        tool(
            "methods",
            "The methods defined on a type (Rust impl blocks, Python/TS classes). Output is compact by default: one 'path:line:col: snippet' line per hit (format=\"json\" for full JSON).",
            with_format(name_schema()),
        ),
        tool(
            "subtypes",
            "Type hierarchy (incoming): types that implement or extend this type. Output is compact by default: one 'path:line:col: snippet' line per hit (format=\"json\" for full JSON).",
            with_format(name_schema()),
        ),
        tool(
            "supertypes",
            "Type hierarchy (outgoing): types this type implements or extends. Output is compact by default: one 'path:line:col: snippet' line per hit (format=\"json\" for full JSON).",
            with_format(name_schema()),
        ),
        tool(
            "goto_definition",
            "Definition location(s) a symbol resolves to. Output is compact by default: one 'path:line:col: snippet' line per hit (format=\"json\" for full JSON).",
            with_format(lookup_schema()),
        ),
        tool(
            "rename",
            "Rename a symbol through the engine. Rewrites only its resolved occurrences; a same-named symbol in another language is left alone. Changes cortex's in memory copy only; the file on disk is unchanged until you call save.",
            {
                let mut schema = lookup_schema();
                schema["properties"]["new_name"] = json!({ "type": "string" });
                schema["required"] = json!(["path", "symbol", "new_name"]);
                schema
            },
        ),
        tool(
            "dependencies",
            "Module graph for a file: which files it depends on and which depend on it. Output is compact by default: a 'depends on:' and a 'used by:' list of paths (format=\"json\" for full JSON).",
            with_format(json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            })),
        ),
        tool(
            "diagnostics",
            "On-the-fly analysis across open files: unresolved references, unused definitions and imports, shadowed imports, duplicate definitions. Output is compact by default: one line per problem (format=\"json\" for full JSON).",
            with_scope(with_format(json!({ "type": "object", "properties": {} }))),
        ),
        tool(
            "quick_fixes",
            "Available quick-fixes for an unresolved reference (e.g. create the missing function/type).",
            symbol_schema(),
        ),
        tool(
            "apply_quick_fix",
            "Apply the quick-fix for an unresolved reference, creating the missing definition through an edit intent. Changes cortex's in memory copy only; the file on disk is unchanged until you call save.",
            symbol_schema(),
        ),
        tool(
            "extract",
            "Extract a byte range into a new function and replace it with a call. Parameters are the outer locals it reads, typed as written; a single expression returns its inferred type. Refuses, with the reason, a range that uses self, declares a local used after it, or reads a local with no written type. Changes cortex's in memory copy only; the file on disk is unchanged until you call save.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "start": { "type": "integer" },
                    "end": { "type": "integer" },
                    "name": { "type": "string" }
                },
                "required": ["path", "start", "end", "name"]
            }),
        ),
        tool(
            "inline",
            "Inline the local variable at a byte offset: replace its uses with its initializer and remove the declaration. No-op when it is shadowed, reassigned, or not a simple local. Changes cortex's in memory copy only; the file on disk is unchanged until you call save.",
            json!({
                "type": "object",
                "properties": {
                    "path": { "type": "string" },
                    "byte": { "type": "integer", "description": "a byte offset in the variable's declaration" }
                },
                "required": ["path", "byte"]
            }),
        ),
        tool(
            "save",
            "Write one file's in-memory edits (from rename, extract, inline, apply_quick_fix) to disk. Only inside the loaded project; refuses, with the reason, a file with no unsaved edits or one changed on disk since cortex read it.",
            json!({
                "type": "object",
                "properties": { "path": { "type": "string", "description": "an open file's path" } },
                "required": ["path"]
            }),
        ),
        tool(
            "source",
            "Current source text of an open file.",
            json!({
                "type": "object",
                "properties": { "path": { "type": "string" } },
                "required": ["path"]
            }),
        ),
        tool(
            "http_links",
            "Match outgoing http calls (fetch, axios, requests, ...) to the routes that serve them (express, next, flask, ...). Calls come from files under root, routes from root or from backend_root when the backend is a second loaded project. Lists links with confidence, then unmatched calls and unmatched routes.",
            with_format(json!({
                "type": "object",
                "properties": {
                    "root": { "type": "string", "description": "project root holding the calls (and the routes unless backend_root is given); must be loaded" },
                    "backend_root": { "type": "string", "description": "optional root of a second loaded project holding the routes" }
                },
                "required": ["root"]
            })),
        ),
    ]
}
