//! Root matching shared by the code graph and the http queries.

/// What is left of `path` below `root`, or `None` when it is not under it.
/// The root matches at a component boundary, so `src2/x` is not under `src`.
/// A trailing slash on the root is ignored, an empty root holds everything,
/// and the root itself leaves an empty rest.
pub(crate) fn below_root<'a>(root: &str, path: &'a str) -> Option<&'a str> {
    let root = root.trim_end_matches('/');
    if root.is_empty() {
        return Some(path);
    }
    if path == root {
        return Some("");
    }
    path.strip_prefix(root)?.strip_prefix('/')
}
