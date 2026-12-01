//! The router packages a go file imports, by the local name each is bound to.

use super::routes_go_reg::Kind;
use super::{nodes_of_kind, text, Unit};

pub(super) struct Imports {
    pub(super) http: Option<String>,
    pub(super) gin: Option<String>,
    pub(super) chi: Option<String>,
}

impl Imports {
    pub(super) fn of(unit: &Unit) -> Self {
        Self {
            http: import_name(unit, &["net/http"], "http"),
            gin: import_name(unit, &["github.com/gin-gonic/gin"], "gin"),
            chi: import_name(
                unit,
                &["github.com/go-chi/chi", "github.com/go-chi/chi/v5"],
                "chi",
            ),
        }
    }

    pub(super) fn of_kind(&self, kind: Kind) -> Option<&str> {
        match kind {
            Kind::Std => self.http.as_deref(),
            Kind::Gin => self.gin.as_deref(),
            Kind::Chi => self.chi.as_deref(),
        }
    }
}

/// The local name an import path is bound to; a blank or dot import has none.
fn import_name(unit: &Unit, paths: &[&str], default: &str) -> Option<String> {
    for spec in nodes_of_kind(unit, "import_spec") {
        let Some(path) = spec.child_by_field_name("path") else {
            continue;
        };
        if !paths.contains(&text(unit, path).trim_matches('"')) {
            continue;
        }
        match spec.child_by_field_name("name") {
            Some(alias) => match text(unit, alias) {
                "_" | "." => continue,
                a => return Some(a.to_string()),
            },
            None => return Some(default.to_string()),
        }
    }
    None
}
