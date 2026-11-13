//! python classes of a file: their base classes and the attribute types their
//! annotations declare. The index walks bases to find an inherited method and
//! reads attribute types to type `self.attr` receivers.

use ropey::Rope;
use tree_sitter::{Node, Tree};

use crate::lang::Lang;

#[derive(Debug, Clone)]
pub struct PyClass {
    pub name: String,
    /// byte where the class name starts: the same key its def symbol has
    pub name_start: usize,
    /// base class names (last path segment) and the byte each is written at
    pub bases: Vec<(String, usize)>,
    /// declared attribute types as (attribute, type name), annotations only
    pub attrs: Vec<(String, String)>,
}

pub(crate) fn py_classes(lang: Lang, tree: &Tree, rope: &Rope) -> Vec<PyClass> {
    if lang != Lang::Python {
        return vec![];
    }
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let mut out = Vec::new();
    let mut stack = vec![tree.root_node()];
    while let Some(n) = stack.pop() {
        if n.kind() == "class_definition" {
            if let Some(name) = n.child_by_field_name("name") {
                out.push(PyClass {
                    name: text(name),
                    name_start: name.start_byte(),
                    bases: bases(n, rope),
                    attrs: attrs(n, rope),
                });
            }
        }
        stack.extend(n.named_children(&mut n.walk()));
    }
    out.sort_by_key(|c| c.name_start);
    out
}

fn bases(class: Node, rope: &Rope) -> Vec<(String, usize)> {
    let Some(list) = class.child_by_field_name("superclasses") else {
        return vec![];
    };
    let mut out = Vec::new();
    for b in list.named_children(&mut list.walk()) {
        // `Generic[T]` / `Base[int]` name the subscripted class
        let b = if b.kind() == "subscript" {
            b.child_by_field_name("value").unwrap_or(b)
        } else {
            b
        };
        let leaf = match b.kind() {
            "identifier" => Some(b),
            "attribute" => b.child_by_field_name("attribute"),
            _ => None,
        };
        if let Some(l) = leaf {
            out.push((rope.byte_slice(l.byte_range()).to_string(), l.start_byte()));
        }
    }
    out
}

/// `name: Type` in the class body and `self.name: Type` in its methods.
fn attrs(class: Node, rope: &Rope) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let Some(body) = class.child_by_field_name("body") else {
        return out;
    };
    let mut stack = vec![body];
    while let Some(n) = stack.pop() {
        match n.kind() {
            "assignment" => {
                if let Some(pair) = annotated(n, rope, n.parent().and_then(|p| p.parent())) {
                    out.push(pair);
                }
            }
            // a nested class owns its own attributes
            "class_definition" => {}
            _ => stack.extend(n.named_children(&mut n.walk())),
        }
    }
    out.sort();
    out
}

/// The (attribute, type) an annotated assignment declares. A bare name counts
/// only directly in the class body (`holder` is the block around it), `self.x` anywhere.
fn annotated(assign: Node, rope: &Rope, holder: Option<Node>) -> Option<(String, String)> {
    let ty = assign.child_by_field_name("type")?;
    let left = assign.child_by_field_name("left")?;
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let attr = match left.kind() {
        "identifier"
            if holder
                .and_then(|h| h.parent())
                .is_some_and(|c| c.kind() == "class_definition") =>
        {
            text(left)
        }
        "attribute" => {
            let obj = left.child_by_field_name("object")?;
            if obj.kind() != "identifier" || text(obj) != "self" {
                return None;
            }
            text(left.child_by_field_name("attribute")?)
        }
        _ => return None,
    };
    Some((attr, canon_annotation(&text(ty))?))
}

/// The one class an annotation names: `Optional[T]`, `T | None`,
/// `"T"` and `mod.T` all give `T`; containers and unions of several types
/// give nothing.
pub(crate) fn canon_annotation(text: &str) -> Option<String> {
    let t = text.trim().trim_matches(|c| c == '"' || c == '\'').trim();
    let parts = split_top(t, '|');
    if parts.len() > 1 {
        return one_of(parts);
    }
    let Some(open) = t.find('[') else {
        let leaf = t.rsplit('.').next()?.trim();
        let ident = !leaf.is_empty() && leaf.chars().all(|c| c.is_alphanumeric() || c == '_');
        return (ident && !matches!(leaf, "None" | "Any" | "object")).then(|| leaf.to_string());
    };
    let inner = t[open + 1..].strip_suffix(']')?;
    let head = t[..open].rsplit('.').next()?.trim();
    match head {
        "Optional" => canon_annotation(inner),
        "Union" => one_of(split_top(inner, ',')),
        "Annotated" | "ClassVar" | "Final" => canon_annotation(split_top(inner, ',').first()?),
        _ => None,
    }
}

/// The single non-`None` member of a union, if there is exactly one.
fn one_of(parts: Vec<&str>) -> Option<String> {
    let mut rest = parts.into_iter().filter(|p| p.trim() != "None");
    let first = rest.next()?;
    rest.next().is_none().then(|| canon_annotation(first))?
}

/// Split on a separator that is not inside brackets.
fn split_top(text: &str, sep: char) -> Vec<&str> {
    let (mut depth, mut start, mut out) = (0usize, 0, Vec::new());
    for (i, c) in text.char_indices() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth = depth.saturating_sub(1),
            c if c == sep && depth == 0 => {
                out.push(&text[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&text[start..]);
    out
}

#[cfg(test)]
mod tests {
    use super::canon_annotation as c;

    #[test]
    fn unwraps_optional_forms() {
        assert_eq!(c("EmailSender").as_deref(), Some("EmailSender"));
        assert_eq!(c("Optional[Foo]").as_deref(), Some("Foo"));
        assert_eq!(c("typing.Optional[mod.Foo]").as_deref(), Some("Foo"));
        assert_eq!(c("Foo | None").as_deref(), Some("Foo"));
        assert_eq!(c("None | Foo").as_deref(), Some("Foo"));
        assert_eq!(c("'Foo | None'").as_deref(), Some("Foo"));
        assert_eq!(c("Union[Foo, None]").as_deref(), Some("Foo"));
        assert_eq!(c("ClassVar[Foo]").as_deref(), Some("Foo"));
    }

    #[test]
    fn gives_nothing_for_unions_and_containers() {
        assert_eq!(c("Foo | Bar"), None);
        assert_eq!(c("list[Foo]"), None);
        assert_eq!(c("Optional[list[Foo]]"), None);
        assert_eq!(c("Any"), None);
        assert_eq!(c("None"), None);
        assert_eq!(c("Callable[[Foo], Bar]"), None);
    }
}
