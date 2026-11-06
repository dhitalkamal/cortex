//! Types as the inferencer carries them. A project type is its bare name
//! (`Builder`). A std wrapper around a project type keeps its layer in text:
//! `Option<Builder>`, `Result<Builder>` (error type dropped), `Vec<Builder>`,
//! `Mutex<Builder>`, `RwLock<..>`, `RefCell<..>`, `Map<K,V>` (hash and btree
//! maps), plus the synthetic `Iter<Builder>` and tuples `(A,B)` where `_`
//! marks an unknown element. Sets and deques are carried as `Vec`.
//! `Box`/`Rc`/`Arc` and guards vanish at parse time, they only deref.
//!
//! A wrapped type never names a member lookup: only the operations below
//! (unwrap, lock, borrow, iter, ...) move it, everything else answers nothing.

/// Wrapper heads that keep a layer in the textual form.
const LAYERS: [&str; 8] = [
    "Option", "Result", "Vec", "Mutex", "RwLock", "RefCell", "Iter", "Map",
];

/// Layers a declared type can name directly (`Iter` and `Map` are ours).
const DECLARED: [&str; 6] = ["Option", "Result", "Vec", "Mutex", "RwLock", "RefCell"];

/// Heads that only deref to their first type argument.
const TRANSPARENT: [&str; 6] = ["Box", "Rc", "Arc", "Ref", "RefMut", "MutexGuard"];

/// Parse a declared type (`&'a Arc<Mutex<State>>`) into the carried form.
/// `ok_head` vets the first segment of a qualified leaf path, so
/// `reqwest::Client` is not taken for a local `Client`. A leaf that fails
/// the vet is unknown: `None` at the top, `_` inside a tuple.
pub(super) fn canon_type(text: &str, ok_head: &dyn Fn(&str) -> bool) -> Option<String> {
    let mut t = text.trim();
    // `&`, `&'a`, `&mut`, `&'a mut`, any number of times
    while let Some(rest) = t.strip_prefix('&') {
        t = rest.trim_start();
        if t.starts_with('\'') {
            t = t
                .split_once(char::is_whitespace)
                .map_or("", |(_, r)| r)
                .trim_start();
        }
        t = t.strip_prefix("mut ").unwrap_or(t).trim_start();
    }
    t = t.strip_prefix("dyn ").unwrap_or(t).trim_start();
    if t.is_empty() || t.starts_with('[') {
        return None;
    }
    if let Some(inner) = t.strip_prefix('(').and_then(|r| r.strip_suffix(')')) {
        let parts: Vec<String> = split_top(inner)
            .iter()
            .map(|p| canon_type(p, ok_head).unwrap_or_else(|| "_".into()))
            .collect();
        let known = parts.iter().any(|p| p != "_");
        return (parts.len() > 1 && known).then(|| format!("({})", parts.join(",")));
    }
    let (base, args) = match t.split_once('<') {
        Some((b, rest)) => (b.trim(), rest.rsplit_once('>').map(|(a, _)| a)),
        None => (t, None),
    };
    let name = base.rsplit("::").next().unwrap_or(base).trim();
    if TRANSPARENT.contains(&name) {
        return canon_type(first_type_arg(args?)?, ok_head);
    }
    if DECLARED.contains(&name) {
        let inner = canon_type(first_type_arg(args?)?, ok_head)?;
        return Some(format!("{name}<{inner}>"));
    }
    if matches!(name, "VecDeque" | "HashSet" | "BTreeSet" | "BinaryHeap") {
        let inner = canon_type(first_type_arg(args?)?, ok_head)?;
        return Some(format!("Vec<{inner}>"));
    }
    if matches!(name, "HashMap" | "BTreeMap") {
        let parts: Vec<&str> = split_top(args?)
            .into_iter()
            .filter(|a| !a.starts_with('\''))
            .collect();
        let part = |i: usize| {
            parts
                .get(i)
                .and_then(|a| canon_type(a, ok_head))
                .unwrap_or_else(|| "_".into())
        };
        let (k, v) = (part(0), part(1));
        return (k != "_" || v != "_").then(|| format!("Map<{k},{v}>"));
    }
    let head = base
        .split_once("::")
        .map(|(h, _)| h.trim())
        .filter(|h| !h.is_empty());
    if name.is_empty() || head.is_some_and(|h| !ok_head(h)) {
        return None;
    }
    Some(name.to_string())
}

/// Top-level comma split of a generic or tuple list.
fn split_top(list: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut depth, mut from) = (0usize, 0);
    for (i, c) in list.char_indices() {
        match c {
            '<' | '(' | '[' => depth += 1,
            '>' | ')' | ']' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                out.push(list[from..i].trim());
                from = i + 1;
            }
            _ => {}
        }
    }
    let last = list[from..].trim();
    if !last.is_empty() {
        out.push(last);
    }
    out
}

/// The first type argument of a generic list, lifetimes skipped
/// (`'a, T, E` -> `T`).
fn first_type_arg(args: &str) -> Option<&str> {
    split_top(args).into_iter().find(|a| !a.starts_with('\''))
}

