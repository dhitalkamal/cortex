//! python references the tags query cannot place by shape: any bare name read
//! in an expression (annotations, base classes, except clauses, operands), and
//! names written inside strings (`"Flask"` annotations, `__all__` entries).

use ropey::Rope;
use tree_sitter::Node;

use crate::walk::Up;

use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

/// Whether a bare `identifier` is a name being declared or selected rather
/// than read, so the general `(identifier) @ref.use` capture must skip it.
/// Declaration names the query already captures as defs or imports are
/// dropped later by their byte range; this covers the rest.
pub(crate) fn skip_use<'t>(node: Node<'t>, up: &impl Up<'t>) -> bool {
    let Some(parent) = up.up(node) else {
        return true;
    };
    let is_field = |field: &str| {
        parent
            .child_by_field_name(field)
            .is_some_and(|c| c.id() == node.id())
    };
    match parent.kind() {
        // `a.b`: b is selected from a, only a is read
        "attribute" => is_field("attribute"),
        // `f(name=1)`: name is a label
        "keyword_argument" => is_field("name"),
        // a parameter's own name; its default value is a read
        "default_parameter" | "typed_default_parameter" => is_field("name"),
        "function_definition"
        | "class_definition"
        | "typed_parameter"
        | "parameters"
        | "lambda_parameters" => true,
        "import_statement"
        | "import_from_statement"
        | "aliased_import"
        | "dotted_name"
        | "relative_import"
        | "future_import_statement"
        | "global_statement"
        | "nonlocal_statement"
        | "keyword_pattern"
        | "type_parameter"
        | "as_pattern_target" => true,
        _ => false,
    }
}

/// Whether a string literal sits inside a type annotation, possibly nested in
/// a subscript (`Optional["Foo"]`) or a union (`"Foo" | None`). A subscript of
/// a capitalized name (`Callable[["Foo"], Any]`) counts even outside an
/// annotation: it is a type alias, while `config["key"]` is a lookup.
pub(crate) fn in_annotation<'t>(node: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> bool {
    let mut cur = up.up(node);
    while let Some(p) = cur {
        match p.kind() {
            "type" => return true,
            "subscript" => {
                let generic = p.child_by_field_name("value").is_some_and(|v| {
                    let text = rope.byte_slice(v.byte_range()).to_string();
                    let last = text.rsplit('.').next().unwrap_or("");
                    last.starts_with(|c: char| c.is_ascii_uppercase())
                });
                if generic {
                    return true;
                }
                cur = up.up(p);
            }
            "generic_type" | "type_parameter" | "binary_operator" | "tuple" | "list"
            | "attribute" => cur = up.up(p),
            _ => return false,
        }
    }
    false
}

/// Quiet references for the identifiers written in a string that is a type
/// annotation or an `__all__` entry (`"Optional[Foo]"` reads Optional and
/// Foo). Names after a `.` are attributes and are skipped.
pub(crate) fn string_refs(node: Node, rope: &Rope, file: FileId) -> Vec<Symbol> {
    let mut out = Vec::new();
    let mut c = node.walk();
    for part in node.named_children(&mut c) {
        match part.kind() {
            // an f-string cannot be an annotation, so any interpolation voids it
            "interpolation" => return Vec::new(),
            "string_content" => push_idents(part, rope, file, &mut out),
            _ => {}
        }
    }
    out
}

fn push_idents(part: Node, rope: &Rope, file: FileId, out: &mut Vec<Symbol>) {
    let text = rope.byte_slice(part.byte_range()).to_string();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if !(b.is_ascii_alphabetic() || b == b'_') {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
            i += 1;
        }
        // `mod.Name`: Name is an attribute of mod
        let after_dot = start > 0 && bytes[start - 1] == b'.';
        if after_dot {
            continue;
        }
        let at = part.start_byte() + start;
        out.push(Symbol {
            name: text[start..i].to_string(),
            role: SymbolRole::Ref,
            file,
            start_byte: at,
            end_byte: at + (i - start),
            scope: None,
            kind: SymbolKind::Reference,
            module: None,
            container: None,
            exported: true,
            attributed: false,
            quiet: true,
            inline_mod: None,
            trait_impl: false,
        });
    }
}

/// Whether an import binding is an explicit re-export: the redundant alias
/// `from m import x as x` / `import x as x`, which linters take as intent.
pub(crate) fn is_redundant_alias(node: Node, rope: &Rope) -> bool {
    let Some(parent) = node.parent() else {
        return false;
    };
    parent.kind() == "aliased_import"
        && parent
            .child_by_field_name("name")
            .is_some_and(|n| rope.byte_slice(n.byte_range()) == rope.byte_slice(node.byte_range()))
}

/// Whether a python method (`node` is its name) is reached without a visible
/// call: a dunder protocol hook, a method of a class with a base the graph may
/// not see (an override, or a hook the base's callers reach), or a pytest /
/// unittest hook in a `Test*` class.
pub(crate) fn is_hook<'t>(node: Node<'t>, rope: &Rope, up: &impl Up<'t>) -> bool {
    let Some(class) = enclosing_class(node, up) else {
        return false;
    };
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    let name = text(node);
    if name.len() > 4 && name.starts_with("__") && name.ends_with("__") {
        return true;
    }
    if let Some(bases) = class.child_by_field_name("superclasses") {
        let mut c = bases.walk();
        let has_base = bases
            .named_children(&mut c)
            .any(|b| b.kind() != "keyword_argument" && text(b) != "object");
        if has_base {
            return true;
        }
    }
    let in_test_class = class
        .child_by_field_name("name")
        .is_some_and(|n| text(n).starts_with("Test"));
    in_test_class
        && ["test", "setup", "teardown", "setUp", "tearDown"]
            .iter()
            .any(|p| name.starts_with(p))
}

