//! Engine side of http detection: hands each loaded file's text and tree to
//! its language's detector, then orders the result.

use super::Engine;
use crate::http::{
    detect_go, detect_js, detect_next, detect_py, detect_routes_go, detect_routes_js,
    detect_routes_py, HttpCall, HttpRoute, Unit,
};
use crate::lang::Lang;

impl Engine {
    fn http_units(&self, keep: fn(Lang) -> bool) -> Vec<Unit> {
        let mut units: Vec<Unit> = self
            .ids
            .iter()
            .filter_map(|(path, id)| {
                let file = self.files.get(id)?;
                keep(file.lang).then(|| Unit {
                    path: path.clone(),
                    text: file.rope.to_string(),
                    tree: file.tree.clone(),
                })
            })
            .collect();
        units.sort_by(|a, b| a.path.cmp(&b.path));
        units
    }

    /// Every outgoing http call in the loaded files, ordered by path, line
    /// and column so the same project always gives the same list.
    pub fn http_calls(&self) -> Vec<HttpCall> {
        let mut calls = detect_js(&self.http_units(is_js));
        calls.extend(detect_py(&self.http_units(|l| l == Lang::Python)));
        calls.extend(detect_go(&self.http_units(|l| l == Lang::Go)));
        calls.sort_by(|a, b| (&a.path, a.line, a.column).cmp(&(&b.path, b.line, b.column)));
        calls
    }

    /// Every route the loaded files register, mounts applied, ordered by
    /// path, line and column. Routes sharing a position keep their order of
    /// registration (a chained `.get().post()`).
    pub fn http_routes(&self) -> Vec<HttpRoute> {
        let js = self.http_units(is_js);
        let mut routes = detect_routes_js(&js);
        routes.extend(detect_next(&js));
        routes.extend(detect_routes_py(&self.http_units(|l| l == Lang::Python)));
        routes.extend(detect_routes_go(&self.http_units(|l| l == Lang::Go)));
        routes.sort_by(|a, b| (&a.path, a.line, a.column).cmp(&(&b.path, b.line, b.column)));
        // identical routes can come from one handler mounted twice; only
        // routes at the same position can be equal, and a chained
        // registration may interleave them
        let mut out: Vec<HttpRoute> = Vec::with_capacity(routes.len());
        for r in routes {
            let seen = out
                .iter()
                .rev()
                .take_while(|o| (&o.path, o.line, o.column) == (&r.path, r.line, r.column))
                .any(|o| *o == r);
            if !seen {
                out.push(r);
            }
        }
        out
    }
}

fn is_js(lang: Lang) -> bool {
    matches!(lang, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
}
