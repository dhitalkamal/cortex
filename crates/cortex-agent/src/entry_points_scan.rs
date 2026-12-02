//! Line-level text helpers shared by the entry point detectors.

/// The name of the `keyword` item (fn, def) declared on this line, after any
/// modifiers.
pub(crate) fn def_name(line: &str, keyword: &str) -> Option<String> {
    let mut rest = line.trim_start();
    loop {
        let before = rest;
        for m in [
            "pub(crate) ",
            "pub(super) ",
            "pub ",
            "async ",
            "unsafe ",
            "const ",
        ] {
            rest = rest.strip_prefix(m).unwrap_or(rest);
        }
        if rest == before {
            break;
        }
    }
    let rest = rest.strip_prefix(keyword)?.strip_prefix(' ')?;
    let name: String = rest
        .trim_start()
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    (!name.is_empty()).then_some(name)
}

/// The first def at or after line index `from`, looking past blank lines and
/// lines `skip` accepts (attributes, decorators, comments). Returns the
/// 0-based index and the name.
pub(crate) fn next_def(
    lines: &[&str],
    from: usize,
    keywords: &[&str],
    skip: impl Fn(&str) -> bool,
) -> Option<(usize, String)> {
    for (i, l) in lines.iter().enumerate().skip(from) {
        if let Some(n) = keywords.iter().find_map(|k| def_name(l, k)) {
            return Some((i, n));
        }
        let t = l.trim();
        if !(t.is_empty() || skip(t)) {
            return None;
        }
    }
    None
}

/// The file name of a path.
pub(crate) fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// The directory of a path, without the trailing `/`.
pub(crate) fn dir_of(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(d, _)| d)
}
