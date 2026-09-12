//! GPUI-free editing logic: keystroke → action → engine edit + selection move.
//! Kept separate so it is unit-testable without a window.

use cortex_core::{Engine, FileId, Intent};

/// The cursor and (optional) selection anchor, as byte offsets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sel {
    pub pos: usize,
    pub anchor: Option<usize>,
}

impl Sel {
    pub fn at(pos: usize) -> Self {
        Self { pos, anchor: None }
    }

    /// The non-empty selected byte range, if any.
    pub fn range(&self) -> Option<(usize, usize)> {
        self.anchor
            .map(|a| (a.min(self.pos), a.max(self.pos)))
            .filter(|(a, b)| a < b)
    }
}

/// A snapshot of the whole editor's mutable state, for undo/redo.
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub files: Vec<(FileId, String)>,
    pub active: FileId,
    pub sel: Sel,
}

/// Undo/redo as two snapshot stacks. Recording a new snapshot clears the redo
/// stack (the standard linear-history model).
#[derive(Default)]
pub struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
}

impl History {
    pub fn record(&mut self, snapshot: Snapshot) {
        self.undo.push(snapshot);
        self.redo.clear();
    }

    pub fn undo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let previous = self.undo.pop()?;
        self.redo.push(current);
        Some(previous)
    }

    pub fn redo(&mut self, current: Snapshot) -> Option<Snapshot> {
        let next = self.redo.pop()?;
        self.undo.push(current);
        Some(next)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Insert(String),
    Backspace,
    Move(Dir, bool),
    SelectAll,
    Ignore,
}

pub fn action_for(key: &str, key_char: Option<&str>, cmd_or_ctrl: bool, shift: bool) -> Action {
    if cmd_or_ctrl {
        return if key == "a" {
            Action::SelectAll
        } else {
            Action::Ignore
        };
    }
    match key {
        "backspace" => Action::Backspace,
        "enter" => Action::Insert("\n".into()),
        "tab" => Action::Insert("    ".into()),
        "left" => Action::Move(Dir::Left, shift),
        "right" => Action::Move(Dir::Right, shift),
        "up" => Action::Move(Dir::Up, shift),
        "down" => Action::Move(Dir::Down, shift),
        _ => match key_char {
            Some(c) if !c.is_empty() && !c.chars().any(|ch| ch.is_control()) => {
                Action::Insert(c.to_string())
            }
            _ => Action::Ignore,
        },
    }
}

/// Apply an action against the engine, returning the new selection state.
pub fn apply_action(engine: &mut Engine, file: FileId, sel: Sel, action: Action) -> Sel {
    match action {
        Action::Insert(s) => {
            let base = delete_range(engine, file, sel);
            engine.apply(Intent::Edit {
                file,
                start: base,
                old_end: base,
                text: s.clone(),
            });
            Sel::at(base + s.len())
        }
        Action::Backspace => {
            if sel.range().is_some() {
                Sel::at(delete_range(engine, file, sel))
            } else if sel.pos == 0 {
                Sel::at(0)
            } else {
                let text = engine.text(file);
                let prev = prev_boundary(&text, sel.pos);
                engine.apply(Intent::Edit {
                    file,
                    start: prev,
                    old_end: sel.pos,
                    text: String::new(),
                });
                Sel::at(prev)
            }
        }
        Action::Move(dir, extend) => {
            let text = engine.text(file);
            let pos = move_pos(&text, sel.pos, dir);
            let anchor = extend.then(|| sel.anchor.unwrap_or(sel.pos));
            Sel { pos, anchor }
        }
        Action::SelectAll => {
            let len = engine.text(file).len();
            Sel {
                pos: len,
                anchor: Some(0),
            }
        }
        Action::Ignore => sel,
    }
}

/// Delete the current selection (if any) and return the offset to continue at.
fn delete_range(engine: &mut Engine, file: FileId, sel: Sel) -> usize {
    match sel.range() {
        Some((a, b)) => {
            engine.apply(Intent::Edit {
                file,
                start: a,
                old_end: b,
                text: String::new(),
            });
            a
        }
        None => sel.pos,
    }
}

fn move_pos(text: &str, pos: usize, dir: Dir) -> usize {
    match dir {
        Dir::Left => prev_boundary(text, pos),
        Dir::Right => next_boundary(text, pos),
        Dir::Up => move_vertical(text, pos, -1),
        Dir::Down => move_vertical(text, pos, 1),
    }
}

fn prev_boundary(s: &str, i: usize) -> usize {
    let mut j = i.min(s.len());
    if j == 0 {
        return 0;
    }
    j -= 1;
    while !s.is_char_boundary(j) {
        j -= 1;
    }
    j
}

