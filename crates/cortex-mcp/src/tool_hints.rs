//! mcp tool annotations. A client uses them to decide what needs the user's
//! approval, so they describe effects on the user's files: queries read,
//! refactors edit cortex's in-memory copy only, and save is the one tool that
//! overwrites a file on disk. Every tool works on the local project only.

use serde_json::{json, Value};

/// The annotations object for one tool name.
pub fn hints(name: &str) -> Value {
    let (read_only, destructive, idempotent) = match name {
        "outline" | "overview" | "context" | "find_usages" | "callers" | "callees" | "methods"
        | "subtypes" | "supertypes" | "goto_definition" | "dependencies" | "diagnostics"
        | "quick_fixes" | "source" | "flow" | "explain" | "path" | "affected" | "http_links" => {
            (true, false, true)
        }
        // artifacts go to the cache dir, rebuilt the same way each time
        "load_project" | "codemap" | "map_export" | "map_page" | "map_report" => {
            (false, false, true)
        }
        // same text twice leaves the same state
        "open_file" => (false, false, true),
        // each call edits the in-memory copy again
        "rename" | "extract" | "inline" | "apply_quick_fix" => (false, false, false),
        // a second save of the same file is refused, so it adds nothing
        "save" => (false, true, true),
        // the spec defaults: assume the worst for a tool not listed here
        _ => (false, true, false),
    };
    json!({
        "readOnlyHint": read_only,
        "destructiveHint": destructive,
        "idempotentHint": idempotent,
        "openWorldHint": false,
    })
}
