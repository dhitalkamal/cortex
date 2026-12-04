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
use crate::let_init::LetInits;
use crate::scope::binding_scope_in;
use crate::symbol_meta::container_of;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};
use crate::walk::Up;

/// The `module` marker on a member ref whose receiver is the enclosing
/// type itself (`self`, `this`, `cls`).
pub(crate) const SELF_RECEIVER: &str = "self";

/// The `module` marker on a rust field use written in shorthand
/// (`Point { x }`, `let Point { x, .. }`): the name is both the field and a
/// local, so a rename must write `new: x` instead of replacing it.
pub(crate) const SHORTHAND: &str = "shorthand";

/// Prefix of the qualifier part of a rust field use's `module` marker: the
/// path segment before the type (`Error` in `Error::Io { source }`), which
/// names the enum when the type is a variant. Parts are space separated.
const QUAL_PREFIX: &str = "qual:";

/// Whether a field use's `module` marker says it is written in shorthand.
pub(crate) fn is_shorthand(module: Option<&str>) -> bool {
    module.is_some_and(|m| m.split(' ').any(|p| p == SHORTHAND))
}

/// The enum qualifier a field use was written with, if any.
pub(crate) fn qualifier(module: Option<&str>) -> Option<&str> {
    module?.split(' ').find_map(|p| p.strip_prefix(QUAL_PREFIX))
}

/// Prefix of the `module` marker on a python member use whose receiver is
/// `self.attr`: the rest is `Class.attr`, resolved against the class's
/// annotations by the index.
pub(crate) const ATTR_PREFIX: &str = "attr:";

/// Prefix of the `module` marker on a ts/js member ref whose receiver is a
/// bare identifier of unknown type: the rest is the identifier, which may
/// name a namespace (`Std.Props`).
pub(crate) const RECV_PREFIX: &str = "recv:";

/// Receiver and member name captures. Python and the ts/js family count a
/// plain attribute read too (properties, getters, bound methods passed as
/// values); go counts calls only. Rust takes every `recv.name`: `finish`
/// splits method calls from field reads by position, and struct literals and
/// patterns name their field's type directly (the receiver is the type node).
fn member_patterns(lang: Lang) -> &'static str {
    match lang {
        Lang::Rust => {
            "(field_expression value: (_) @member.recv field: (field_identifier) @member.name)\n\
             (struct_expression name: (_) @member.recv body: (field_initializer_list \
                (field_initializer field: (field_identifier) @member.name)))\n\
             (struct_expression name: (_) @member.recv body: (field_initializer_list \
                (shorthand_field_initializer (identifier) @member.name)))\n\
             (struct_pattern type: (_) @member.recv (field_pattern name: (_) @member.name))"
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
    // a type written through a module path keeps its whole path as the type,
    // for the index to check the head against the project's modules
    let (scoped, in_macros, inits) = if lang == Lang::Rust {
        (
            SCOPED_BINDINGS,
            crate::macro_members::PATTERN,
            crate::let_init::PATTERN,
        )
    } else {
        ("", "", "")
    };
    format!("\n{members}\n{typed}\n{scoped}\n{in_macros}\n{inits}")
}

/// Rust parameters and lets typed `mod::Type` or `&mod::Type`.
const SCOPED_BINDINGS: &str = "\
(parameter pattern: (identifier) @bind.name type: (scoped_type_identifier) @bind.type)\n\
(parameter pattern: (identifier) @bind.name \
   type: (reference_type type: (scoped_type_identifier) @bind.type))\n\
(let_declaration pattern: (identifier) @bind.name type: (scoped_type_identifier) @bind.type)\n\
(let_declaration pattern: (identifier) @bind.name \
   type: (reference_type type: (scoped_type_identifier) @bind.type))";

/// Captures of one extraction pass that belong to member uses: the
/// `receiver.name` pairs and the typed locals, resolved together at the end
/// because a binding can match after the use it types.
#[derive(Default)]
pub(crate) struct Collector<'t> {
    members: Vec<(Node<'t>, Node<'t>)>,
    typed: Vec<TypedLocal>,
    lets: Vec<Node<'t>>,
}

impl<'t> Collector<'t> {
    /// Whether a capture name belongs to this collector.
    pub(crate) fn owns(capture: &str) -> bool {
        capture.starts_with("member.")
            || capture.starts_with("bind.")
            || capture.starts_with("init.")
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
                "init.decl" => self.lets.push(cap.node),
                _ => {}
            }
        }
        if let (Some(r), Some(n)) = (recv, name) {
            let in_macro = r.parent().is_some_and(|p| p.kind() == "token_tree");
            if !in_macro || crate::macro_members::accepts(r, n) {
                self.members.push((r, n));
            }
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
        let inits = LetInits::new(self.lets);
        self.members
            .into_iter()
            .map(|(recv, name)| {
                let field = lang == Lang::Rust && is_field_use(recv, name);
                let (container, module) = if field && is_type_node(recv) {
                    (
                        type_name(recv, rope, up),
                        field_marker(recv, name, rope, up),
                    )
                } else {
                    receiver_type(recv, rope, lang, &by_name, &inits, up)
                };
                let range = name.byte_range();
                Symbol {
                    name: rope.byte_slice(range.clone()).to_string(),
                    role: SymbolRole::MemberRef,
                    file,
                    start_byte: range.start,
                    end_byte: range.end,
                    scope: None,
                    // a field use only ever reaches fields, a call only methods
                    kind: if field {
                        SymbolKind::Field
                    } else {
                        SymbolKind::Reference
                    },
                    module,
                    container,
                    exported: false,
                    attributed: false,
                    // a use in macro tokens is resolved when the receiver's
                    // type allows, and never guessed at otherwise
                    quiet: in_macro_tokens(recv),
                    inline_mod: None,
                    trait_impl: false,
                }
            })
            .collect()
    }
}

