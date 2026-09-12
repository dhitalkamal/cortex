use cortex_core::{Engine, FileId, HlKind, Intent};
use gpui::{Context, FocusHandle, KeyDownEvent, SharedString};

/// Darcula-ish token colors.
fn hl_color(kind: HlKind) -> u32 {
    match kind {
        HlKind::Keyword => 0xcc7832,
        HlKind::Type => 0x4ec9b0,
        HlKind::Function => 0xffc66d,
        HlKind::String => 0x6a8759,
        HlKind::Number => 0x6897bb,
        HlKind::Comment => 0x808080,
        HlKind::Constant => 0x9876aa,
    }
}

use crate::edit::{self, Sel};
use crate::model::SOURCES;

/// A structure-panel row, precomputed so render doesn't touch the graph.
pub struct DefView {
    pub glyph: &'static str,
    pub kind: &'static str,
    pub name: String,
    pub path: String,
    pub refs: usize,
    pub file: FileId,
    pub byte: usize,
}

/// A problems-bar row, precomputed.
pub struct DiagView {
    pub location: String,
    pub message: String,
}

/// Everything the view needs, derived from the engine once per edit/file-switch
/// so scroll and cursor-move renders never recompute the semantic graph.
/// A colored run within a line: byte columns `[start, end)` in the given color.
pub type ColorRun = (usize, usize, u32);

#[derive(Default)]
pub struct ViewCache {
    pub symbol_count: usize,
    pub defs: Vec<DefView>,
    pub diags: Vec<DiagView>,
    pub lines: Vec<SharedString>,
    pub starts: Vec<usize>,
    pub runs: Vec<Vec<ColorRun>>,
    /// Per-line diagnostic column ranges in the active file (for red underlines).
    pub diag_runs: Vec<Vec<(usize, usize)>>,
}

/// The editor state: a live engine, the open files, and the selection in the
/// active file. This is both the GPUI view and the human consumer of the graph.
pub struct CortexApp {
    pub engine: Engine,
    pub files: Vec<(FileId, String)>,
    pub active: FileId,
    pub sel: Sel,
    pub history: edit::History,
    pub cache: ViewCache,
    pub focus: FocusHandle,
    pub focused: bool,
}

impl CortexApp {
    /// Open the built-in demo files.
    pub fn new(cx: &mut Context<Self>) -> Self {
        let demo = SOURCES
            .iter()
            .map(|(p, s)| (p.to_string(), s.to_string()))
            .collect();
        Self::with_sources(cx, demo)
    }

    /// Open a given set of (path, contents) files.
    pub fn with_sources(cx: &mut Context<Self>, sources: Vec<(String, String)>) -> Self {
        let mut engine = Engine::new();
        let mut files = Vec::new();
        for (path, src) in &sources {
            files.push((engine.open(path, src), path.clone()));
        }
        let active = files.first().map(|(id, _)| *id).unwrap_or(0);
        let mut app = Self {
            engine,
            files,
            active,
            sel: Sel::at(0),
            history: edit::History::default(),
            cache: ViewCache::default(),
            focus: cx.focus_handle(),
            focused: false,
        };
        app.rebuild_cache();
        app
    }

    /// Recompute all derived view data from the engine. Called after edits and
    /// file switches — never on scroll or cursor move.
    pub fn rebuild_cache(&mut self) {
        let (symbol_count, defs, diags, active_diag_ranges) = {
            let graph = self.engine.graph();
            let symbol_count = graph.symbol_count();
            let defs: Vec<DefView> = graph
                .definitions()
                .into_iter()
                .map(|d| DefView {
                    refs: graph.usages(&d).len(),
                    glyph: d.kind.glyph(),
                    kind: d.kind.label(),
                    path: self.path_of(d.file).to_string(),
                    file: d.file,
                    byte: d.start_byte,
                    name: d.name,
                })
                .collect();
            let all = self.engine.diagnostics();
            let diags: Vec<DiagView> = all
                .iter()
                .map(|d| {
                    let line = self
                        .engine
                        .line_of(d.file, d.start_byte)
                        .map(|(l, _, _)| l + 1)
                        .unwrap_or(0);
                    DiagView {
                        location: format!("{}:{}", self.path_of(d.file), line),
                        message: d.message.clone(),
                    }
                })
                .collect();
            let active_diag_ranges: Vec<(usize, usize)> = all
                .iter()
                .filter(|d| d.file == self.active)
                .map(|d| (d.start_byte, d.end_byte))
                .collect();
            (symbol_count, defs, diags, active_diag_ranges)
        };

        let text = self.engine.text(self.active);
        let mut lines = Vec::new();
        let mut starts = Vec::new();
        let mut acc = 0usize;
        for line in text.split('\n') {
            starts.push(acc);
            acc += line.len() + 1;
            lines.push(SharedString::from(line.to_string()));
        }

        // Distribute highlight spans into per-line color runs (line-local cols).
        let mut runs: Vec<Vec<ColorRun>> = vec![Vec::new(); lines.len()];
        for span in self.engine.highlights(self.active) {
            let color = hl_color(span.kind);
            // A span may straddle lines; clip it to each line it covers.
            let first = starts
                .partition_point(|&s| s <= span.start)
                .saturating_sub(1);
            for line_idx in first..lines.len() {
                let ls = starts[line_idx];
                let le = ls + lines[line_idx].len();
                if ls >= span.end {
                    break;
                }
                let lo = span.start.max(ls);
                let hi = span.end.min(le);
                if lo < hi {
                    runs[line_idx].push((lo - ls, hi - ls, color));
                }
            }
        }

        // Distribute active-file diagnostics into per-line column ranges.
        let mut diag_runs: Vec<Vec<(usize, usize)>> = vec![Vec::new(); lines.len()];
        for (ds, de) in active_diag_ranges {
            let first = starts.partition_point(|&s| s <= ds).saturating_sub(1);
            for line_idx in first..lines.len() {
                let ls = starts[line_idx];
                let le = ls + lines[line_idx].len();
                if ls >= de {
                    break;
                }
                let lo = ds.max(ls);
                let hi = de.min(le);
                if lo < hi {
                    diag_runs[line_idx].push((lo - ls, hi - ls));
                }
            }
        }

        self.cache = ViewCache {
            symbol_count,
            defs,
            diags,
            lines,
            starts,
            runs,
            diag_runs,
        };
    }

