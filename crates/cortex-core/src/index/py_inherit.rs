//! python member uses through class structure: a method a base class
//! defines, the declared type of a `self.attr`, and which subclasses may
//! override what a receiver of a known class calls.

use std::cell::{OnceCell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use super::members::is_member;
use super::Index;
use crate::lang::Lang;
use crate::python_classes::PyClass;
use crate::types::{Symbol, SymbolKind, SymbolRole};

/// Caps how many classes one upward walk visits, so a deep or tangled
/// hierarchy costs a bounded amount.
const MAX_CLASSES: usize = 64;

/// Class names of the project and who subclasses whom, by name.
#[derive(Default)]
pub(super) struct PyTables {
    known: HashSet<String>,
    subs: HashMap<String, Vec<String>>,
}

#[derive(Default)]
pub(super) struct PyMemo {
    tables: OnceCell<Rc<PyTables>>,
    descendants: RefCell<HashMap<String, Rc<HashSet<String>>>>,
}

impl<'g> Index<'g> {
    /// The one class def that `name`, written at `byte` in `file`, reaches.
    fn py_class_at(&self, file: u32, byte: usize, name: &str) -> Option<&'g Symbol> {
        let probe = Symbol {
            name: name.to_string(),
            role: SymbolRole::Ref,
            file,
            start_byte: byte,
            end_byte: byte,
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
        let mut defs: Vec<&Symbol> = self
            .resolve(&probe)
            .into_iter()
            .filter(|d| d.kind == SymbolKind::Class)
            .collect();
        defs.dedup_by_key(|d| (d.file, d.start_byte));
        match defs.as_slice() {
            [one] => Some(one),
            _ => None,
        }
    }

    fn py_class_info(&self, def: &Symbol) -> Option<&'g PyClass> {
        self.graph
            .py_classes_of(def.file)
            .iter()
            .find(|c| c.name_start == def.start_byte)
    }

    /// What `find` yields for the nearest classes, upward from `start`, that
    /// yield anything: a class that has its own answer hides its bases, so
    /// the nearest override wins. Unresolvable bases are skipped.
    fn py_walk_up<T>(
        &self,
        start: &'g Symbol,
        find: &impl Fn(&'g Symbol, &'g PyClass) -> Vec<T>,
    ) -> Vec<T> {
        let mut seen = HashSet::new();
        seen.insert((start.file, start.start_byte));
        self.py_walk(start, find, &mut seen)
    }

    fn py_walk<T>(
        &self,
        cls: &'g Symbol,
        find: &impl Fn(&'g Symbol, &'g PyClass) -> Vec<T>,
        seen: &mut HashSet<(u32, usize)>,
    ) -> Vec<T> {
        let Some(info) = self.py_class_info(cls) else {
            return vec![];
        };
        let own = find(cls, info);
        if !own.is_empty() {
            return own;
        }
        let mut out = Vec::new();
        for (base, at) in &info.bases {
            if seen.len() >= MAX_CLASSES {
                break;
            }
            let Some(def) = self.py_class_at(cls.file, *at, base) else {
                continue;
            };
            if seen.insert((def.file, def.start_byte)) {
                out.extend(self.py_walk(def, find, seen));
            }
        }
        out
    }

    /// The method `m` reaches on a base of class `ty` (a name written at the
    /// use). `None` unless the nearest bases that define it agree on one def.
    pub(super) fn py_inherited(&self, m: &Symbol, ty: &str) -> Option<Vec<&'g Symbol>> {
        let start = self.py_class_at(m.file, m.start_byte, ty)?;
        let mut found = self.py_walk_up(start, &|cls, _| {
            self.defs
                .get(&(Some(Lang::Python), m.name.as_str()))
                .into_iter()
                .flatten()
                .copied()
                .filter(|d| is_member(d, Some(Lang::Python)))
                .filter(|d| d.file == cls.file && d.container.as_deref() == Some(&cls.name))
                .collect()
        });
        found.dedup_by_key(|d| (d.file, d.start_byte));
        (found.len() == 1).then_some(found)
    }

    /// The type annotated for `self.attr` in the class named `class` that
    /// encloses the use `m`, searching the class then its bases. `spec` is
    /// `Class.attr`. `None` when undeclared or the declarations disagree.
    pub(super) fn py_attr_type(&self, m: &Symbol, spec: &str) -> Option<String> {
        let (class, attr) = spec.split_once('.')?;
        let start = self.py_class_at(m.file, m.start_byte, class)?;
        let mut types = self.py_walk_up(start, &|_, info| {
            info.attrs
                .iter()
                .filter(|(a, _)| a == attr)
                .map(|(_, t)| t.clone())
                .collect()
        });
        types.dedup();
        match types.as_slice() {
            [one] => Some(one.clone()),
            _ => None,
        }
    }

    fn py_tables(&self) -> Rc<PyTables> {
        self.memo
            .py
            .tables
            .get_or_init(|| {
                let mut t = PyTables::default();
                for (_, c) in self.graph.py_classes() {
                    t.known.insert(c.name.clone());
                    for (base, _) in &c.bases {
                        t.subs.entry(base.clone()).or_default().push(c.name.clone());
                    }
                }
                Rc::new(t)
            })
            .clone()
    }

    fn py_descendants(&self, ty: &str) -> Rc<HashSet<String>> {
        if let Some(d) = self.memo.py.descendants.borrow().get(ty) {
            return d.clone();
        }
        let tables = self.py_tables();
        let mut out = HashSet::new();
        let mut todo = vec![ty.to_string()];
        while let Some(n) = todo.pop() {
            for sub in tables.subs.get(&n).into_iter().flatten() {
                if out.insert(sub.clone()) {
                    todo.push(sub.clone());
                }
            }
        }
        let out = Rc::new(out);
        self.memo
            .py
            .descendants
            .borrow_mut()
            .insert(ty.to_string(), out.clone());
        out
    }

    /// The same-named methods elsewhere a receiver of project class `ty`
    /// may still reach: overrides in its subclasses. A class that is not in
    /// the project keeps every candidate.
    pub(super) fn py_narrow_to_subclasses(
        &self,
        ty: &str,
        rest: Vec<&'g Symbol>,
    ) -> Vec<&'g Symbol> {
        if !self.py_tables().known.contains(ty) {
            return rest;
        }
        let subs = self.py_descendants(ty);
        rest.into_iter()
            .filter(|d| d.container.as_deref().is_some_and(|c| subs.contains(c)))
            .collect()
    }
}
