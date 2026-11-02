use std::collections::HashMap;

use cortex_agent::Agent;
use cortex_core::FileId;
use serde_json::{json, Value};

use crate::compact::{render_context, render_defs, render_dependencies, render_locations};
use crate::format::{pretty, Format};
use crate::schema::tool_schemas;
use crate::scope;

/// A minimal MCP server over JSON-RPC. Holds the engine (via `Agent`) and a
/// path→file map so tools can address files by path.
pub struct Server {
    agent: Agent,
    files: HashMap<String, FileId>,
    /// root given to load_project, used to relativize output paths
    root: Option<String>,
    /// where load_project writes the manifest; None resolves per project root
    cache_dir: Option<std::path::PathBuf>,
}

impl Server {
    pub fn new() -> Self {
        Self {
            agent: Agent::new(),
            files: HashMap::new(),
            root: None,
            cache_dir: crate::cache::default_cache_dir(),
        }
    }

    /// Inject the manifest cache dir, used verbatim. Only tests call it
    /// today, so the bin build sees it as dead code.
    #[allow(dead_code)]
    pub fn with_cache_dir(mut self, dir: std::path::PathBuf) -> Self {
        self.cache_dir = Some(dir);
        self
    }

    // best effort: a manifest failure is noted on stderr, never fails load_project.
    // manifest.json is also the record of what CODEMAP.md reflects, so once a
    // CODEMAP.md exists it is left alone here: overwriting it with the current
    // state would make a stale CODEMAP.md look fresh. Only codemap rewrites it.
    fn write_manifest(&self, root: &str) {
        let root = std::path::Path::new(root);
        let dir = crate::cache::resolve(self.cache_dir.as_ref(), root);
        if dir.join("CODEMAP.md").exists() {
            return;
        }
        let result = cortex_agent::manifest::Manifest::build(root).and_then(|m| m.write(&dir));
        if let Err(e) = result {
            eprintln!("cortex-mcp: manifest not written: {e}");
        }
    }

    /// Handle one JSON-RPC message. Returns a response, or `None` for
    /// notifications (which get no reply).
    pub fn handle(&mut self, req: &Value) -> Option<Value> {
        let id = req.get("id").cloned();
        let method = req.get("method").and_then(Value::as_str).unwrap_or("");
        match method {
            "initialize" => Some(result(
                id,
                json!({
                    "protocolVersion": "2024-11-05",
                    "capabilities": { "tools": {} },
                    "serverInfo": { "name": "cortex", "version": env!("CARGO_PKG_VERSION") }
                }),
            )),
            "tools/list" => Some(result(id, json!({ "tools": tool_schemas() }))),
            "tools/call" => Some(self.call(id, req)),
            "ping" => Some(result(id, json!({}))),
            m if m.starts_with("notifications/") => None,
            _ => id.map(|id| error(Some(id), -32601, "method not found")),
        }
    }

    fn call(&mut self, id: Option<Value>, req: &Value) -> Value {
        let params = req.get("params").cloned().unwrap_or_else(|| json!({}));
        let name = params.get("name").and_then(Value::as_str).unwrap_or("");
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        match self.dispatch(name, &args) {
            Ok(text) => result(id, tool_text(text, false)),
            Err(msg) => result(id, tool_text(msg, true)),
        }
    }

