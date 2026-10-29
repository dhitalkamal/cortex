//! One-shot `codemap <root>` mode: refresh the cache files, no JSON-RPC loop.

use serde_json::{Value, json};

use crate::server::Server;

const USAGE: &str = "usage: cortex-mcp codemap <root>";

// run one tool through the server's own handler, returning its text or error text
fn call_tool(server: &mut Server, name: &str, args: Value) -> Result<String, String> {
    let req = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "tools/call",
        "params": { "name": name, "arguments": args },
    });
    let resp = server
        .handle(&req)
        .ok_or_else(|| format!("{name}: no response"))?;
    let result = resp.get("result").ok_or_else(|| format!("{name} failed"))?;
    let text = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_string();
    if result.get("isError").and_then(Value::as_bool) == Some(true) {
        return Err(text);
    }
    Ok(text)
}

/// Run the codemap mode with the args after the subcommand. Returns the
/// CODEMAP.md path to print, or a lowercase error message.
pub fn run_codemap(args: &[String]) -> Result<String, String> {
    let root = args.first().ok_or_else(|| USAGE.to_string())?;
    if !std::path::Path::new(root).is_dir() {
        return Err(format!("root is not a directory: {root}"));
    }
    let mut server = Server::new();
    // load_project writes manifest.json only until a CODEMAP.md exists; codemap
    // writes CODEMAP.md and keeps manifest.json in step with it
    call_tool(&mut server, "load_project", json!({ "root": root }))?;
    let out = call_tool(&mut server, "codemap", json!({}))?;
    // first line is the path, the rest is a summary the CLI drops
    Ok(out.lines().next().unwrap_or("").to_string())
}
