//! Dispatch for the map, graph and project-view tools (affected, explain,
//! path, flow, codemap, map_*, outline, overview, dependencies,
//! diagnostics, http_links), split out of `Server::dispatch`.

use serde_json::Value;

use super::Server;
use crate::compact::render_dependencies;
use crate::format::Format;
use crate::scope;

impl Server {
    /// Run a view tool, or `None` when `name` is not one of them so the
    /// caller falls through to the remaining tools.
    pub(super) fn dispatch_views(
        &mut self,
        name: &str,
        args: &Value,
    ) -> Option<Result<String, String>> {
        Some(match name {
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
            "dependencies" => self.dependencies_tool(args),
            "diagnostics" => {
                scope::diagnostics(args, self.root.as_deref(), self.agent.diagnostics())
            }
            "http_links" => crate::http_links::run(&self.agent, args),
            _ => return None,
        })
    }

    fn dependencies_tool(&self, args: &Value) -> Result<String, String> {
        let fmt = Format::parse(args)?;
        let v = self.agent.dependencies(self.file(args)?);
        Ok(fmt.render(&v, || render_dependencies(self.root.as_deref(), &v)))
    }
}