    fn dispatch(&mut self, name: &str, args: &Value) -> Result<String, String> {
        match name {
            "open_file" => {
                let path = str_arg(args, "path")?;
                let text = str_arg(args, "text")?;
                let id = self.agent.open(&path, &text);
                self.files.insert(path.clone(), id);
                Ok(format!("opened {path}"))
            }
            "load_project" => {
                let root = str_arg(args, "root")?;
                let n = self.agent.load_project(&root);
                self.root = Some(root.clone());
                self.write_manifest(&root);
                Ok(format!("loaded {n} files from {root}"))
            }
            "codemap" => crate::cache::codemap_tool(
                &mut self.agent,
                self.root.as_deref(),
                self.cache_dir.as_ref(),
            ),
            "outline" => scope::outline(args, self.root.as_deref(), self.agent.outline()),
            "overview" => scope::overview(args, self.root.as_deref(), self.agent.overview()),
            "dependencies" => {
                let fmt = Format::parse(args)?;
                let v = self.agent.dependencies(self.file(args)?);
                Ok(fmt.render(&v, || render_dependencies(self.root.as_deref(), &v)))
            }
            "diagnostics" => {
                scope::diagnostics(args, self.root.as_deref(), self.agent.diagnostics())
            }
            "quick_fixes" => {
                let f = self.file(args)?;
                let name = str_arg(args, "symbol")?;
                Ok(pretty(&self.agent.quick_fixes(f, &name)))
            }
            "apply_quick_fix" => {
                let f = self.file(args)?;
                let name = str_arg(args, "symbol")?;
                Ok(pretty(&self.agent.apply_quick_fix(f, &name)))
            }
            "context" => {
                let fmt = Format::parse(args)?;
                let (f, b) = self.at(args)?;
                let c = self
                    .agent
                    .context(f, b)
                    .ok_or_else(|| "symbol not found".to_string())?;
                Ok(fmt.render(&c, || render_context(self.root.as_deref(), &c)))
            }
            "find_usages" => {
                let fmt = Format::parse(args)?;
                let (f, b) = self.at(args)?;
                let v = self.agent.find_usages(f, b);
                Ok(fmt.render(&v, || render_locations(self.root.as_deref(), &v)))
            }
            "callers" => {
                let fmt = Format::parse(args)?;
                let f = self.file(args)?;
                let v = self.agent.callers(f, &str_arg(args, "symbol")?);
                Ok(fmt.render(&v, || render_defs(self.root.as_deref(), &v)))
            }
            "callees" => {
                let fmt = Format::parse(args)?;
                let f = self.file(args)?;
                let v = self.agent.callees(f, &str_arg(args, "symbol")?);
                Ok(fmt.render(&v, || render_defs(self.root.as_deref(), &v)))
            }
            "methods" => Ok(pretty(&self.agent.methods(&str_arg(args, "name")?))),
            "subtypes" => Ok(pretty(&self.agent.subtypes(&str_arg(args, "name")?))),
            "supertypes" => Ok(pretty(&self.agent.supertypes(&str_arg(args, "name")?))),
            "goto_definition" => {
                let fmt = Format::parse(args)?;
                let (f, b) = self.at(args)?;
                let v = self.agent.goto_definition(f, b);
                Ok(fmt.render(&v, || render_locations(self.root.as_deref(), &v)))
            }
            "rename" => {
                let (f, b) = self.at(args)?;
                let to = str_arg(args, "new_name")?;
                validate_identifier(&to)?;
                Ok(pretty(&self.agent.rename(f, b, &to)))
            }
            "extract" => {
                let f = self.file(args)?;
                let start = num_arg(args, "start")?;
                let end = num_arg(args, "end")?;
                let name = str_arg(args, "name")?;
                validate_identifier(&name)?;
                validate_range(&self.agent.source(f), start, end)?;
                Ok(pretty(&self.agent.extract_function(f, start, end, &name)))
            }
            "inline" => {
                let f = self.file(args)?;
                let byte = num_arg(args, "byte")?;
                Ok(pretty(&self.agent.inline_variable(f, byte)))
            }
            "source" => Ok(self.agent.source(self.file(args)?)),
            other => Err(format!("unknown tool: {other}")),
        }
    }

    fn file(&self, args: &Value) -> Result<FileId, String> {
        let path = str_arg(args, "path")?;
        // hand-opened files live in `self.files`; project-loaded ones are known
        // only to the engine, so fall back to its id lookup.
        self.files
            .get(&path)
            .copied()
            .or_else(|| self.agent.id_of(&path))
            .ok_or_else(|| format!("file not open: {path}"))
    }

    fn at(&self, args: &Value) -> Result<(FileId, usize), String> {
        let file = self.file(args)?;
        let symbol = str_arg(args, "symbol")?;
        let path = str_arg(args, "path")?;
        let line = opt_num_arg(args, "line");
        let byte = self
            .agent
            .locate_use(file, &symbol, line)
            .ok_or_else(|| match line {
                Some(l) => format!("no symbol named {symbol} on line {l} of {path}"),
                None => format!("no symbol named {symbol} in {path}"),
            })?;
        Ok((file, byte))
    }
}

impl Default for Server {
    fn default() -> Self {
        Self::new()
    }
}

/// An optional number argument; absent or not a number is `None`.
fn opt_num_arg(args: &Value, key: &str) -> Option<usize> {
    args.get(key).and_then(Value::as_u64).map(|n| n as usize)
}

fn num_arg(args: &Value, key: &str) -> Result<usize, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .ok_or_else(|| format!("missing number argument: {key}"))
}

fn str_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("missing argument: {key}"))
}

/// Reject a byte range that would panic when sliced: empty/inverted,
/// past the end of the file, or landing mid-character in a multi-byte
/// UTF-8 sequence. Checked against the file's current text before the
/// range ever reaches the engine's slicing code.
fn validate_range(src: &str, start: usize, end: usize) -> Result<(), String> {
    if start >= end || end > src.len() {
        return Err(format!(
            "invalid range {start}..{end}: start must be less than end and within the file ({} bytes)",
            src.len()
        ));
    }
    if !src.is_char_boundary(start) || !src.is_char_boundary(end) {
        return Err(format!(
            "invalid range {start}..{end}: offsets must fall on a UTF-8 character boundary"
        ));
    }
    Ok(())
}

