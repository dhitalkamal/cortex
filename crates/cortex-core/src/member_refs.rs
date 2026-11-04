//! `receiver.name` member uses (a method call, a property read, a method
//! passed as a value). The receiver's type is usually unknown, so they live
//! in their own role instead of being plain references:
//! resolution decides later whether each one is a precise use of one type's
//! method or only a possible use of every method with that name.

use std::collections::HashMap;
use std::ops::Range;

use ropey::Rope;
use tree_sitter::Node;

use crate::lang::Lang;
use crate::symbol_meta::container_of;
use crate::scope::binding_scope_in;
use crate::walk::Up;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// The `module` marker on a member ref whose receiver is the enclosing
/// type itself (`self`, `this`, `cls`).
pub(crate) const SELF_RECEIVER: &str = "self";

/// Prefix of the `module` marker on a ts/js member ref whose receiver is a
/// bare identifier of unknown type: the rest is the identifier, which may
/// name a namespace (`Std.Props`).
pub(crate) const RECV_PREFIX: &str = "recv:";

/// Receiver and member name captures. Python and the ts/js family count a
/// plain attribute read too (properties, getters, bound methods passed as
/// values); rust and go count calls only, since a field read is not a use of a
/// method there.
fn member_patterns(lang: Lang) -> &'static str {
    match lang {
        Lang::Rust => {
            "(call_expression function: (field_expression value: (_) @member.recv field: (field_identifier) @member.name))\n\
             (call_expression function: (generic_function function: \
                (field_expression value: (_) @member.recv field: (field_identifier) @member.name)))"
        }
        Lang::Python => {
            "(attribute object: (_) @member.recv attribute: (identifier) @member.name)"
        }
        Lang::Go => {
            "(selector_expression operand: (_) @member.recv field: (field_identifier) @member.name)"
        }
        Lang::TypeScript | Lang::Tsx => {
            "(member_expression object: (_) @member.recv property: (property_identifier) @member.name)\n\
             (nested_type_identifier module: (identifier) @member.recv name: (type_identifier) @member.name)"
        }
        Lang::JavaScript => {
            "(member_expression object: (_) @member.recv property: (property_identifier) @member.name)"
        }
        _ => "",
    }
}

/// Patterns appended to a language's tags query, so member uses and the typed
/// locals that give their receivers a type come out of the same single pass
/// over the tree (a second query pass costs as much as the whole tags pass).
/// Empty for languages without member-use support.
pub(crate) fn extra_patterns(lang: Lang) -> String {
    let members = member_patterns(lang);
    if members.is_empty() {
        return String::new();
    }
    let typed = lang
        .bindings_query()
        .replace("@name", "@bind.name")
        .replace("@type", "@bind.type");
    format!("\n{members}\n{typed}")
}

/// Captures of one extraction pass that belong to member uses: the
/// `receiver.name` pairs and the typed locals, resolved together at the end
/// because a binding can match after the use it types.
#[derive(Default)]
pub(crate) struct Collector<'t> {
    members: Vec<(Node<'t>, Node<'t>)>,
    typed: Vec<TypedLocal>,
}

impl<'t> Collector<'t> {
    /// Whether a capture name belongs to this collector.
    pub(crate) fn owns(capture: &str) -> bool {
        capture.starts_with("member.") || capture.starts_with("bind.")
    }

    /// Take the member/binding captures out of one query match.
    pub(crate) fn on_match(
        &mut self,
        names: &[&str],
        captures: &[tree_sitter::QueryCapture<'t>],
        up: &impl Up<'t>,
    ) {
        let (mut recv, mut name, mut bname, mut btype) = (None, None, None, None);
        for cap in captures {
            match names[cap.index as usize] {
                "member.recv" => recv = Some(cap.node),
                "member.name" => name = Some(cap.node),
                "bind.name" => bname = Some(cap.node),
                "bind.type" => btype = Some(cap.node),
                _ => {}
            }
        }
        if let (Some(r), Some(n)) = (recv, name) {
            self.members.push((r, n));
        }
        if let (Some(n), Some(t)) = (bname, btype) {
            if let Some((lo, hi)) = binding_scope_in(n, up) {
                self.typed.push((n.byte_range(), t.byte_range(), lo, hi));
            }
        }
    }

    /// The member refs, each typed from `self`-like receivers and typed locals.
    pub(crate) fn finish(
        self,
        rope: &Rope,
        file: FileId,
        lang: Lang,
        up: &impl Up<'t>,
    ) -> Vec<Symbol> {
        // `var` and `auto` are inference placeholders, not types
        let typed: Vec<TypedLocal> = self
            .typed
            .into_iter()
            .filter(|(_, t, _, _)| {
                let text = rope.byte_slice(t.clone());
                text != "var" && text != "auto"
            })
            .collect();
        // typed locals by name, so a receiver only looks at its namesakes
        let mut by_name: HashMap<String, Vec<TypedLocal>> = HashMap::new();
        for t in typed {
            by_name
                .entry(rope.byte_slice(t.0.clone()).to_string())
                .or_default()
                .push(t);
        }
        self.members
            .into_iter()
            .map(|(recv, name)| {
                let (container, module) = receiver_type(recv, rope, lang, &by_name, up);
                let range = name.byte_range();
                Symbol {
                    name: rope.byte_slice(range.clone()).to_string(),
                    role: SymbolRole::MemberRef,
                    file,
                    start_byte: range.start,
                    end_byte: range.end,
                    scope: None,
                    kind: SymbolKind::Reference,
                    module,
                    container,
                    exported: false,
                    attributed: false,
                    quiet: false,
                    inline_mod: None,
                }
            })
            .collect()
    }
}

/// A typed local or parameter: name and type byte ranges, plus the byte
/// range it is visible in. Ranges instead of strings keep the per-file pass
/// from allocating for bindings no receiver ever asks about.
type TypedLocal = (Range<usize>, Range<usize>, usize, usize);

/// (type, marker) for a receiver: the enclosing type for `self`-like
/// receivers, a declared type for a typed local, else nothing.
fn receiver_type<'t>(
    recv: Node<'t>,
    rope: &Rope,
    lang: Lang,
    typed: &HashMap<String, Vec<TypedLocal>>,
    up: &impl Up<'t>,
) -> (Option<String>, Option<String>) {
    let text = rope.byte_slice(recv.byte_range());
    let selfish = match lang {
        Lang::Rust => recv.kind() == "self",
        Lang::Python => recv.kind() == "identifier" && (text == "self" || text == "cls"),
        Lang::TypeScript | Lang::Tsx | Lang::JavaScript => recv.kind() == "this",
        _ => false,
    };
    if selfish {
        return match container_of(recv, rope, up) {
            Some(c) => (Some(c), Some(SELF_RECEIVER.to_string())),
            None => (None, None),
        };
    }
    if recv.kind() != "identifier" {
        return (None, None);
    }
    let at = recv.start_byte();
    let best = typed
        .get(text.to_string().as_str())
        .into_iter()
        .flatten()
        .filter(|(_, _, lo, hi)| at >= *lo && at < *hi)
        .min_by_key(|(_, _, lo, hi)| hi - lo);
    let ty = best.map(|(_, t, _, _)| rope.byte_slice(t.clone()).to_string());
    // go keeps the receiver text too: `a.Fn()` may name an imported package
    let ns = (ty.is_none()
        && matches!(
            lang,
            Lang::TypeScript | Lang::Tsx | Lang::JavaScript | Lang::Go
        ))
    .then(|| format!("{RECV_PREFIX}{text}"));
    (ty, ns)
}
