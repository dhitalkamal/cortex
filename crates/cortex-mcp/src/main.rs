//! Cortex MCP server: exposes the AI-native engine API as MCP tools over
//! newline-delimited JSON-RPC 2.0 on stdio. Logs go to stderr; stdout carries
//! only protocol messages.

use std::io::{self, BufRead, Write};

mod cache;
mod compact;
mod format;
mod schema;
mod server;

use server::Server;

fn main() {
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
