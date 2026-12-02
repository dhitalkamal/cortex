use std::time::Duration;

use crate::types::FileId;

/// A semantic mutation. Both humans and AI emit intents; the engine compiles
/// them into validated edits. `Edit` is the low-level surface for keystrokes;
/// `Rename` is a cross-file semantic operation resolved through the graph.
#[derive(Clone, Debug)]
pub enum Intent {
    Edit {
        file: FileId,
        start: usize,
        old_end: usize,
        text: String,
    },
    Rename {
        file: FileId,
        byte: usize,
        to: String,
    },
    Extract {
        file: FileId,
        start: usize,
        end: usize,
        name: String,
    },
    /// Inline a local variable: replace its in-scope uses with its initializer
    /// and remove the declaration. `byte` points at the variable (its
    /// declaration or a use).
    InlineVariable { file: FileId, byte: usize },
}

/// A suggested edit that resolves a diagnostic. Applied through the same
/// `Intent` path humans and the agent share.
#[derive(Clone, Debug)]
pub struct QuickFix {
    pub title: String,
    pub file: FileId,
    pub start: usize,
    pub old_end: usize,
    pub text: String,
}

impl QuickFix {
    pub fn to_intent(&self) -> Intent {
        Intent::Edit {
            file: self.file,
            start: self.start,
            old_end: self.old_end,
            text: self.text.clone(),
        }
    }
}

/// What an applied intent cost, split so the spike can see where time goes:
/// incremental reparse vs. symbol re-extraction.
#[derive(Clone, Debug, Default)]
pub struct IntentResult {
    pub files_touched: usize,
    pub occurrences: usize,
    /// Files a rename actually edited.
    pub touched: Vec<FileId>,
    pub parse: Duration,
    pub diff: Duration,
    pub extract: Duration,
    pub shift: Duration,
}

impl IntentResult {
    pub fn total(&self) -> Duration {
        self.parse + self.diff + self.extract + self.shift
    }
}
