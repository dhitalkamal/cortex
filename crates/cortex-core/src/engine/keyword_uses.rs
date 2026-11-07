//! `self` / `super` path keywords and the `Self` type as uses of what they
//! name, the rust-analyzer convention. Found on demand from the syntax trees
//! and never stored in the graph, so they are navigation only: rename never
//! rewrites a keyword, and they never keep an item alive.

use tree_sitter::Node;

use super::Engine;
use crate::index::Index;
use crate::lang::Lang;
use crate::types::{FileId, Symbol, SymbolKind, SymbolRole};

impl Engine {
    /// The keyword uses of `def`: `self`/`super` naming its module, or `Self`
    /// naming its type inside its own impls.
    pub fn keyword_uses(&self, def: &Symbol) -> Vec<Symbol> {
        self.keyword_uses_in(&Index::new(&self.graph), def)
    }

    /// `keyword_uses` with an index the caller already built.
    pub fn keyword_uses_in(&self, index: &Index, def: &Symbol) -> Vec<Symbol> {
        if self.files.get(&def.file).map(|s| s.lang) != Some(Lang::Rust) {
            return vec![];
        }
        match def.kind {
            SymbolKind::Module => self.module_keyword_uses(index, def),
            SymbolKind::Struct | SymbolKind::Enum => self.self_type_uses(index, def),
            _ => vec![],
        }
    }

    fn module_keyword_uses(&self, index: &Index, def: &Symbol) -> Vec<Symbol> {
        let Some(decl) = self.node_at(def.file, def.start_byte) else {
            return vec![];
        };
        let mut target = self.module_at(index, def.file, decl);
        target.push(def.name.clone());
        let mut out = Vec::new();
        // `self` / `super` name a file's own module or an ancestor, so only
        // files inside the target module's subtree can hold such a use
        let below = |file: FileId| {
            index
                .module_path_of(file)
                .starts_with(&target[..target.len() - 1])
        };
        for (&file, st) in self
            .files
            .iter()
            .filter(|(f, s)| s.lang == Lang::Rust && below(**f))
        {
            let rope = &st.rope;
            walk(st.tree.root_node(), &mut |n| {
                // the node kind is a cheap check; reading text for every node
                // of every file is what made this slow
                if n.kind() != "self" && n.kind() != "super" {
                    return;
                }
                let text = rope.byte_slice(n.byte_range());
                let Some(steps) = keyword_prefix(n, rope) else {
                    return;
                };
                let mut module = self.module_at(index, file, n);
                for step in steps {
                    if step == "super" && module.pop().is_none() {
                        return;
                    }
                }
                if module == target {
                    out.push(keyword_symbol(file, n, &text.to_string()));
                }
            });
        }
        out
    }

    fn self_type_uses(&self, index: &Index, def: &Symbol) -> Vec<Symbol> {
        let mut out = Vec::new();
        // a `Self` use of X needs an `impl X` in the file, so a file that
        // never names X has none
        let names = |file: FileId| self.graph.symbols_of(file).any(|s| s.name == def.name);
        for (&file, st) in self
            .files
            .iter()
            .filter(|(f, s)| s.lang == Lang::Rust && names(**f))
        {
            let rope = &st.rope;
            walk(st.tree.root_node(), &mut |n| {
                // `Self` is a type_identifier (types) or identifier (paths);
                // check the kind and length before reading text
                if !matches!(n.kind(), "type_identifier" | "identifier")
                    || n.byte_range().len() != 4
                    || rope.byte_slice(n.byte_range()) != "Self"
                {
                    return;
                }
                let Some(impl_ty) = enclosing_impl_type(n) else {
                    return;
                };
                if crate::symbol_meta::container_of(n, rope, &crate::walk::Plain).as_deref()
                    != Some(def.name.as_str())
                {
                    return;
                }
                // the impl's type name must resolve to this very definition
                let probe = Symbol {
                    name: def.name.clone(),
                    role: SymbolRole::Ref,
                    file,
                    start_byte: impl_ty.start_byte(),
                    end_byte: impl_ty.end_byte(),
                    scope: None,
                    kind: SymbolKind::TypeRef,
                    module: None,
                    container: None,
                    exported: false,
                    attributed: false,
                    quiet: true,
                    inline_mod: None,
                    trait_impl: false,
                };
                let same = index
                    .resolve(&probe)
                    .iter()
                    .any(|d| d.file == def.file && d.start_byte == def.start_byte);
                if same {
                    out.push(keyword_symbol(file, n, "Self"));
                }
            });
        }
        out
    }

