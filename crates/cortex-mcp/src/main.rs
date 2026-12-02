//! Cortex MCP server: exposes the AI-native engine API as MCP tools over
//! newline-delimited JSON-RPC 2.0 on stdio. Logs go to stderr; stdout carries
//! only protocol messages.

use std::io::{self, BufRead, Write};

mod args;
mod cache;
mod cache_report;
mod cli;
mod compact;
mod compact_affected;
mod compact_explain;
mod compact_flow;
mod compact_path;
mod format;
mod http_links;
mod map_export;
mod protocol;
mod schema;
mod scope;
mod server;
mod tool_hints;

use server::Server;

/// the single line printed by `--version`. the commit comes from the build
/// environment and falls back to "unknown" when it was not exported.
fn version_line() -> String {
    let commit = option_env!("CORTEX_GIT_COMMIT").unwrap_or("unknown");
    format!("cortex-mcp {} ({commit})", env!("CARGO_PKG_VERSION"))
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // handled before codemap dispatch and before stdin is touched
    if matches!(args.first().map(String::as_str), Some("--version" | "-V")) {
        println!("{}", version_line());
        return;
    }
    if let Some(flag) = args.first().filter(|a| a.starts_with('-')) {
        eprintln!("cortex-mcp: unknown option {flag}");
        eprintln!("usage: cortex-mcp [--version | -V | codemap <root>]");
        std::process::exit(2);
    }
    if args.first().map(String::as_str) == Some("codemap") {
        match cli::run_codemap(&args[1..]) {
            Ok(path) => println!("{path}"),
            Err(msg) => {
                eprintln!("cortex-mcp: {msg}");
                std::process::exit(1);
            }
        }
        return;
    }
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    let mut server = Server::new();

    for line in stdin.lock().lines() {
        let line = match line {
            Ok(l) => l,
            Err(_) => break,
        };
        if line.trim().is_empty() {
            continue;
        }
        let request = match serde_json::from_str(&line) {
            Ok(value) => value,
            Err(e) => {
                eprintln!("cortex-mcp: invalid JSON-RPC: {e}");
                continue;
            }
        };
        if let Some(response) = server.handle(&request) {
            if writeln!(stdout, "{}", serde_json::to_string(&response).unwrap()).is_err() {
                break;
            }
            let _ = stdout.flush();
        }
    }
}