fn next_boundary(s: &str, i: usize) -> usize {
    let mut j = i + 1;
    if j >= s.len() {
        return s.len();
    }
    while j < s.len() && !s.is_char_boundary(j) {
        j += 1;
    }
    j
}

fn line_starts(s: &str) -> Vec<usize> {
    let mut starts = vec![0];
    for (i, ch) in s.char_indices() {
        if ch == '\n' {
            starts.push(i + 1);
        }
    }
    starts
}

/// (line index, byte column within that line) for a cursor offset.
pub fn line_col(s: &str, cursor: usize) -> (usize, usize) {
    let starts = line_starts(s);
    let mut line = 0;
    for (idx, &start) in starts.iter().enumerate() {
        if start <= cursor {
            line = idx;
        } else {
            break;
        }
    }
    (line, cursor - starts[line])
}

fn move_vertical(s: &str, cursor: usize, dir: i32) -> usize {
    let starts = line_starts(s);
    let (line, col) = line_col(s, cursor);
    let target = line as i32 + dir;
    if target < 0 || target as usize >= starts.len() {
        return cursor;
    }
    let tl = target as usize;
    let line_start = starts[tl];
    let line_end = starts.get(tl + 1).map(|n| n - 1).unwrap_or(s.len());
    let mut pos = line_start + col.min(line_end - line_start);
    while pos < s.len() && !s.is_char_boundary(pos) {
        pos += 1;
    }
    pos
}

#[cfg(test)]
mod tests {
    use super::*;

    fn engine_with(src: &str) -> (Engine, FileId) {
        let mut engine = Engine::new();
        let f = engine.open("t.rs", src);
        (engine, f)
    }

    #[test]
    fn insert_then_backspace_round_trips() {
        let (mut e, f) = engine_with("fn a() {}\n");
        let s = apply_action(&mut e, f, Sel::at(0), Action::Insert("x".into()));
        assert_eq!(s, Sel::at(1));
        let s = apply_action(&mut e, f, s, Action::Backspace);
        assert_eq!(s, Sel::at(0));
        assert_eq!(e.text(f), "fn a() {}\n");
    }

    #[test]
    fn typing_updates_the_graph_live() {
        let (mut e, f) = engine_with("");
        let mut sel = Sel::at(0);
        for ch in "fn hi() {}".chars() {
            sel = apply_action(&mut e, f, sel, Action::Insert(ch.to_string()));
        }
        assert!(e.graph().definitions().iter().any(|d| d.name == "hi"));
    }

    #[test]
    fn shift_move_extends_and_typing_replaces_selection() {
        let (mut e, f) = engine_with("abcd");
        // Select "ab" with two shift-rights from the start.
        let mut sel = apply_action(&mut e, f, Sel::at(0), Action::Move(Dir::Right, true));
        sel = apply_action(&mut e, f, sel, Action::Move(Dir::Right, true));
        assert_eq!(sel.range(), Some((0, 2)));
        // Typing replaces the selection.
        let sel = apply_action(&mut e, f, sel, Action::Insert("X".into()));
        assert_eq!(e.text(f), "Xcd");
        assert_eq!(sel, Sel::at(1));
    }

    #[test]
    fn select_all_then_backspace_clears() {
        let (mut e, f) = engine_with("hello\nworld\n");
        let sel = apply_action(&mut e, f, Sel::at(0), Action::SelectAll);
        assert_eq!(sel.range(), Some((0, 12)));
        let sel = apply_action(&mut e, f, sel, Action::Backspace);
        assert_eq!(e.text(f), "");
        assert_eq!(sel, Sel::at(0));
    }

    fn snap(text: &str) -> Snapshot {
        Snapshot {
            files: vec![(0, text.to_string())],
            active: 0,
            sel: Sel::at(0),
        }
    }

    #[test]
    fn history_undo_then_redo() {
        let mut h = History::default();
        h.record(snap("v0")); // state was v0 before editing to v1
        h.record(snap("v1")); // state was v1 before editing to v2

        // Current state is v2; undo twice walks back to v0.
        let a = h.undo(snap("v2")).unwrap();
        assert_eq!(a.files[0].1, "v1");
        let b = h.undo(a.clone()).unwrap();
        assert_eq!(b.files[0].1, "v0");
        // Redo returns forward to v1.
        let c = h.redo(b.clone()).unwrap();
        assert_eq!(c.files[0].1, "v1");
    }

    #[test]
    fn action_mapping() {
        assert_eq!(action_for("a", Some("a"), true, false), Action::SelectAll);
        assert_eq!(
            action_for("left", None, false, true),
            Action::Move(Dir::Left, true)
        );
        assert_eq!(
            action_for("left", None, false, false),
            Action::Move(Dir::Left, false)
        );
        assert_eq!(
            action_for("x", Some("x"), false, false),
            Action::Insert("x".into())
        );
    }
}