/// Whether a member receiver sits directly in a macro's token tree.
fn in_macro_tokens(recv: Node) -> bool {
    recv.parent().is_some_and(|p| p.kind() == "token_tree")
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
    inits: &LetInits<'t>,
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
        let class = if lang == Lang::Python {
            crate::python_self::self_class(recv, rope, up)
        } else {
            container_of(recv, rope, up)
        };
        return match class {
            Some(c) => (Some(c), Some(SELF_RECEIVER.to_string())),
            None => (None, None),
        };
    }
    if lang == Lang::Python && recv.kind() == "attribute" {
        return (None, self_attr_marker(recv, rope, up));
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
    // go keeps the receiver text too: `a.Fn()` may name an imported package;
    // rust: `handler.f()` on a fn item can only reach a blanket impl's `f`
    let ns = (ty.is_none()
        && matches!(
            lang,
            Lang::TypeScript | Lang::Tsx | Lang::JavaScript | Lang::Go | Lang::Rust
        ))
    .then(|| format!("{RECV_PREFIX}{text}"));
    // an untyped rust receiver may still be bound by `let x = Foo::new()`
    let ns = match (&ty, lang) {
        (None, Lang::Rust) => ns.map(|n| match inits.marker(recv, rope, up) {
            Some(init) => format!("{n} {init}"),
            None => n,
        }),
        _ => ns,
    };
    (ty, ns)
}

/// A rust member capture that names a field rather than calling a method: a
/// literal or pattern field, or a `recv.name` that is not a call's function.
fn is_field_use(recv: Node, name: Node) -> bool {
    if is_type_node(recv) {
        return true;
    }
    if name.kind() == "identifier" {
        return !crate::macro_members::is_call(name);
    }
    let Some(access) = name.parent() else {
        return false;
    };
    !access
        .parent()
        .is_some_and(|p| p.kind() == "call_expression" || p.kind() == "generic_function")
}

/// The receiver of a struct literal or pattern is its type, not a value.
fn is_type_node(recv: Node) -> bool {
    recv.parent()
        .is_some_and(|p| matches!(p.kind(), "struct_expression" | "struct_pattern"))
}

/// `Point`, `geo::Point`, `Point<T>` name the type `Point`; `Self` is the
/// enclosing impl's type.
fn type_name<'t>(ty: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> Option<String> {
    let text = rope.byte_slice(ty.byte_range()).to_string();
    let bare = text.split('<').next().unwrap_or(&text);
    let last = bare.rsplit("::").next().unwrap_or(bare).trim();
    if last == "Self" {
        return container_of(ty, rope, up);
    }
    Some(last.to_string())
}

/// The `module` marker of a literal or pattern field: shorthand and/or the
/// path segment qualifying the type.
fn field_marker<'t>(recv: Node<'t>, name: Node, rope: &Rope, up: &impl Up<'t>) -> Option<String> {
    let short = name.kind() == "shorthand_field_identifier"
        || name
            .parent()
            .is_some_and(|p| p.kind() == "shorthand_field_initializer");
    let mut parts = Vec::new();
    if short {
        parts.push(SHORTHAND.to_string());
    }
    if let Some(q) = type_qualifier(recv, rope, up) {
        parts.push(format!("{QUAL_PREFIX}{q}"));
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

/// The segment before the type in `Error::Io`; `Self::Io` is the impl's type.
fn type_qualifier<'t>(ty: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> Option<String> {
    let text = rope.byte_slice(ty.byte_range()).to_string();
    let bare = text.split('<').next().unwrap_or(&text);
    let (head, _) = bare.rsplit_once("::")?;
    let q = head.rsplit("::").next()?.trim();
    if q == "Self" {
        return container_of(ty, rope, up);
    }
    (!q.is_empty()).then(|| q.to_string())
}

/// The `attr:Class.name` marker for a python `self.name` receiver.
fn self_attr_marker<'t>(recv: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> Option<String> {
    let obj = recv.child_by_field_name("object")?;
    let attr = recv.child_by_field_name("attribute")?;
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    if obj.kind() != "identifier" || !matches!(text(obj).as_str(), "self" | "cls") {
        return None;
    }
    let class = crate::python_self::self_class(obj, rope, up)?;
    Some(format!("{ATTR_PREFIX}{class}.{}", text(attr)))
}
