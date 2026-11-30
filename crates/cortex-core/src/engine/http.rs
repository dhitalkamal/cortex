//! Engine side of http call detection: hands each loaded file's text and
//! tree to its language's detector, then orders the result.

use super::Engine;
use crate::http::{detect_go, detect_js, detect_py, HttpCall, Unit};
use crate::lang::Lang;

impl Engine {
    /// Every outgoing http call in the loaded files, ordered by path, line
    /// and column so the same project always gives the same list.
    pub fn http_calls(&self) -> Vec<HttpCall> {
        let units = |keep: fn(Lang) -> bool| -> Vec<Unit> {
            self.ids
                .iter()
                .filter_map(|(path, id)| {
                    let file = self.files.get(id)?;
                    keep(file.lang).then(|| Unit {
                        path: path.clone(),
                        text: file.rope.to_string(),
                        tree: file.tree.clone(),
                    })
                })
                .collect()
        };
        let mut calls = detect_js(&units(|l| {
            matches!(l, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
        }));
        calls.extend(detect_py(&units(|l| l == Lang::Python)));
        calls.extend(detect_go(&units(|l| l == Lang::Go)));
        calls.sort_by(|a, b| (&a.path, a.line, a.column).cmp(&(&b.path, b.line, b.column)));
        calls
    }
}