/// Reject a rename/extract target that isn't a valid identifier - empty,
/// or containing whitespace or other characters that would splice into
/// broken code silently.
fn validate_identifier(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let starts_ok = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_');
    let rest_ok = chars.all(|c| c.is_alphanumeric() || c == '_');
    if starts_ok && rest_ok {
        Ok(())
    } else {
        Err(format!("invalid identifier: {name:?}"))
    }
}

fn result(id: Option<Value>, res: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": res })
}

fn error(id: Option<Value>, code: i32, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

fn tool_text(text: String, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": text }], "isError": is_error })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(server: &mut Server, path: &str, text: &str) {
        server
            .dispatch("open_file", &json!({ "path": path, "text": text }))
            .unwrap();
    }

    #[test]
    fn extract_rejects_non_char_boundary_offsets_without_panicking() {
        let mut server = Server::new();
        // "fn f(){ aé }" - é spans bytes 9..11; end=10 lands mid-character.
        // This exact input used to crash the whole process.
        open(&mut server, "e.rs", "fn f(){ aé }");

        let err = server
            .dispatch(
                "extract",
                &json!({ "path": "e.rs", "start": 8, "end": 10, "name": "go" }),
            )
            .expect_err("non-char-boundary offsets must be rejected, not silently accepted");

        assert!(err.contains("character boundary"), "{err}");
    }

    #[test]
    fn extract_rejects_empty_name() {
        let mut server = Server::new();
        open(&mut server, "e.rs", "fn f() { 1 + 1; }\n");

        let err = server
            .dispatch(
                "extract",
                &json!({ "path": "e.rs", "start": 9, "end": 14, "name": "" }),
            )
            .expect_err("empty extract name must be rejected");
        assert!(err.contains("invalid identifier"), "{err}");
    }

    #[test]
    fn rename_rejects_name_with_whitespace() {
        let mut server = Server::new();
        open(
            &mut server,
            "e.rs",
            "fn helper() {}\nfn main() { helper(); }\n",
        );

        let err = server
            .dispatch(
                "rename",
                &json!({ "path": "e.rs", "symbol": "helper", "new_name": "a b" }),
            )
            .expect_err("rename target with whitespace must be rejected");
        assert!(err.contains("invalid identifier"), "{err}");
    }

    #[test]
    fn rename_rejects_empty_name() {
        let mut server = Server::new();
        open(
            &mut server,
            "e.rs",
            "fn helper() {}\nfn main() { helper(); }\n",
        );

        let err = server
            .dispatch(
                "rename",
                &json!({ "path": "e.rs", "symbol": "helper", "new_name": "" }),
            )
            .expect_err("empty rename target must be rejected");
        assert!(err.contains("invalid identifier"), "{err}");
    }

    #[test]
    fn extract_with_valid_char_boundary_offsets_still_works() {
        let mut server = Server::new();
        open(&mut server, "e.rs", "fn f(){ aé }");

        // start=8 (before 'a'), end=11 (right after the 2-byte é) are both
        // valid boundaries - this must keep working after the fix.
        let ok = server.dispatch(
            "extract",
            &json!({ "path": "e.rs", "start": 8, "end": 11, "name": "go" }),
        );
        assert!(ok.is_ok(), "{ok:?}");
    }
}

#[cfg(test)]
#[path = "server_tests.rs"]
mod compact_tests;

#[cfg(test)]
#[path = "server_tests_views.rs"]
mod view_tests;

#[cfg(test)]
#[path = "server_tests_map.rs"]
mod map_tests;

#[cfg(test)]
#[path = "server_tests_card.rs"]
mod card_tests;

#[cfg(test)]
#[path = "server_tests_format.rs"]
mod format_tests;

#[cfg(test)]
#[path = "server_tests_guard.rs"]
mod guard_tests;

#[cfg(test)]
#[path = "server_tests_deps.rs"]
mod deps_tests;

#[cfg(test)]
#[path = "server_tests_golden.rs"]
mod golden_tests;

#[cfg(test)]
#[path = "server_tests_manifest.rs"]
mod manifest_tests;

#[cfg(test)]
#[path = "server_tests_codemap.rs"]
mod codemap_tests;

#[cfg(test)]
#[path = "server_tests_codemap_fresh.rs"]
mod codemap_fresh_tests;

#[cfg(test)]
#[path = "server_tests_codemap_det.rs"]
mod codemap_det_tests;

#[cfg(test)]
#[path = "server_tests_manifest_corrupt.rs"]
mod manifest_corrupt_tests;

#[cfg(test)]
#[path = "server_tests_langguard.rs"]
mod langguard_tests;

#[cfg(test)]
#[path = "server_tests_scope.rs"]
mod scope_tests;

#[cfg(test)]
#[path = "server_tests_scope_guard.rs"]
mod scope_guard_tests;

#[cfg(test)]
#[path = "server_tests_codemap_session.rs"]
mod codemap_session_tests;

#[cfg(test)]
#[path = "server_tests_graph_html.rs"]
mod graph_html_tests;

#[cfg(test)]
#[path = "server_tests_lookup.rs"]
mod lookup_tests;
