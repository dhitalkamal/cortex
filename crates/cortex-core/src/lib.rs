//! Cortex engine core: an incremental, cross-file semantic graph over
//! Tree-sitter, mutated through an intent protocol. See VISION.md.

pub mod builtins;
mod cargo;
mod crate_alias;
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
mod ts_builtins;
mod ts_default;
mod ts_lib_names;
#[macro_use]
mod ts_queries;
pub mod lang;
pub mod louvain;
mod member_refs;
pub mod module;
pub mod parse;
pub mod quickfix;
pub mod refgraph;
mod python_locals;
mod python_refs;
mod rust_blocks;
mod rust_format;
mod rust_infer_queries;
mod rust_inspect;
mod rust_locals;
mod rust_paths;
mod scope;
mod symbol_imports;
mod symbol_infer;
mod symbol_lang;
mod symbol_meta;
mod walk;
pub mod symbols;
mod quickfix_stub;
pub mod tags;
mod test_globals;
mod pkg_exports;
mod ts_ns;
mod ts_refs;
pub mod tsconfig;
pub mod types;
pub mod workspace;

pub use engine::Engine;
pub use highlight::{HlKind, HlSpan};
pub use intent::{Intent, IntentResult, QuickFix};
pub use lang::Lang;
pub use types::{Diagnostic, FileId, Severity, Symbol, SymbolKind, SymbolRole};
