//! Cortex engine core: an incremental, cross-file semantic graph over
//! Tree-sitter, mutated through an intent protocol. See VISION.md.

pub mod builtins;
pub mod engine;
pub mod gitignore;
pub mod graph;
pub mod hierarchy;
pub mod highlight;
pub mod incremental;
pub mod index;
pub mod inherit;
pub mod inspect;
pub mod intent;
pub mod lang;
pub mod louvain;
pub mod module;
pub mod parse;
pub mod quickfix;
pub mod refgraph;
pub mod symbols;
pub mod tags;
pub mod types;
pub mod workspace;

pub use engine::Engine;
pub use highlight::{HlKind, HlSpan};
pub use intent::{Intent, IntentResult, QuickFix};
pub use lang::Lang;
pub use types::{Diagnostic, FileId, Severity, Symbol, SymbolKind, SymbolRole};
