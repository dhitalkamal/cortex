//! Django routes: views named in the `path(...)` entries of a urlpatterns
//! list, found by scanning the urls file and resolving the view's module
//! from its imports or a sibling file.

use crate::entry_points::Ctx;
use crate::entry_points_scan::dir_of;

pub(crate) fn detect(ctx: &mut Ctx) {
    let mut found = Vec::new();
    for f in ctx.files.iter().filter(|f| f.path.ends_with(".py")) {
        let Some(at) = f.text.find("urlpatterns") else {
            continue;
        };
        let dir = dir_of(&f.path);
        for view in view_refs(&f.text[at..]) {
            if let Some((path, line, name)) = resolve(ctx, dir, &f.text, &view) {
                let why = format!("referenced in urlpatterns of {}", ctx.rel(&f.path));
                found.push((path, line, name, why));
            }
        }
    }
    for (p, line, name, why) in found {
        ctx.add(&p, line, "route", &name, why);
    }
}

// second argument of every path(, re_path( and url( call, when a plain
// dotted name (include(...) and lambdas are skipped)
fn view_refs(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for call in ["path(", "re_path(", "url("] {
        for (i, _) in text.match_indices(call) {
            let boundary = text[..i]
                .chars()
                .last()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_'));
            if !boundary {
                continue;
            }
            let arg = second_arg(&text[i + call.len()..]);
            let arg = arg.trim().trim_end_matches(".as_view()");
            let plain = !arg.is_empty()
                && arg
                    .chars()
                    .all(|c| c.is_alphanumeric() || c == '_' || c == '.');
            if plain {
                out.push(arg.to_string());
            }
        }
    }
    out
}

// the text of the second top-level argument of a call body
fn second_arg(s: &str) -> &str {
    let (mut depth, mut quote, mut commas, mut start) = (0i32, None, 0, 0);
    for (i, c) in s.char_indices() {
        if let Some(q) = quote {
            if c == q {
                quote = None;
            }
            continue;
        }
        match c {
            '"' | '\'' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return if commas == 1 { &s[start..i] } else { "" },
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => {
                commas += 1;
                if commas == 1 {
                    start = i + 1;
                } else if commas == 2 {
                    return &s[start..i];
                }
            }
            _ => {}
        }
    }
    ""
}

// (file, line, name) of the def or class a dotted view reference names
fn resolve(ctx: &Ctx, dir: &str, urls_text: &str, view: &str) -> Option<(String, usize, String)> {
    let segs: Vec<&str> = view.split('.').collect();
    let name = *segs.last()?;
    let module_file = if segs.len() == 1 {
        let module = imported_from(urls_text, name)?;
        module_file(ctx, dir, &module)
    } else {
        let q = segs[segs.len() - 2];
        let via_import = imported_from(urls_text, q).and_then(|m| {
            let full = if m.ends_with('.') {
                format!("{m}{q}")
            } else {
                format!("{m}.{q}")
            };
            module_file(ctx, dir, &full)
        });
        via_import.or_else(|| module_file(ctx, dir, &format!(".{q}")))
    }?;
    let line = ctx.text_of(&module_file)?.lines().position(|l| {
        let l = l.trim_start();
        let l = l.strip_prefix("async ").unwrap_or(l);
        [("def ", '('), ("class ", '(')]
            .iter()
            .chain([("class ", ':')].iter())
            .any(|(k, end)| {
                l.strip_prefix(k)
                    .is_some_and(|r| r.starts_with(name) && r[name.len()..].starts_with(*end))
            })
    })?;
    Some((module_file, line + 1, name.to_string()))
}

// the module of the `from <module> import ... name ...` line that binds name
fn imported_from(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let rest = l.trim().strip_prefix("from ")?;
        let (module, names) = rest.split_once(" import ")?;
        let bound = names
            .trim_matches(|c| c == '(' || c == ')')
            .split(',')
            .any(|n| {
                let n = n.trim();
                n.rsplit(" as ").next() == Some(name)
            });
        bound.then(|| module.trim().to_string())
    })
}

// the loaded file of a module: leading dots are relative to dir, anything
// else is tried from dir and from each loaded root
fn module_file(ctx: &Ctx, dir: &str, module: &str) -> Option<String> {
    let dots = module.chars().take_while(|c| *c == '.').count();
    let rest = module[dots..].replace('.', "/");
    let bases: Vec<String> = if dots > 0 {
        let mut base = dir;
        for _ in 1..dots {
            base = dir_of(base);
        }
        vec![base.to_string()]
    } else {
        std::iter::once(dir.to_string())
            .chain(ctx.roots.iter().cloned())
            .collect()
    };
    bases.iter().find_map(|b| {
        let cands = if rest.is_empty() {
            vec![format!("{b}/__init__.py")]
        } else {
            vec![format!("{b}/{rest}.py"), format!("{b}/{rest}/__init__.py")]
        };
        cands.into_iter().find(|c| ctx.text_of(c).is_some())
    })
}
