//! Django `urlpatterns`: `path`, `re_path` and `url` entries, and `include`
//! of a urls module, an inline list or a DRF router. Recognized by the
//! import of the url functions from django.

use std::collections::HashMap;

use tree_sitter::Node;

use super::py_scope::kwarg;
use super::py_value::{eval, literal};
use super::routes_py::{Kind, Model};
use super::routes_py_util::{make, positional, template};
use super::url::Part;
use super::{nodes_of_kind, text};

#[derive(Clone, Copy, PartialEq, Eq)]
enum UrlFn {
    Path,
    Re,
    Include,
}

type Names = HashMap<String, UrlFn>;
/// include calls holding an inline list, by node id, to their mounts node
type Inline = HashMap<usize, usize>;

impl<'a> Model<'a> {
    pub(super) fn django(&mut self) {
        let units = self.units;
        for (fi, unit) in units.iter().enumerate() {
            let names = self.url_names(fi);
            if names.is_empty() {
                continue;
            }
            let mut inline = Inline::new();
            for call in nodes_of_kind(unit, "call") {
                let f = call
                    .child_by_field_name("function")
                    .filter(|f| f.kind() == "identifier")
                    .and_then(|f| names.get(text(unit, f)).copied());
                if let Some(f @ (UrlFn::Path | UrlFn::Re)) = f {
                    self.url_entry(fi, call, f, &names, &mut inline);
                }
            }
        }
    }

    fn url_names(&self, fi: usize) -> Names {
        let mut out = Names::new();
        for imp in self.froms(fi) {
            let from_django = matches!(imp.module.as_str(), "django.urls" | "django.conf.urls");
            if imp.dots != 0 || !from_django {
                continue;
            }
            let f = match imp.imported.as_str() {
                "path" => UrlFn::Path,
                "re_path" | "url" => UrlFn::Re,
                "include" => UrlFn::Include,
                _ => continue,
            };
            out.insert(imp.local.clone(), f);
        }
        out
    }

    fn url_entry(
        &mut self,
        fi: usize,
        call: Node<'a>,
        f: UrlFn,
        names: &Names,
        inline: &mut Inline,
    ) {
        let units = self.units;
        let Some(unit) = units.get(fi) else { return };
        let pos = positional(call);
        let Some(route) = pos.first().copied().or_else(|| kwarg(unit, call, "route")) else {
            return;
        };
        let prefix = if f == UrlFn::Path {
            template(eval(&self.ctx, unit, route, 0))
        } else {
            literal(&self.ctx, unit, route).and_then(|s| template(vec![Part::Lit(regex_path(&s))]))
        };
        let Some(prefix) = prefix else { return };
        let here = self.url_node(fi, call, inline);
        let Some(view) = pos.get(1).copied().or_else(|| kwarg(unit, call, "view")) else {
            return;
        };
        let is_include = view.kind() == "call"
            && view
                .child_by_field_name("function")
                .filter(|c| c.kind() == "identifier")
                .is_some_and(|c| names.get(text(unit, c)) == Some(&UrlFn::Include));
        if is_include {
            self.include(fi, here, view, prefix, inline);
            return;
        }
        let target = if view.kind() == "call" {
            view.child_by_field_name("function")
                .filter(|c| c.kind() == "attribute")
                .filter(|c| {
                    c.child_by_field_name("attribute")
                        .is_some_and(|a| text(unit, a) == "as_view")
                })
                .and_then(|c| c.child_by_field_name("object"))
        } else {
            Some(view)
        };
        let handler = target.and_then(|t| self.handler_of(fi, t));
        let route = make(unit, call, "ANY", prefix, handler, "django");
        self.mounts.route(here, route);
    }

    /// The node an entry belongs to: the nearest inline include list around
    /// it, else its file.
    fn url_node(&mut self, fi: usize, call: Node<'a>, inline: &Inline) -> usize {
        let mut up = call.parent();
        while let Some(n) = up {
            if let Some(id) = inline.get(&n.id()) {
                return *id;
            }
            up = n.parent();
        }
        self.file_node(fi)
    }

