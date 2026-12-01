use std::collections::HashMap;

use cortex_agent::Agent;
use cortex_core::FileId;
use serde_json::{json, Value};

use crate::args::{num_arg, opt_num_arg, str_arg, validate_identifier, validate_range};
use crate::compact::{
    normalize_abs, normalize_rel, render_context, render_defs, render_dependencies,
    render_locations,
};
use crate::format::{pretty, Format};
use crate::protocol::negotiate;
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
                    "protocolVersion": negotiate(
                        req.pointer("/params/protocolVersion").and_then(Value::as_str)
                    ),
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
                // checked here: the engine panics on a language it cannot parse
                let supported =
                    cortex_core::lang::Lang::from_path(&path).is_some_and(|l| l.is_supported());
                if !supported {
                    return Err(format!(
                        "{path}: language not supported; cortex supports {}",
                        cortex_core::lang::SUPPORTED
                    ));
                }
                // the key the project loaded the file under, so reopening a
                // loaded file replaces it instead of adding a second copy
                let key = self.open_key(&path);
                let id = self.agent.open(&key, &text);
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
            "affected" => {
                crate::compact_affected::affected_tool(&self.agent, self.root.as_deref(), args)
            }
            "explain" => {
                crate::compact_explain::explain_tool(&self.agent, self.root.as_deref(), args)
            }
            "path" => crate::compact_path::path_tool(&self.agent, self.root.as_deref(), args),
            "flow" => crate::compact_flow::flow_tool(&self.agent, self.root.as_deref(), args),
            "codemap" => crate::cache::codemap_tool(
                &mut self.agent,
                self.root.as_deref(),
                self.cache_dir.as_ref(),
            ),
            "map_export" => crate::map_export::map_export_tool(
                args,
                self.root.as_deref(),
                self.cache_dir.as_ref(),
            ),
            "map_page" => {
                crate::cache::map_page_tool(self.root.as_deref(), self.cache_dir.as_ref())
            }
            "map_report" => crate::cache_report::map_report_tool(
                args,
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
                Ok(edit_result(self.agent.apply_quick_fix(f, &name)))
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
                let why = self.agent.reached_at(f, b);
                Ok(fmt.render(&v, || {
                    let text = render_locations(self.root.as_deref(), &v);
                    match (v.is_empty(), why) {
                        (true, Some(why)) => format!("{text} (reached implicitly: {why})"),
                        _ => text,
                    }
                }))
            }
            "callers" => {
                let fmt = Format::parse(args)?;
                let f = self.file(args)?;
                let line = opt_num_arg(args, "line");
                let v = self.agent.callers_at(f, &str_arg(args, "symbol")?, line);
                Ok(fmt.render(&v, || render_defs(self.root.as_deref(), &v)))
            }
            "callees" => {
                let fmt = Format::parse(args)?;
                let f = self.file(args)?;
                let line = opt_num_arg(args, "line");
                let v = self.agent.callees_at(f, &str_arg(args, "symbol")?, line);
                Ok(fmt.render(&v, || render_defs(self.root.as_deref(), &v)))
            }
            "methods" | "subtypes" | "supertypes" => {
                let fmt = Format::parse(args)?;
                let ty = str_arg(args, "name")?;
                let v = match name {
                    "methods" => self.agent.methods(&ty),
                    "subtypes" => self.agent.subtypes(&ty),
                    _ => self.agent.supertypes(&ty),
                };
                Ok(fmt.render(&v, || render_defs(self.root.as_deref(), &v)))
            }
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
                Ok(edit_result(self.agent.rename(f, b, &to)))
            }
            "extract" => {
                let f = self.file(args)?;
                let start = num_arg(args, "start")?;
                let end = num_arg(args, "end")?;
                let name = str_arg(args, "name")?;
                validate_identifier(&name)?;
                validate_range(&self.agent.source(f), start, end)?;
                if let Some(why) = self.agent.extract_blocker(f, start, end) {
                    return Err(format!("cannot extract: {why}"));
                }
                Ok(edit_result(
                    self.agent.extract_function(f, start, end, &name),
                ))
            }
            "inline" => {
                let f = self.file(args)?;
                let byte = num_arg(args, "byte")?;
                Ok(edit_result(self.agent.inline_variable(f, byte)))
            }
            "source" => Ok(self.agent.source(self.file(args)?)),
            "save" => self.save(args),
            "http_links" => crate::http_links::run(&self.agent, args),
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
            .or_else(|| self.agent.id_of(&self.under_root(&path)?))
            .or_else(|| self.agent.id_of(&normalize_abs(&path)?))
            .ok_or_else(|| format!("file not open: {path}"))
    }

    /// Where open_file registers `path`: a relative path under the loaded
    /// root, an absolute one with `.` and `..` folded out. Without a project
    /// a relative path is kept as given.
    fn open_key(&self, path: &str) -> String {
        self.under_root(path)
            .or_else(|| normalize_abs(path))
            .unwrap_or_else(|| path.to_string())
    }

    /// A relative `path` joined onto the load_project root, the same base the
    /// tools print paths relative to. `None` for an absolute path or no root.
    fn under_root(&self, path: &str) -> Option<String> {
        let root = self.root.as_deref()?;
        if std::path::Path::new(path).is_absolute() {
            return None;
        }
        let rel = normalize_rel(path)?;
        Some(format!("{}/{rel}", root.trim_end_matches(['/', '\\'])))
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

/// An edit tool's result. The engine is a VFS: an edit changes cortex's
/// in-memory copy only, so the result says so instead of a bare `applied`
/// a caller would read as "the file changed".
fn edit_result(report: cortex_agent::EditReport) -> String {
    let mut v = serde_json::to_value(&report).unwrap_or_default();
    if let Some(obj) = v.as_object_mut() {
        obj.insert("on_disk".into(), json!(false));
        let note = match report.unverified_uses.len() {
            0 => EDIT_NOTE.to_string(),
            n => format!(
                "{EDIT_NOTE}. {n} receiver call(s) may reach the renamed symbol but their \
                 receiver type is unknown: they were NOT renamed (see unverified_uses), check each"
            ),
        };
        obj.insert("note".into(), json!(note));
    }
    pretty(&v)
}

const EDIT_NOTE: &str =
    "in memory only: the file on disk is unchanged; review it with source, then write it with save";

impl Default for Server {
    fn default() -> Self {
        Self::new()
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

// the save tool, kept apart from dispatch so this file stays small
#[path = "server_save.rs"]
mod save;

#[cfg(test)]
#[path = "server_tests_validate.rs"]
mod validate_tests;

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
#[path = "server_tests_map_report.rs"]
mod map_report_tests;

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

#[cfg(test)]
#[path = "server_tests_extract.rs"]
mod extract_tests;

#[cfg(test)]
#[path = "server_tests_edits.rs"]
mod edits_tests;

#[cfg(test)]
#[path = "server_tests_callline.rs"]
mod callline_tests;

#[cfg(test)]
#[path = "server_tests_open.rs"]
mod open_tests;

#[cfg(test)]
#[path = "server_tests_save.rs"]
mod save_tests;

#[cfg(test)]
#[path = "server_tests_unsupported.rs"]
mod unsupported_tests;

#[cfg(test)]
#[path = "server_tests_rename_unverified.rs"]
mod rename_unverified_tests;

#[cfg(test)]
#[path = "server_tests_protocol.rs"]
mod protocol_tests;

#[cfg(test)]
#[path = "server_tests_map_export.rs"]
mod map_export_tests;

#[cfg(test)]
#[path = "server_tests_map_page.rs"]
mod map_page_tests;

#[cfg(test)]
#[path = "server_tests_flow.rs"]
mod flow_tests;

#[cfg(test)]
#[path = "server_tests_explain.rs"]
mod explain_tests;

#[cfg(test)]
#[path = "server_tests_path.rs"]
mod path_tests;

#[cfg(test)]
#[path = "server_tests_affected.rs"]
mod affected_tests;

#[cfg(test)]
#[path = "server_tests_http.rs"]
mod http_tests;

#[cfg(test)]
#[path = "server_tests_http_junk.rs"]
mod http_junk_tests;

#[cfg(test)]
#[path = "server_tests_http_host.rs"]
mod http_host_tests;
