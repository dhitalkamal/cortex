//! Minimal blocking stdio lsp client for rust-analyzer.
//!
//! The scored repos are untrusted code, so the server is started with build
//! scripts, proc macros and flycheck all off, and positions are negotiated to
//! utf-8 so columns line up with cortex byte columns.

mod wire;
pub use wire::{
    encode_message, is_retryable, parse_locations, path_to_uri, read_message, uri_to_path,
};

use crate::model::RawLoc;
use serde_json::{json, Value};
use std::io::{self, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub struct LspClient {
    child: Child,
    stdin: ChildStdin,
    // a reader thread feeds this so waits can honor a deadline
    rx: Receiver<io::Result<Value>>,
    next_id: u64,
    options: Value,
}

fn other(msg: impl Into<String>) -> io::Error {
    io::Error::other(msg.into())
}

fn server_options() -> Value {
    json!({
        "cargo": {"buildScripts": {"enable": false}},
        "procMacro": {"enable": false},
        "checkOnSave": false,
        "check": {"command": "check"},
        "cachePriming": {"enable": true}
    })
}

impl LspClient {
    pub fn start_rust_analyzer(root: &Path, timeout: Duration) -> io::Result<Self> {
        let mut child = Command::new("rust-analyzer")
            .current_dir(root)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let stdin = child.stdin.take().ok_or_else(|| other("no child stdin"))?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| other("no child stdout"))?;
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            loop {
                let msg = read_message(&mut r);
                let done = msg.is_err();
                if tx.send(msg).is_err() || done {
                    break;
                }
            }
        });
        let mut c = LspClient {
            child,
            stdin,
            rx,
            next_id: 1,
            options: server_options(),
        };
        let deadline = Instant::now() + timeout;
        if let Err(e) = c.handshake(root, deadline) {
            let _ = c.child.kill();
            let _ = c.child.wait();
            return Err(e);
        }
        Ok(c)
    }

    fn handshake(&mut self, root: &Path, deadline: Instant) -> io::Result<()> {
        let init = json!({
            "processId": std::process::id(),
            "rootUri": path_to_uri(root),
            "workspaceFolders": [{"uri": path_to_uri(root), "name": "root"}],
            "capabilities": {
                "general": {"positionEncodings": ["utf-8"]},
                "experimental": {"serverStatusNotification": true},
                "window": {"workDoneProgress": true},
                "workspace": {"configuration": true}
            },
            "initializationOptions": self.options.clone(),
        });
        let res = self.request_until("initialize", init, deadline)?;
        let enc = res["capabilities"]["positionEncoding"].as_str();
        if enc != Some("utf-8") {
            return Err(other(format!(
                "server did not accept utf-8 positions (got {enc:?})"
            )));
        }
        self.notify("initialized", json!({}))?;
        self.wait_quiescent(deadline)
    }

    fn send(&mut self, msg: &Value) -> io::Result<()> {
        self.stdin.write_all(&encode_message(msg))?;
        self.stdin.flush()
    }

    fn notify(&mut self, method: &str, params: Value) -> io::Result<()> {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
    }

    fn next_msg(&mut self, deadline: Instant) -> io::Result<Value> {
        let left = deadline.saturating_duration_since(Instant::now());
        match self.rx.recv_timeout(left) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "lsp wait timed out",
            )),
            Err(RecvTimeoutError::Disconnected) => Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "lsp server exited",
            )),
        }
    }

    // answers server-to-client requests; returns true if msg was one
    fn answer_server_request(&mut self, msg: &Value) -> io::Result<bool> {
        let (Some(id), Some(method)) = (msg.get("id"), msg.get("method").and_then(Value::as_str))
        else {
            return Ok(false);
        };
        let result = if method == "workspace/configuration" {
            let n = msg["params"]["items"].as_array().map_or(1, Vec::len);
            Value::Array(vec![self.options.clone(); n])
        } else {
            Value::Null
        };
        self.send(&json!({"jsonrpc": "2.0", "id": id, "result": result}))?;
        Ok(true)
    }

    fn request_until(
        &mut self,
        method: &str,
        params: Value,
        deadline: Instant,
    ) -> io::Result<Value> {
        let id = self.next_id;
        self.next_id += 1;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
        loop {
            let msg = self.next_msg(deadline)?;
            if self.answer_server_request(&msg)? {
                continue;
            }
            if msg.get("method").is_none() && msg.get("id") == Some(&json!(id)) {
                if let Some(err) = msg.get("error") {
                    // Interrupted marks "send it again" for request()
                    let kind = if is_retryable(err) {
                        io::ErrorKind::Interrupted
                    } else {
                        io::ErrorKind::Other
                    };
                    return Err(io::Error::new(kind, format!("{method} failed: {err}")));
                }
                return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
            }
        }
    }

    fn request(&mut self, method: &str, params: Value) -> io::Result<Value> {
        // no per-request timeout by design; a dead child surfaces as eof
        let far = Instant::now() + Duration::from_secs(60 * 60 * 24);
        let mut attempt = 0;
        loop {
            match self.request_until(method, params.clone(), far) {
                Err(e) if e.kind() == io::ErrorKind::Interrupted && attempt < 10 => {
                    attempt += 1;
                    std::thread::sleep(Duration::from_millis(100 * attempt));
                }
                r => return r,
            }
        }
    }

    fn wait_quiescent(&mut self, deadline: Instant) -> io::Result<()> {
        loop {
            let msg = self.next_msg(deadline)?;
            if self.answer_server_request(&msg)? {
                continue;
            }
            if msg.get("method").and_then(Value::as_str) != Some("experimental/serverStatus") {
                continue;
            }
            let p = &msg["params"];
            if p["health"].as_str() != Some("ok") {
                eprintln!(
                    "rust-analyzer health={} message={}",
                    p["health"], p["message"]
                );
            }
            if p["quiescent"].as_bool() == Some(true) {
                return Ok(());
            }
        }
    }

    pub fn open(&mut self, abs_path: &Path, text: &str) -> io::Result<()> {
        self.notify(
            "textDocument/didOpen",
            json!({"textDocument": {
                "uri": path_to_uri(abs_path),
                "languageId": "rust",
                "version": 1,
                "text": text
            }}),
        )
    }

    pub fn definition(
        &mut self,
        abs_path: &Path,
        line0: u32,
        char0: u32,
    ) -> io::Result<Vec<RawLoc>> {
        let params = json!({
            "textDocument": {"uri": path_to_uri(abs_path)},
            "position": {"line": line0, "character": char0}
        });
        Ok(parse_locations(
            &self.request("textDocument/definition", params)?,
        ))
    }

    pub fn references(
        &mut self,
        abs_path: &Path,
        line0: u32,
        char0: u32,
    ) -> io::Result<Vec<RawLoc>> {
        let params = json!({
            "textDocument": {"uri": path_to_uri(abs_path)},
            "position": {"line": line0, "character": char0},
            "context": {"includeDeclaration": false}
        });
        Ok(parse_locations(
            &self.request("textDocument/references", params)?,
        ))
    }

    pub fn shutdown(mut self) -> io::Result<()> {
        let far = Instant::now() + Duration::from_secs(5);
        // a failed shutdown request still falls through to exit and kill
        let _ = self.request_until("shutdown", Value::Null, far);
        let _ = self.notify("exit", Value::Null);
        let end = Instant::now() + Duration::from_secs(5);
        while Instant::now() < end {
            if self.child.try_wait()?.is_some() {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        self.child.kill()?;
        self.child.wait()?;
        Ok(())
    }
}