// the class whose body directly holds the def named by `node`
fn enclosing_class<'t>(node: Node<'t>, up: &impl Up<'t>) -> Option<Node<'t>> {
    let mut cur = up.up(node)?; // function_definition
    cur = up.up(cur)?;
    if cur.kind() == "decorated_definition" {
        cur = up.up(cur)?;
    }
    if cur.kind() != "block" {
        return None;
    }
    up.up(cur).filter(|p| p.kind() == "class_definition")
}

/// Whether an import carries a `# noqa` (bare, or naming F401) on its own
/// line or on the line its statement starts or ends, the way ruff reads it.
pub(crate) fn has_noqa(node: Node, rope: &Rope) -> bool {
    let mut lines = vec![rope.byte_to_line(node.start_byte())];
    let mut cur = node.parent();
    while let Some(p) = cur {
        if matches!(p.kind(), "import_statement" | "import_from_statement") {
            lines.push(rope.byte_to_line(p.start_byte()));
            lines.push(rope.byte_to_line(p.end_byte().saturating_sub(1)));
            break;
        }
        cur = p.parent();
    }
    lines.iter().any(|&l| {
        let line = rope.line(l).to_string().to_ascii_lowercase();
        let Some(at) = line.find("# noqa") else {
            return false;
        };
        let rest = line[at + "# noqa".len()..].trim_start();
        match rest.strip_prefix(':') {
            Some(codes) => codes
                .split(|c: char| c == ',' || c.is_whitespace())
                .any(|c| c == "f401" || c == "f"),
            None => true,
        }
    })
}

/// The start of the innermost conditional block (`if`, `try`, `with`, loop)
/// a module-level python name is bound in, `None` for straight-line code or
/// inside a def or class. Branches bind alternatives (`try: import x` /
/// `except: def x`), so each block is its own namespace for the shadowing
/// check.
pub(crate) fn conditional_block<'t>(node: Node<'t>, up: &impl Up<'t>) -> Option<usize> {
    let mut cur = up.up(node);
    while let Some(p) = cur {
        match p.kind() {
            // the def's own node is the first parent; any other def or class
            // above means the name is local to it
            "function_definition" | "class_definition"
                if p.child_by_field_name("name")
                    .is_some_and(|n| n.id() != node.id()) =>
            {
                return None;
            }
            "block" if up.up(p).is_some_and(|q| !is_body_owner(q.kind())) => {
                return Some(p.start_byte());
            }
            _ => cur = up.up(p),
        }
    }
    None
}

fn is_body_owner(kind: &str) -> bool {
    matches!(kind, "function_definition" | "class_definition")
}

/// The `module` marker on a def that is a pytest fixture, and on the member
/// use a test parameter makes of it.
pub(crate) const FIXTURE: &str = "fixture";

/// Whether a python def (`node` is its name) is decorated with a pytest
/// fixture: `@pytest.fixture`, `@fixture(scope=..)`, `@pytest_asyncio.fixture`.
pub(crate) fn is_fixture(node: Node, rope: &Rope) -> bool {
    let Some(deco) = node
        .parent()
        .and_then(|f| f.parent())
        .filter(|p| p.kind() == "decorated_definition")
    else {
        return false;
    };
    let mut c = deco.walk();
    let found = deco.children(&mut c).any(|d| {
        d.kind() == "decorator" && {
            let text = rope.byte_slice(d.byte_range()).to_string();
            let head = text.trim_start_matches('@').split('(').next().unwrap_or("");
            head.trim().rsplit('.').next() == Some("fixture")
        }
    });
    found
}

/// A request for a fixture: each parameter of a test function (`test*`) or of
/// a fixture is a use of the fixture of that name, resolved by directory in
/// the index. `params` is the parameter list node.
pub(crate) fn fixture_uses(params: Node, rope: &Rope, file: FileId) -> Vec<Symbol> {
    let Some(func) = params.parent() else {
        return Vec::new();
    };
    let Some(name) = func.child_by_field_name("name") else {
        return Vec::new();
    };
    let is_test = rope
        .byte_slice(name.byte_range())
        .to_string()
        .starts_with("test");
    if !is_test && !is_fixture(name, rope) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut c = params.walk();
    for p in params.named_children(&mut c) {
        let ident = match p.kind() {
            "identifier" => Some(p),
            "default_parameter" | "typed_default_parameter" => p.child_by_field_name("name"),
            "typed_parameter" => p.named_child(0).filter(|n| n.kind() == "identifier"),
            _ => None,
        };
        let Some(id) = ident else { continue };
        let text = rope.byte_slice(id.byte_range()).to_string();
        if text == "self" || text == "cls" {
            continue;
        }
        out.push(Symbol {
            name: text,
            role: SymbolRole::MemberRef,
            file,
            start_byte: id.start_byte(),
            end_byte: id.end_byte(),
            scope: None,
            kind: SymbolKind::Reference,
            module: Some(FIXTURE.to_string()),
            container: None,
            exported: false,
            attributed: false,
            quiet: false,
            inline_mod: None,
            trait_impl: false,
        });
    }
    out
}
