//! python file facts the http detector needs: which names are the requests or
//! httpx modules, which names are client instances, module-level constants
//! and `from m import NAME`. Everything is read off the syntax tree; an odd
//! shape means "not found".

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::{nodes_of_kind, text, Unit};

/// The loaded files by path, for following imports.
pub(crate) struct Ctx<'a> {
    by_path: HashMap<&'a str, &'a Unit>,
    // sorted, so a module found in several places always resolves the same way
    sorted: Vec<&'a str>,
}

impl<'a> Ctx<'a> {
    pub(crate) fn new(units: &'a [Unit]) -> Self {
        let by_path: HashMap<&str, &Unit> = units.iter().map(|u| (u.path.as_str(), u)).collect();
        let mut sorted: Vec<&str> = by_path.keys().copied().collect();
        sorted.sort_unstable();
        Self { by_path, sorted }
    }

    /// The file a `from <dots><module> import` points at, if it is loaded.
    /// Absolute names try the importing file's own directory first, then any
    /// loaded file whose path ends with the module path.
    pub(crate) fn resolve(&self, unit: &Unit, dots: usize, module: &str) -> Option<&'a Unit> {
        let rel: String = module.split('.').collect::<Vec<_>>().join("/");
        let mut dir: Vec<&str> = unit.path.split('/').collect();
        dir.pop();
        if dots > 0 {
            for _ in 1..dots {
                dir.pop();
            }
            return self.under(&dir.join("/"), &rel);
        }
        if let Some(found) = self.under(&dir.join("/"), &rel) {
            return Some(found);
        }
        let file = format!("/{rel}.py");
        let pkg = format!("/{rel}/__init__.py");
        let hit = self
            .sorted
            .iter()
            .find(|p| p.ends_with(&file) || p.ends_with(&pkg) || **p == &file[1..])?;
        self.by_path.get(hit).copied()
    }

    fn under(&self, dir: &str, rel: &str) -> Option<&'a Unit> {
        let join = |tail: &str| {
            if dir.is_empty() {
                tail.to_string()
            } else {
                format!("{dir}/{tail}")
            }
        };
        let candidates = if rel.is_empty() {
            vec![join("__init__.py")]
        } else {
            vec![
                join(&format!("{rel}.py")),
                join(&format!("{rel}/__init__.py")),
            ]
        };
        candidates
            .iter()
            .find_map(|c| self.by_path.get(c.as_str()).copied())
    }
}

/// The right side of the single module-level `name = value`; None when the
/// name is assigned more than once, since then it is not a constant.
fn top_assign<'a>(unit: &'a Unit, name: &str) -> Option<Node<'a>> {
    let root = unit.tree.root_node();
    let mut cur = root.walk();
    let mut found = None;
    for stmt in root.named_children(&mut cur) {
        let Some(assign) = stmt
            .named_child(0)
            .filter(|n| stmt.kind() == "expression_statement" && n.kind() == "assignment")
        else {
            continue;
        };
        let left = assign.child_by_field_name("left");
        if left.is_some_and(|l| l.kind() == "identifier" && text(unit, l) == name) {
            if found.is_some() {
                return None;
            }
            found = assign.child_by_field_name("right");
        }
    }
    found
}

pub(crate) struct FromImport {
    pub local: String,
    pub imported: String,
    pub dots: usize,
    pub module: String,
}

pub(crate) fn from_imports(unit: &Unit) -> Vec<FromImport> {
    let mut out = Vec::new();
    for stmt in nodes_of_kind(unit, "import_from_statement") {
        let Some(module) = stmt.child_by_field_name("module_name") else {
            continue;
        };
        let (dots, name) = if module.kind() == "relative_import" {
            let mut cur = module.walk();
            let mut dots = 0;
            let mut name = String::new();
            for part in module.named_children(&mut cur) {
                match part.kind() {
                    "import_prefix" => dots = text(unit, part).len(),
                    "dotted_name" => name = text(unit, part).to_string(),
                    _ => {}
                }
            }
            (dots, name)
        } else {
            (0, text(unit, module).to_string())
        };
        let mut cur = stmt.walk();
        for item in stmt.children_by_field_name("name", &mut cur) {
            let (imported, local) = match item.kind() {
                "dotted_name" => (text(unit, item), text(unit, item)),
                "aliased_import" => match (
                    item.child_by_field_name("name"),
                    item.child_by_field_name("alias"),
                ) {
                    (Some(n), Some(a)) => (text(unit, n), text(unit, a)),
                    _ => continue,
                },
                _ => continue,
            };
            out.push(FromImport {
                local: local.to_string(),
                imported: imported.to_string(),
                dots,
                module: name.clone(),
            });
        }
    }
    out
}

