//! types a rust receiver bound by `let x = <initializer>`. The initializer is
//! read at extraction time and turned into a marker on the member ref's
//! `module` (`recv:x init:a:Foo::new|u`); the index decides later what the
//! marker names. Only shapes that can name one type get a marker: an
//! associated call `T::f(..)`, a free call `f(..)`, a struct literal, each
//! optionally behind `&`, `unwrap`, `expect` and `?`, or a rebind of another
//! such let. Anything else leaves the receiver untyped.

use std::cell::OnceCell;
use std::collections::HashMap;

use ropey::Rope;
use tree_sitter::Node;

use crate::let_shadow::{fn_of, Shadows};
use crate::member_refs::RECV_PREFIX;
use crate::symbol_meta::container_of;
use crate::walk::Up;

/// Prefix of the initializer part of a receiver's `module` marker.
pub(crate) const INIT_PREFIX: &str = "init:";

/// Every simple `let name = value`, captured in the tags pass.
pub(crate) const PATTERN: &str =
    "(let_declaration pattern: (identifier) @init.name value: (_) @init.value) @init.decl";

/// How many `let b = a;` links a marker may follow.
const MAX_REBINDS: usize = 2;

/// A parsed `init:` marker: `kind` is `a` (assoc call), `f` (free call) or
/// `s` (struct literal); `layers` has `u` per unwrap/expect and `?` per try.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct InitSpec {
    pub(crate) kind: char,
    pub(crate) path: String,
    pub(crate) layers: String,
}

/// The receiver name of a `recv:` marker, without any parts after it.
pub(crate) fn recv_name(module: Option<&str>) -> Option<&str> {
    module?.strip_prefix(RECV_PREFIX)?.split(' ').next()
}

/// The initializer spec a member ref's marker carries, if any.
#[allow(dead_code)] // read by the index wiring that follows
pub(crate) fn parse_init(module: Option<&str>) -> Option<InitSpec> {
    let rest = module?
        .split(' ')
        .find_map(|p| p.strip_prefix(INIT_PREFIX))?;
    let (kind, rest) = rest.split_once(':')?;
    let (path, layers) = rest.split_once('|')?;
    let mut chars = kind.chars();
    let kind = chars.next().filter(|_| chars.next().is_none())?;
    Some(InitSpec {
        kind,
        path: path.to_string(),
        layers: layers.to_string(),
    })
}

/// The lets of one file and the shadow lists of its functions.
pub(crate) struct LetInits<'t> {
    lets: Vec<Node<'t>>,
    by_name: OnceCell<HashMap<String, Vec<Node<'t>>>>,
    shadows: Shadows,
}

impl<'t> LetInits<'t> {
    pub(crate) fn new(lets: Vec<Node<'t>>) -> Self {
        Self {
            lets,
            by_name: OnceCell::new(),
            shadows: Shadows::default(),
        }
    }

