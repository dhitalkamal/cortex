//! Dispatch for the edit tools (quick_fixes, apply_quick_fix, rename,
//! extract, inline), split out of `Server::dispatch`.

use serde_json::Value;

use super::{edit_result, Server};
use crate::args::{num_arg, str_arg, validate_identifier, validate_range};
use crate::format::pretty;

impl Server {
    /// Run an edit tool, or `None` when `name` is not one of them.
    pub(super) fn dispatch_edits(
        &mut self,
        name: &str,
        args: &Value,
    ) -> Option<Result<String, String>> {
        Some(match name {
            "quick_fixes" | "apply_quick_fix" | "rename" | "extract" | "inline" => {
                self.edit_tool(name, args)
            }
            _ => return None,
        })
    }

    fn edit_tool(&mut self, name: &str, args: &Value) -> Result<String, String> {
        match name {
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
            _ => unreachable!("dispatch_edits only forwards edit tools"),
        }
    }
}