    fn include(
        &mut self,
        fi: usize,
        here: usize,
        inc: Node<'a>,
        prefix: String,
        inline: &mut Inline,
    ) {
        let units = self.units;
        let Some(unit) = units.get(fi) else { return };
        let Some(arg) = positional(inc).first().copied() else {
            return;
        };
        match arg.kind() {
            "list" => {
                let n = self.mounts.node(String::new());
                inline.insert(inc.id(), n);
                self.mounts.mount(here, n, prefix);
            }
            "string" | "tuple" => {
                let name = if arg.kind() == "tuple" {
                    arg.named_child(0)
                } else {
                    Some(arg)
                };
                let Some(module) = name.and_then(|n| literal(&self.ctx, unit, n)) else {
                    return;
                };
                let Some(file) = self.module_file(unit, &module) else {
                    return;
                };
                let child = self.file_node(file);
                self.mounts.mount(here, child, prefix);
            }
            "attribute" => {
                let urls = arg
                    .child_by_field_name("attribute")
                    .is_some_and(|a| text(unit, a) == "urls");
                let router = arg
                    .child_by_field_name("object")
                    .and_then(|o| self.recv_of(fi, o))
                    .filter(|r| r.kind == Kind::Drf)
                    .map(|r| r.node);
                if let (true, Some(child)) = (urls, router) {
                    self.mounts.mount(here, child, prefix);
                }
            }
            _ => {}
        }
    }
}

/// The text of a django regex route as a path: anchors dropped, groups and
/// classes become `{}`. Works on chars so no input can split a character.
fn regex_path(src: &str) -> String {
    let chars: Vec<char> = src.chars().collect();
    let end = if chars.last() == Some(&'$') {
        chars.len() - 1
    } else {
        chars.len()
    };
    let mut i = usize::from(chars.first() == Some(&'^'));
    let mut out = String::new();
    while i < end {
        let Some(&c) = chars.get(i) else { break };
        match c {
            '(' => {
                i = skip_quantifier(&chars, skip_group(&chars, i, end));
                out.push_str("{}");
            }
            '[' => {
                i = skip_quantifier(&chars, skip_class(&chars, i));
                out.push_str("{}");
            }
            '\\' => match chars.get(i + 1) {
                Some('d' | 'w' | 's' | 'D' | 'W' | 'S') => {
                    i = skip_quantifier(&chars, i + 2);
                    out.push_str("{}");
                }
                Some(&e) => {
                    out.push(e);
                    i += 2;
                }
                None => i += 1,
            },
            _ => {
                out.push(c);
                i += 1;
            }
        }
    }
    out
}

/// The index past the parenthesis group opened at `start`, escapes and
/// character classes inside it respected.
fn skip_group(chars: &[char], start: usize, end: usize) -> usize {
    let mut depth = 0usize;
    let mut i = start;
    while i < end {
        match chars.get(i) {
            Some('\\') => i += 1,
            Some('[') => i = skip_class(chars, i).saturating_sub(1),
            Some('(') => depth += 1,
            Some(')') => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    end
}

fn skip_class(chars: &[char], start: usize) -> usize {
    let mut i = start + 1;
    if chars.get(i) == Some(&'^') {
        i += 1;
    }
    // a `]` right after the opener is a member, not the end
    if chars.get(i) == Some(&']') {
        i += 1;
    }
    while let Some(&c) = chars.get(i) {
        match c {
            '\\' => i += 2,
            ']' => return i + 1,
            _ => i += 1,
        }
    }
    chars.len()
}

/// Past a `?`, `*`, `+` or `{n,m}` that follows an element.
fn skip_quantifier(chars: &[char], at: usize) -> usize {
    match chars.get(at) {
        Some('?' | '*' | '+') => at + 1,
        Some('{') => {
            let mut i = at + 1;
            while chars
                .get(i)
                .is_some_and(|c| c.is_ascii_digit() || *c == ',')
            {
                i += 1;
            }
            if chars.get(i) == Some(&'}') {
                i + 1
            } else {
                at
            }
        }
        _ => at,
    }
}