    /// Write the active file back to disk if it came from a real path.
    fn save_active(&self) {
        let path = self.path_of(self.active).to_string();
        if std::path::Path::new(&path).exists() {
            let _ = std::fs::write(&path, self.engine.text(self.active));
        }
    }

    fn snapshot(&self) -> edit::Snapshot {
        edit::Snapshot {
            files: self
                .files
                .iter()
                .map(|(id, _)| (*id, self.engine.text(*id)))
                .collect(),
            active: self.active,
            sel: self.sel,
        }
    }

    fn restore(&mut self, snap: edit::Snapshot) {
        for (file, text) in &snap.files {
            self.engine.set_text(*file, text);
        }
        self.active = snap.active;
        self.sel = snap.sel;
    }

    pub fn path_of(&self, file: FileId) -> &str {
        self.files
            .iter()
            .find(|(id, _)| *id == file)
            .map(|(_, p)| p.as_str())
            .unwrap_or("?")
    }

    pub fn handle_key(&mut self, event: &KeyDownEvent) {
        let ks = &event.keystroke;
        let cmd = ks.modifiers.platform || ks.modifiers.control;

        // Cmd/Ctrl+Z undo, +Shift redo.
        if cmd && ks.key == "z" {
            let current = self.snapshot();
            let restored = if ks.modifiers.shift {
                self.history.redo(current)
            } else {
                self.history.undo(current)
            };
            if let Some(snap) = restored {
                self.restore(snap);
                self.rebuild_cache();
            }
            return;
        }
        // Cmd/Ctrl+S saves the active file to disk (if it came from a path).
        if cmd && ks.key == "s" {
            self.save_active();
            return;
        }
        // Alt+Enter: apply the quick-fix under the cursor, if any.
        if ks.modifiers.alt && ks.key == "enter" {
            if let Some(fix) = self
                .engine
                .quick_fixes(self.active, self.sel.pos)
                .into_iter()
                .next()
            {
                self.history.record(self.snapshot());
                self.engine.apply(fix.to_intent());
                self.rebuild_cache();
            }
            return;
        }
        // Alt+M: extract the current selection into a new function.
        if ks.modifiers.alt && ks.key == "m" {
            if let Some((a, b)) = self.sel.range() {
                self.history.record(self.snapshot());
                self.engine.apply(Intent::Extract {
                    file: self.active,
                    start: a,
                    end: b,
                    name: "extracted".into(),
                });
                self.sel = Sel::at(a);
                self.rebuild_cache();
            }
            return;
        }
        let action = edit::action_for(&ks.key, ks.key_char.as_deref(), cmd, ks.modifiers.shift);
        let mutates = matches!(action, edit::Action::Insert(_) | edit::Action::Backspace);
        if mutates {
            self.history.record(self.snapshot());
        }
        self.sel = edit::apply_action(&mut self.engine, self.active, self.sel, action);
        if mutates {
            self.rebuild_cache();
        }
    }

    /// Switch the active file and move the cursor — used by structure-panel
    /// clicks. Rebuilds the cache since the visible file changed.
    pub fn go_to(&mut self, file: FileId, byte: usize) {
        self.active = file;
        self.sel = Sel::at(byte);
        self.rebuild_cache();
    }
}
