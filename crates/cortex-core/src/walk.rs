//! Fast parent lookup for the extraction pass. `Node::parent` walks down from
//! the root on every call and scans every earlier sibling at each level, so a
//! statement in the middle of a file with thousands of siblings pays for all
//! of them, and ancestor walks pay it again per level. Extraction asks for
//! the parents of nodes in nearly document order, so one cursor that stays
//! near the last answer finds the next one by moving a few steps.

use std::cell::RefCell;

use tree_sitter::{Node, TreeCursor};

/// A way to ask for a node's parent: the cursor-backed `Walker` during
/// extraction, `Plain` (the tree's own lookup) anywhere a walker is not at hand.
pub(crate) trait Up<'t> {
    fn up(&self, node: Node<'t>) -> Option<Node<'t>>;
}

pub(crate) struct Plain;

impl<'t> Up<'t> for Plain {
    fn up(&self, node: Node<'t>) -> Option<Node<'t>> {
        node.parent()
    }
}

impl<'t> Up<'t> for Walker<'t> {
    fn up(&self, node: Node<'t>) -> Option<Node<'t>> {
        self.parent(node)
    }
}

pub(crate) struct Walker<'t> {
    state: RefCell<State<'t>>,
}

// the cursor sits on `path.last()`; `path` is the root-to-cursor chain, so a
// parent or ancestor of the cursor's node is answered without moving it
struct State<'t> {
    cursor: TreeCursor<'t>,
    path: Vec<Node<'t>>,
}

fn contains(outer: Node, inner: Node) -> bool {
    outer.start_byte() <= inner.start_byte() && inner.end_byte() <= outer.end_byte()
}

impl<'t> Walker<'t> {
    pub(crate) fn new(root: Node<'t>) -> Self {
        Self {
            state: RefCell::new(State {
                cursor: root.walk(),
                path: vec![root],
            }),
        }
    }

    /// The same answer as `node.parent()`.
    pub(crate) fn parent(&self, node: Node<'t>) -> Option<Node<'t>> {
        let mut st = self.state.borrow_mut();
        if let Some(i) = st.path.iter().rposition(|n| n.id() == node.id()) {
            return i.checked_sub(1).map(|p| st.path[p]);
        }
        match st.seek(node) {
            Some(parent) => parent,
            None => node.parent(),
        }
    }
}

impl<'t> State<'t> {
    // moves the cursor onto `node`; `Some(parent)` when it got there, `None`
    // to fall back to the tree's own lookup
    fn seek(&mut self, node: Node<'t>) -> Option<Option<Node<'t>>> {
        // climb to a node holding the target, taking later siblings first:
        // the cursor usually sits just before the next target
        loop {
            let at = *self.path.last()?;
            if contains(at, node) {
                break;
            }
            if at.end_byte() <= node.start_byte() && self.cursor.goto_next_sibling() {
                *self.path.last_mut()? = self.cursor.node();
                continue;
            }
            if self.path.len() == 1 || !self.cursor.goto_parent() {
                return None;
            }
            self.path.pop();
        }
        // descend, scanning each parent's children forward
        while self.path.last()?.id() != node.id() {
            // jumps over the children that end before the target
            self.cursor.goto_first_child_for_byte(node.start_byte())?;
            self.path.push(self.cursor.node());
            while !contains(*self.path.last()?, node) {
                if !self.cursor.goto_next_sibling() {
                    return None;
                }
                *self.path.last_mut()? = self.cursor.node();
            }
        }
        let n = self.path.len();
        Some(n.checked_sub(2).map(|p| self.path[p]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::{Language, Parser};

    fn all_nodes<'t>(root: Node<'t>) -> Vec<Node<'t>> {
        let mut out = vec![];
        let mut c = root.walk();
        'walk: loop {
            out.push(c.node());
            if c.goto_first_child() {
                continue;
            }
            loop {
                if c.goto_next_sibling() {
                    break;
                }
                if !c.goto_parent() {
                    break 'walk;
                }
            }
        }
        out
    }

    fn check(language: Language, src: &str) {
        let mut p = Parser::new();
        p.set_language(&language).unwrap();
        let tree = p.parse(src, None).unwrap();
        let nodes = all_nodes(tree.root_node());
        let w = Walker::new(tree.root_node());
        let want = |n: Node| n.parent().map(|p| p.id());
        // document order, then reversed, then strided: every finger move
        for n in &nodes {
            assert_eq!(w.parent(*n).map(|p| p.id()), want(*n));
        }
        for n in nodes.iter().rev() {
            assert_eq!(w.parent(*n).map(|p| p.id()), want(*n));
        }
        for i in (0..nodes.len()).map(|i| (i * 7919) % nodes.len()) {
            assert_eq!(w.parent(nodes[i]).map(|p| p.id()), want(nodes[i]));
        }
    }

    #[test]
    fn parents_match_node_parent_in_every_language() {
        check(
            tree_sitter_rust::LANGUAGE.into(),
            "mod a { pub fn f(x: i32) -> i32 { let y = x + 1; y } }\nstruct S<T>(T);\nimpl<T> S<T> { fn g(&self) {} }\n",
        );
        check(
            tree_sitter_python::LANGUAGE.into(),
            "class A(B):\n    @dec\n    def f(self, x=1):\n        return [y for y in x]\n\ndef g():\n    pass\n",
        );
        check(
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            "export class A { m(x: number) { return x; } }\nnamespace N.M { export const k = 1; }\nconst f = (a) => { if (a) { return a; } };\n",
        );
        check(
            tree_sitter_go::LANGUAGE.into(),
            "package a\nfunc (c *C) M(x int) int { for i := 0; i < x; i++ { x += i }; return x }\n",
        );
    }

    #[test]
    fn parents_match_with_error_nodes() {
        check(
            tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            "function f<in T>(a: T { const x = ; }\nclass { \n",
        );
    }
}
