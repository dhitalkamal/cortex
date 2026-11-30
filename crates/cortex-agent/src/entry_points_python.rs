//! Python entry points: `__main__` guards, pyproject scripts, manage.py,
//! flask and fastapi route decorators, and test files. Django urlpatterns
//! live in entry_points_django.

use crate::entry_points::Ctx;
use crate::entry_points_scan::{file_name, next_def};

const VERBS: [&str; 9] = [
    "route",
    "get",
    "post",
    "put",
    "delete",
    "patch",
    "options",
    "head",
    "websocket",
];

type Found = (String, usize, &'static str, String, String);

pub(crate) fn detect(ctx: &mut Ctx) {
    let mut found: Vec<Found> = Vec::new();
    for f in ctx.files.iter().filter(|f| f.path.ends_with(".py")) {
        let name = file_name(&f.path);
        if name == "manage.py" {
            let why = "manage.py is the django management entry".to_string();
            found.push((f.path.clone(), 1, "framework", "manage".to_string(), why));
        }
        let is_test_file = name.starts_with("test_") || name.ends_with("_test.py");
        let lines: Vec<&str> = f.text.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if is_main_guard(l) {
                let why = "if __name__ == \"__main__\" guard".to_string();
                found.push((f.path.clone(), i + 1, "main", "__main__".to_string(), why));
            }
            if is_test_file {
                if let Some(n) = py_def(l).filter(|n| n.starts_with("test_")) {
                    let why = "test_ function in a test file".to_string();
                    found.push((f.path.clone(), i + 1, "test", n, why));
                }
            }
            if is_route_decorator(l.trim()) {
                let skip = |s: &str| s.starts_with('@') || s.starts_with('#');
                if let Some((j, n)) = next_def(&lines, i + 1, &["def"], skip) {
                    let why = format!("route decorator {}", l.trim());
                    found.push((f.path.clone(), j + 1, "route", n, why));
                }
            }
        }
    }
    for (p, line, kind, name, why) in found {
        ctx.add(&p, line, kind, &name, why);
    }
    scripts(ctx);
}

// the name a `def` or `async def` line declares
pub(crate) fn py_def(line: &str) -> Option<String> {
    crate::entry_points_scan::def_name(line, "def")
}

fn is_main_guard(line: &str) -> bool {
    let compact: String = line.split_whitespace().collect();
    compact.starts_with("if__name__==")
        && (compact.contains("\"__main__\"") || compact.contains("'__main__'"))
        && compact.ends_with(':')
}

// `@app.route(`, `@router.post(`: any object, a known http verb
fn is_route_decorator(t: &str) -> bool {
    let Some(rest) = t.strip_prefix('@') else {
        return false;
    };
    let Some((obj, call)) = rest.split_once('.') else {
        return false;
    };
    let obj_ok = !obj.is_empty() && obj.chars().all(|c| c.is_alphanumeric() || c == '_');
    obj_ok
        && call
            .split_once('(')
            .is_some_and(|(verb, _)| VERBS.contains(&verb))
}

// pyproject `[project.scripts]` entries pointing at module:function
fn scripts(ctx: &mut Ctx) {
    let mut found = Vec::new();
    for (dir, name, target) in ctx.manifests.py_scripts() {
        let (module, func) = target.split_once(':').unwrap_or((&target, ""));
        let func = func.split('[').next().unwrap_or("").trim();
        let rel = module.trim().replace('.', "/");
        let Some(path) = [
            format!("{dir}/{rel}.py"),
            format!("{dir}/{rel}/__init__.py"),
            format!("{dir}/src/{rel}.py"),
            format!("{dir}/src/{rel}/__init__.py"),
        ]
        .into_iter()
        .find(|p| ctx.text_of(p).is_some()) else {
            continue;
        };
        let line = ctx
            .text_of(&path)
            .and_then(|t| {
                t.lines()
                    .position(|l| !l.starts_with(' ') && py_def(l).as_deref() == Some(func))
            })
            .map_or(1, |i| i + 1);
        let why = format!("[project.scripts] of pyproject.toml targets {target}");
        found.push((path, line, name, why));
    }
    for (p, line, name, why) in found {
        ctx.add(&p, line, "script", &name, why);
    }
}