    /// The `init:` marker of an identifier receiver, if its nearest let
    /// initializer is typable and nothing rebinds the name since.
    pub(crate) fn marker(&self, recv: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> Option<String> {
        if self.lets.is_empty() {
            return None;
        }
        let name = text(recv, rope);
        let at = recv.start_byte();
        let decl = self.candidate(&name, at, rope, up)?;
        let func = fn_of(recv, up)?;
        if self
            .shadows
            .shadowed(func, &name, decl.end_byte(), at, rope)
        {
            return None;
        }
        let spec = self.spec(decl, func, rope, up, 0)?;
        Some(format!(
            "{INIT_PREFIX}{}:{}|{}",
            spec.kind, spec.path, spec.layers
        ))
    }

    /// The let a use at byte `at` reads: the latest one named `name` that
    /// ended before it in a block around it.
    fn candidate(&self, name: &str, at: usize, rope: &Rope, up: &impl Up<'t>) -> Option<Node<'t>> {
        let index = self.by_name.get_or_init(|| {
            let mut m: HashMap<String, Vec<Node<'t>>> = HashMap::new();
            for &l in &self.lets {
                if let Some(p) = l.child_by_field_name("pattern") {
                    m.entry(text(p, rope)).or_default().push(l);
                }
            }
            m
        });
        index
            .get(name)?
            .iter()
            .copied()
            .filter(|l| l.end_byte() <= at)
            .filter(|l| {
                up.up(*l).is_some_and(|b| {
                    b.kind() == "block" && b.start_byte() <= at && at < b.end_byte()
                })
            })
            .max_by_key(|l| l.end_byte())
    }

    fn spec(
        &self,
        decl: Node<'t>,
        func: Node<'t>,
        rope: &Rope,
        up: &impl Up<'t>,
        rebinds: usize,
    ) -> Option<InitSpec> {
        // a use inside a nested fn does not see the outer fn's lets
        let own = fn_of(decl, up)?;
        if own.byte_range() != func.byte_range() || decl.child_by_field_name("type").is_some() {
            return None;
        }
        let (core, own_layers) = peel(decl.child_by_field_name("value")?, rope);
        match core.kind() {
            "identifier" => {
                if rebinds >= MAX_REBINDS {
                    return None;
                }
                let name = text(core, rope);
                let inner = self.candidate(&name, decl.start_byte(), rope, up)?;
                if self
                    .shadows
                    .shadowed(func, &name, inner.end_byte(), decl.start_byte(), rope)
                {
                    return None;
                }
                let mut spec = self.spec(inner, func, rope, up, rebinds + 1)?;
                spec.layers.push_str(&own_layers);
                Some(spec)
            }
            "call_expression" => {
                let callee = core.child_by_field_name("function")?;
                let (kind, path) = match callee.kind() {
                    "scoped_identifier" => ('a', assoc_path(callee, decl, rope, up)?),
                    "identifier" => ('f', text(callee, rope)),
                    _ => return None,
                };
                Some(InitSpec {
                    kind,
                    path,
                    layers: own_layers,
                })
            }
            "struct_expression" => {
                let name = core.child_by_field_name("name")?;
                if name.kind() != "type_identifier" {
                    return None;
                }
                let ty = text(name, rope);
                let ty = if ty == "Self" {
                    container_of(decl, rope, up)?
                } else {
                    ty
                };
                Some(InitSpec {
                    kind: 's',
                    path: ty,
                    layers: own_layers,
                })
            }
            _ => None,
        }
    }
}

fn text(n: Node, rope: &Rope) -> String {
    rope.byte_slice(n.byte_range()).to_string()
}

/// Strip `&`, `&mut`, parentheses, `.unwrap()`, `.expect(..)` and `?` off an
/// initializer, outermost first; only the last three leave a layer.
fn peel<'t>(mut node: Node<'t>, rope: &Rope) -> (Node<'t>, String) {
    let mut layers = String::new();
    loop {
        let inner = match node.kind() {
            "reference_expression" => node.child_by_field_name("value"),
            "parenthesized_expression" => node.named_child(0),
            "try_expression" => {
                layers.push('?');
                node.named_child(0)
            }
            "call_expression" => {
                let recv = unwrap_receiver(node, rope);
                if recv.is_some() {
                    layers.push('u');
                }
                recv
            }
            _ => None,
        };
        match inner {
            Some(n) => node = n,
            None => return (node, layers),
        }
    }
}

/// The receiver of `recv.unwrap()` / `recv.expect(..)`.
fn unwrap_receiver<'t>(call: Node<'t>, rope: &Rope) -> Option<Node<'t>> {
    let f = call.child_by_field_name("function")?;
    if f.kind() != "field_expression" {
        return None;
    }
    let method = text(f.child_by_field_name("field")?, rope);
    let args = call.child_by_field_name("arguments")?;
    let ok = (method == "unwrap" && args.named_child_count() == 0) || method == "expect";
    if ok {
        f.child_by_field_name("value")
    } else {
        None
    }
}

/// `a::b::Foo::new` as written, when every segment is a plain identifier and
/// the one before the fn name is a type (`Self` becomes the impl's type).
fn assoc_path<'t>(
    callee: Node<'t>,
    decl: Node<'t>,
    rope: &Rope,
    up: &impl Up<'t>,
) -> Option<String> {
    let full = text(callee, rope);
    let mut segs: Vec<String> = full.split("::").map(str::to_string).collect();
    let plain = |s: &str| {
        s.chars()
            .next()
            .is_some_and(|c| c.is_alphabetic() || c == '_')
            && s.chars().all(|c| c.is_alphanumeric() || c == '_')
    };
    if segs.len() < 2 || !segs.iter().all(|s| plain(s)) {
        return None;
    }
    let at = segs.len() - 2;
    if segs[at] == "Self" {
        segs[at] = container_of(decl, rope, up)?;
    } else if !segs[at].starts_with(char::is_uppercase) {
        return None;
    }
    Some(segs.join("::"))
}