    fn node_at(&self, file: FileId, byte: usize) -> Option<Node<'_>> {
        let st = self.files.get(&file)?;
        st.tree.root_node().descendant_for_byte_range(byte, byte)
    }

    /// The module a node sits in: its file's module plus enclosing inline
    /// `mod x { .. }` bodies.
    fn module_at(&self, index: &Index, file: FileId, node: Node) -> Vec<String> {
        let mut module = index.module_path_of(file);
        let Some(st) = self.files.get(&file) else {
            return module;
        };
        let mut inline = Vec::new();
        let mut cur = node.parent();
        while let Some(p) = cur {
            if p.kind() == "mod_item" && p.child_by_field_name("body").is_some() {
                if let Some(name) = p.child_by_field_name("name") {
                    inline.push(st.rope.byte_slice(name.byte_range()).to_string());
                }
            }
            cur = p.parent();
        }
        inline.reverse();
        module.extend(inline);
        module
    }
}

/// The `self` / `super` steps a keyword node stands for, when it heads a path
/// or continues a path made only of such keywords (`super::super`), or sits
/// in a visibility (`pub(super)`); `None` elsewhere (`self.x`, `&self`,
/// `use a::{self}`).
fn keyword_prefix(node: Node, rope: &ropey::Rope) -> Option<Vec<String>> {
    let parent = node.parent()?;
    let text = |n: Node| rope.byte_slice(n.byte_range()).to_string();
    // `pub(super)` / `pub(self)` names a module too
    if parent.kind() == "visibility_modifier" {
        return Some(vec![text(node)]);
    }
    if !matches!(
        parent.kind(),
        "scoped_identifier" | "scoped_type_identifier" | "scoped_use_list"
    ) {
        return None;
    }
    if parent.child_by_field_name("path") == Some(node) {
        return Some(vec![text(node)]);
    }
    if parent.child_by_field_name("name") == Some(node) {
        let head = parent.child_by_field_name("path")?;
        let steps: Vec<String> = text(head).split("::").map(str::to_string).collect();
        if steps.iter().all(|s| s == "self" || s == "super") {
            let mut all = steps;
            all.push(text(node));
            return Some(all);
        }
    }
    None
}

/// The type node of the `impl` a node sits in (`impl X` / `impl T for X`).
fn enclosing_impl_type(node: Node) -> Option<Node> {
    let mut cur = node.parent();
    while let Some(p) = cur {
        if p.kind() == "impl_item" {
            return p.child_by_field_name("type");
        }
        cur = p.parent();
    }
    None
}

fn keyword_symbol(file: FileId, node: Node, name: &str) -> Symbol {
    Symbol {
        name: name.to_string(),
        role: SymbolRole::Ref,
        file,
        start_byte: node.start_byte(),
        end_byte: node.end_byte(),
        scope: None,
        kind: SymbolKind::Reference,
        module: None,
        container: None,
        exported: false,
        attributed: false,
        quiet: true,
        inline_mod: None,
        trait_impl: false,
    }
}

fn walk<'t>(node: Node<'t>, f: &mut impl FnMut(Node<'t>)) {
    let mut cursor = node.walk();
    loop {
        f(cursor.node());
        if cursor.goto_first_child() {
            continue;
        }
        while !cursor.goto_next_sibling() {
            if !cursor.goto_parent() {
                return;
            }
        }
    }
}
