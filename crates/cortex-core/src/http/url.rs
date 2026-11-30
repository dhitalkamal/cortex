//! url templates: parts of a url expression, joining a client base to a path,
//! and normalizing the result to a bare path. Language-neutral on purpose, so
//! route detection and matching can reuse it.

/// One piece of a url expression: text known at analysis time, or a hole for
/// anything that is not.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Part {
    Lit(String),
    Hole,
}

/// A normalized path template and whether every part of it was known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Template {
    pub text: String,
    pub exact: bool,
}

fn is_absolute(parts: &[Part]) -> bool {
    matches!(parts.first(), Some(Part::Lit(s)) if s.starts_with("http://") || s.starts_with("https://"))
}

/// Put a client base in front of a request path. An absolute url wins over
/// the base, as in axios; an empty base leaves the path alone.
pub fn join_base(base: &[Part], path: &[Part]) -> Vec<Part> {
    if base.is_empty() || is_absolute(path) {
        return path.to_vec();
    }
    let mut out = base.to_vec();
    // the slash makes both "api" + "users" and "/api/" + "/users" meet
    // cleanly; normalize collapses any doubled slash
    out.push(Part::Lit("/".to_string()));
    out.extend_from_slice(path);
    out
}

/// Normalize parts to a path template. None when no literal text is left:
/// a url that is nothing but holes says nothing about the route.
pub fn normalize(parts: &[Part]) -> Option<Template> {
    let mut text = String::new();
    let mut exact = true;
    let mut has_lit = false;
    for part in parts {
        match part {
            Part::Lit(s) => {
                has_lit |= !s.is_empty();
                text.push_str(s);
            }
            Part::Hole => {
                exact = false;
                text.push_str("{}");
            }
        }
    }
    if !has_lit {
        return None;
    }
    // query and fragment cannot come from a hole, so the first marker is real
    if let Some(i) = text.find(['?', '#']) {
        text.truncate(i);
    }
    Some(Template {
        text: collapse(strip_host(&text)),
        exact,
    })
}

fn strip_host(text: &str) -> &str {
    for scheme in ["http://", "https://"] {
        if let Some(rest) = text.strip_prefix(scheme) {
            return rest.find('/').map_or("/", |i| &rest[i..]);
        }
    }
    text
}

fn collapse(path: &str) -> String {
    let segments: Vec<&str> = path.split('/').filter(|s| !s.is_empty()).collect();
    let joined = segments.join("/");
    // a path that starts with a hole keeps no invented leading slash: the
    // hole may be the whole prefix, slash included
    if path.starts_with("{}") {
        joined
    } else {
        format!("/{joined}")
    }
}
