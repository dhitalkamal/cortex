//! rust-only helpers for the diagnostics pass in `inspect.rs`.

use std::collections::HashSet;

use crate::graph::Graph;
use crate::lang::Lang;
use crate::types::{FileId, SymbolRole};

/// Whether the last segment of a path qualifier is CamelCase or a primitive
/// (`u8::zero()`): a type, not a module.
pub(crate) fn is_type_path(module: &str) -> bool {
    module.rsplit("::").next().is_some_and(|last| {
        last.starts_with(|c: char| c.is_ascii_uppercase()) || is_primitive(last)
    })
}

pub(crate) fn is_primitive(name: &str) -> bool {
    matches!(
        name,
        "bool"
            | "char"
            | "str"
            | "f32"
            | "f64"
            | "i8"
            | "i16"
            | "i32"
            | "i64"
            | "i128"
            | "isize"
            | "u8"
            | "u16"
            | "u32"
            | "u64"
            | "u128"
            | "usize"
    )
}

/// Rust files whose code is not checked: template sources (`x.tera.rs` is
/// not rust until rendered) and test fixtures (`tests/data/*.rs` are text the
/// tests feed to the tool). They stay indexed, so what they use still counts.
pub(crate) fn rust_unchecked_files(g: &Graph) -> HashSet<FileId> {
    const TEMPLATE_EXTS: [&str; 8] = [
        "tera",
        "j2",
        "jinja",
        "jinja2",
        "hbs",
        "handlebars",
        "mustache",
        "liquid",
    ];
    let mut out = HashSet::new();
    for (&file, path) in g.raw_paths() {
        if g.lang_of(file) != Some(Lang::Rust) {
            continue;
        }
        let parts: Vec<&str> = path.split('/').collect();
        let name = parts.last().copied().unwrap_or("");
        let template = name
            .strip_suffix(".rs")
            .and_then(|stem| stem.rsplit_once('.'))
            .is_some_and(|(_, ext)| TEMPLATE_EXTS.contains(&ext));
        let fixture = parts.windows(2).any(|w| {
            matches!(w[0], "tests" | "test") && matches!(w[1], "data" | "fixtures" | "fixture")
        }) || parts.contains(&"testdata");
        if template || fixture {
            out.insert(file);
        }
    }
    out
}

/// Rust files that pull in code the graph cannot see through `include!(..)`
/// (generated sources, or a file included by path). Names they use and
/// imports they hold may belong to that code, so neither is judged.
pub(crate) fn rust_include_files(g: &Graph) -> HashSet<FileId> {
    let direct: HashSet<FileId> = g
        .symbols()
        .filter(|s| s.role == SymbolRole::Ref && s.attributed && s.name == "include")
        .filter(|s| g.lang_of(s.file) == Some(Lang::Rust))
        .map(|s| s.file)
        .collect();
    // `pub use self::generated::*` re-exports that code to its own file
    let stems: HashSet<String> = direct
        .iter()
        .filter_map(|f| g.raw_paths().find(|(id, _)| *id == f))
        .filter_map(|(_, p)| {
            p.rsplit('/')
                .next()?
                .strip_suffix(".rs")
                .map(str::to_string)
        })
        .collect();
    let mut out = direct;
    for s in g
        .symbols()
        .filter(|s| s.role == SymbolRole::Import && s.name == "*")
    {
        let last = s.module.as_deref().and_then(|m| m.rsplit("::").next());
        if g.lang_of(s.file) == Some(Lang::Rust) && last.is_some_and(|l| stems.contains(l)) {
            out.insert(s.file);
        }
    }
    out
}
