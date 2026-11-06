//! Cargo.toml reading for the rust crate model: just enough of the format to
//! name the crate a manifest builds. Never runs anything, never resolves
//! dependencies.

/// The library crate name a manifest declares, as rust code spells it: the
/// `[lib]` name when set, else the `[package]` name, hyphens as underscores.
/// A workspace-only manifest (no `[package]`) names no crate.
pub(crate) fn crate_name(manifest: &str) -> Option<String> {
    let (mut section, mut package, mut lib) = (String::new(), None, None);
    for line in manifest.lines() {
        let line = line.split('#').next().unwrap_or("").trim();
        if line.starts_with('[') {
            section = line
                .trim_matches(|c| c == '[' || c == ']')
                .trim()
                .to_string();
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        if key.trim() != "name" {
            continue;
        }
        let value = value
            .trim()
            .trim_matches('"')
            .trim_matches('\'')
            .to_string();
        match section.as_str() {
            "package" => package = Some(value),
            "lib" => lib = Some(value),
            _ => {}
        }
    }
    package.as_ref()?;
    lib.or(package).map(|n| n.replace('-', "_"))
}