/// The value of the constant a name refers to: assigned at this file's top
/// level, or imported by name from another loaded file that assigns it.
pub(crate) fn find_const<'a>(
    ctx: &Ctx<'a>,
    unit: &'a Unit,
    name: &str,
) -> Option<(&'a Unit, Node<'a>)> {
    if let Some(v) = top_assign(unit, name) {
        return Some((unit, v));
    }
    let imp = from_imports(unit).into_iter().find(|i| i.local == name)?;
    let target = ctx.resolve(unit, imp.dots, &imp.module)?;
    Some((target, top_assign(target, &imp.imported)?))
}

/// Local names bound to the requests or httpx module in a file.
pub(crate) fn modules(unit: &Unit) -> HashMap<String, &'static str> {
    let mut out = HashMap::new();
    for stmt in nodes_of_kind(unit, "import_statement") {
        let mut cur = stmt.walk();
        for item in stmt.children_by_field_name("name", &mut cur) {
            let (module, local) = match item.kind() {
                "dotted_name" => (text(unit, item), text(unit, item)),
                "aliased_import" => match (
                    item.child_by_field_name("name"),
                    item.child_by_field_name("alias"),
                ) {
                    (Some(n), Some(a)) => (text(unit, n), text(unit, a)),
                    _ => continue,
                },
                _ => continue,
            };
            let client = match module {
                "requests" => "requests",
                "httpx" => "httpx",
                _ => continue,
            };
            out.insert(local.to_string(), client);
        }
    }
    out
}

/// A name bound to a client object, with the node of its `base_url`.
pub(crate) struct Instance<'a> {
    pub client: &'static str,
    pub base: Option<Node<'a>>,
}

/// Names bound to `httpx.Client(...)`, `httpx.AsyncClient(...)` or
/// `requests.Session()`, by assignment or `with ... as`. A name bound twice
/// is dropped: which client a call hits is then unknowable.
pub(crate) fn instances<'a>(
    unit: &'a Unit,
    mods: &HashMap<String, &'static str>,
) -> HashMap<String, Instance<'a>> {
    let mut found: HashMap<String, Instance<'a>> = HashMap::new();
    let mut dup: HashSet<String> = HashSet::new();
    let mut bind = |name: &str, call: Node<'a>| {
        let Some(inst) = instance_of(unit, mods, call) else {
            return;
        };
        if found.insert(name.to_string(), inst).is_some() {
            dup.insert(name.to_string());
        }
    };
    for assign in nodes_of_kind(unit, "assignment") {
        let (Some(left), Some(right)) = (
            assign.child_by_field_name("left"),
            assign.child_by_field_name("right"),
        ) else {
            continue;
        };
        if left.kind() == "identifier" {
            bind(text(unit, left), right);
        }
    }
    for item in nodes_of_kind(unit, "with_item") {
        let Some(pat) = item
            .child_by_field_name("value")
            .filter(|v| v.kind() == "as_pattern")
        else {
            continue;
        };
        let target = pat
            .child_by_field_name("alias")
            .and_then(|a| a.named_child(0))
            .filter(|t| t.kind() == "identifier");
        if let (Some(call), Some(t)) = (pat.named_child(0), target) {
            bind(text(unit, t), call);
        }
    }
    for name in dup {
        found.remove(&name);
    }
    found
}

fn instance_of<'a>(
    unit: &'a Unit,
    mods: &HashMap<String, &'static str>,
    call: Node<'a>,
) -> Option<Instance<'a>> {
    if call.kind() != "call" {
        return None;
    }
    let callee = call.child_by_field_name("function")?;
    if callee.kind() != "attribute" {
        return None;
    }
    let obj = callee.child_by_field_name("object")?;
    let attr = text(unit, callee.child_by_field_name("attribute")?);
    let client = *mods.get(text(unit, obj))?;
    match (client, attr) {
        ("httpx", "Client" | "AsyncClient") => Some(Instance {
            client,
            base: kwarg(unit, call, "base_url"),
        }),
        ("requests", "Session") => Some(Instance { client, base: None }),
        _ => None,
    }
}

/// The value of keyword argument `name` in a call.
pub(crate) fn kwarg<'a>(unit: &'a Unit, call: Node<'a>, name: &str) -> Option<Node<'a>> {
    let args = call.child_by_field_name("arguments")?;
    let mut cur = args.walk();
    let found = args
        .named_children(&mut cur)
        .filter(|a| a.kind() == "keyword_argument")
        .find(|a| {
            a.child_by_field_name("name")
                .is_some_and(|n| text(unit, n) == name)
        });
    found.and_then(|a| a.child_by_field_name("value"))
}