/// `Option<Foo>` -> `("Option", "Foo")`; `None` for a bare type or a tuple.
pub(super) fn split_layer(ty: &str) -> Option<(&str, &str)> {
    let (head, rest) = ty.split_once('<')?;
    let inner = rest.strip_suffix('>')?;
    LAYERS.contains(&head).then_some((head, inner))
}

/// Whether a carried type is a wrapper layer or a tuple, not a plain type.
pub(super) fn is_wrapped(ty: &str) -> bool {
    ty.starts_with('(') || split_layer(ty).is_some()
}

/// A leaf the inferencer can look members up on (`_` and layers are not).
fn leaf(ty: &str) -> Option<String> {
    (ty != "_").then(|| ty.to_string())
}

/// The type after `?`.
pub(super) fn unwrap_try(ty: &str) -> Option<String> {
    match split_layer(ty)? {
        ("Option" | "Result", inner) => leaf(inner),
        _ => None,
    }
}

/// The type of `recv.method(..)` where `recv` has the wrapped type `ty`.
pub(super) fn wrapper_method(ty: &str, method: &str) -> Option<String> {
    if method == "clone" {
        return Some(ty.to_string());
    }
    let (head, inner) = split_layer(ty)?;
    let own = |h: &str| Some(format!("{h}<{inner}>"));
    match (head, method) {
        ("Option" | "Result", "unwrap" | "expect" | "unwrap_or" | "unwrap_or_else")
        | ("Option" | "Result", "unwrap_or_default") => leaf(inner),
        ("Option", "as_ref" | "as_mut" | "as_deref" | "as_deref_mut" | "cloned" | "copied")
        | ("Option", "take" | "or" | "or_else" | "filter") => own("Option"),
        ("Result", "as_ref" | "as_mut" | "map_err" | "or_else") => own("Result"),
        ("Result", "ok") => own("Option"),
        ("Mutex" | "RwLock", "lock" | "try_lock" | "read" | "write" | "into_inner") => {
            own("Result")
        }
        ("RefCell", "borrow" | "borrow_mut" | "into_inner") => leaf(inner),
        ("Vec", "iter" | "iter_mut" | "into_iter" | "drain") => own("Iter"),
        ("Map", "get" | "get_mut" | "remove") => option_of(map_part(inner, 1)?),
        ("Map", "values" | "values_mut" | "into_values") => iter_of(map_part(inner, 1)?),
        ("Map", "keys" | "into_keys") => iter_of(map_part(inner, 0)?),
        ("Map", "iter" | "iter_mut" | "into_iter" | "drain") => {
            Some(format!("Iter<{}>", map_pair(inner)))
        }
        ("Vec", "first" | "last" | "get" | "get_mut" | "pop" | "first_mut" | "last_mut") => {
            own("Option")
        }
        ("Iter", "next" | "last" | "nth" | "next_back" | "find" | "min" | "max" | "peek") => {
            own("Option")
        }
        ("Iter", "rev" | "skip" | "take" | "peekable" | "cloned" | "copied" | "filter") => {
            own("Iter")
        }
        ("Iter", "by_ref" | "step_by" | "skip_while" | "take_while" | "chain") => own("Iter"),
        ("Iter", "enumerate") => Some(format!("Iter<(_,{inner})>")),
        _ => None,
    }
}

fn option_of(t: String) -> Option<String> {
    Some(format!("Option<{t}>"))
}

fn iter_of(t: String) -> Option<String> {
    Some(format!("Iter<{t}>"))
}

/// Key (0) or value (1) of a `Map` layer's `K,V` text, if known.
fn map_part(inner: &str, i: usize) -> Option<String> {
    leaf(split_top(inner).get(i)?)
}

/// The `(K,V)` tuple a map iterates.
fn map_pair(inner: &str) -> String {
    format!("({})", split_top(inner).join(","))
}

/// The type of tuple field `.n`.
pub(super) fn tuple_field(ty: &str, n: usize) -> Option<String> {
    let inner = ty.strip_prefix('(')?.strip_suffix(')')?;
    leaf(split_top(inner).get(n)?)
}

/// The element a `for` loop binds over a value of this type.
pub(super) fn loop_element(ty: &str) -> Option<String> {
    match split_layer(ty)? {
        ("Vec" | "Iter", inner) => leaf(inner),
        ("Map", inner) => Some(map_pair(inner)),
        _ => None,
    }
}

/// What a closure passed to `method` on `recv` receives as its parameter.
pub(super) fn closure_param(recv: &str, method: &str) -> Option<String> {
    let (head, inner) = split_layer(recv)?;
    let takes_item = match head {
        "Iter" => {
            matches!(
                method,
                "map" | "for_each" | "filter" | "filter_map" | "any" | "all" | "find" | "inspect"
            ) || matches!(
                method,
                "position" | "flat_map" | "take_while" | "skip_while"
            )
        }
        "Option" | "Result" => matches!(
            method,
            "map" | "and_then" | "is_some_and" | "map_or" | "map_or_else" | "filter" | "inspect"
        ),
        _ => false,
    };
    takes_item.then(|| leaf(inner)).flatten()
}
