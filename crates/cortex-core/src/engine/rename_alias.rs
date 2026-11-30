//! Rename support for TS/JS aliased imports: in `import { a as b }` the
//! imported name `a` is no symbol of its own (only the alias binds), yet
//! renaming the export has to rewrite it, and only it.

use tree_sitter::Node;

use super::Engine;
use crate::index::Index;
use crate::lang::Lang;
use crate::types::{FileId, Symbol};

/// a definition imports can name: not a class/namespace member, not scoped
fn is_top_level(def: &Symbol) -> bool {
    def.exported && def.container.is_none() && def.scope.is_none()
}

fn is_js(l: Lang) -> bool {
    matches!(l, Lang::TypeScript | Lang::Tsx | Lang::JavaScript)
}

impl Engine {
    /// whether a plain import symbol may be renamed along with `defs`. TS/JS
    /// imports must come from the file of a top-level def; other languages
    /// are not filtered here.
    pub(super) fn import_names_defs(&self, index: &Index, imp: &Symbol, defs: &[Symbol]) -> bool {
        if !self.files.get(&imp.file).is_some_and(|f| is_js(f.lang)) {
            return true;
        }
        let Some(spec) = imp.module.as_deref() else {
            return false;
        };
        defs.iter()
            .any(|d| is_top_level(d) && index.specifier_reaches(imp.file, spec, d.file))
    }

    /// Byte ranges (file, start, end) of the imported-name token of every
    /// aliased import specifier that names `def` and comes from its file.
    pub(super) fn aliased_import_names(
        &self,
        index: &Index,
        def: &Symbol,
    ) -> Vec<(FileId, usize, usize)> {
        if !is_top_level(def) || !self.files.get(&def.file).is_some_and(|f| is_js(f.lang)) {
            return vec![];
        }
        let mut out = vec![];
        for (&file, f) in &self.files {
            if file == def.file || !is_js(f.lang) {
                continue;
            }
            // Error recovery can skip stray tokens between the name and `as`
            // and still yield an aliased specifier, which the text test
            // cannot predict, so only error-free trees are prefiltered.
            if !f.tree.root_node().has_error() && !may_alias(&f.rope.to_string(), &def.name) {
                continue;
            }
            let mut specs = vec![];
            collect_specifiers(f.tree.root_node(), &mut specs);
            for spec in specs {
                let (Some(name), Some(src)) = (spec.child_by_field_name("name"), source_of(spec))
                else {
                    continue;
                };
                let text = |n: Node| f.rope.byte_slice(n.byte_range()).to_string();
                if text(name) == def.name && index.specifier_reaches(file, &text(src), def.file) {
                    out.push((file, name.start_byte(), name.end_byte()));
                }
            }
        }
        out.sort();
        out
    }
}

/// Cheap text test that is never false for a file holding `name as alias`:
/// some whole-word `name` must be followed, past whitespace and comments, by
/// the word `as`. Files failing it skip the tree walk, which is the cost.
/// Anything unusual (non-ASCII bytes, `\r`, `\x0B`, `\x0C`) next to the name,
/// in the gap or after `as` may be JS whitespace or a line end, so it answers
/// true instead of modelling the full JS lexer.
fn may_alias(text: &str, name: &str) -> bool {
    let bytes = text.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'$';
    let odd = |b: u8| b >= 0x80 || matches!(b, b'\r' | 0x0B | 0x0C);
    text.match_indices(name).any(|(at, _)| {
        let end = at + name.len();
        let before = at.checked_sub(1).map(|i| bytes[i]);
        let after = bytes.get(end).copied();
        if before.is_some_and(odd) || after.is_some_and(odd) {
            return true;
        }
        if before.is_some_and(word) || after.is_some_and(word) {
            return false;
        }
        let mut i = end;
        loop {
            match bytes.get(i..) {
                Some([b, ..]) if odd(*b) => return true,
                Some([b, ..]) if b.is_ascii_whitespace() => i += 1,
                Some([b'/', b'/', ..]) => {
                    let len = text[i..].find('\n').unwrap_or(text.len() - i);
                    if bytes[i..i + len].iter().any(|&b| odd(b)) {
                        return true;
                    }
                    i += len;
                }
                Some([b'/', b'*', ..]) => match text[i + 2..].find("*/") {
                    Some(n) => i += n + 4,
                    None => return true,
                },
                Some([b'a', b's', rest @ ..]) => {
                    return rest.first().is_none_or(|&b| odd(b) || !word(b));
                }
                _ => return false,
            }
        }
    })
}

/// every aliased `import_specifier` in the tree, wherever it sits (imports
/// can be nested in namespaces, function bodies and other statements)
fn collect_specifiers<'t>(root: Node<'t>, out: &mut Vec<Node<'t>>) {
    let mut cursor = root.walk();
    'walk: loop {
        let node = cursor.node();
        if node.kind() == "import_specifier" {
            if node.child_by_field_name("alias").is_some() {
                out.push(node);
            }
        } else if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                break 'walk;
            }
        }
    }
}

/// the module string of the import statement holding a specifier, quotes
/// stripped by taking the `string_fragment`
fn source_of(spec: Node) -> Option<Node> {
    let mut n = spec.parent();
    while let Some(p) = n {
        if p.kind() == "import_statement" {
            let s = p.child_by_field_name("source")?;
            let mut c = s.walk();
            return s.children(&mut c).find(|k| k.kind() == "string_fragment");
        }
        n = p.parent();
    }
    None
}
