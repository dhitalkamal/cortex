use serde::Serialize;

/// A source location in a form both a human and an agent can act on. These are
/// what the engine hands an agent instead of raw file contents.
#[derive(Serialize, Clone, Debug)]
pub struct Location {
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub snippet: String,
    /// `Some("import")` for an import line in find_usages, `Some("maybe")` for
    /// a member use whose receiver type is unknown, `Some("keyword")` for a
    /// `self` / `super` / `Self` naming it, `Some("impl")` for an impl's
    /// `type X = ..` (and its uses) of a trait's associated type; absent for
    /// plain references, so their json is unchanged.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kind: Option<&'static str>,
}

/// The compact semantic card an agent gets for a symbol — signature, where it
/// is defined, and every place it is used — in place of dumping whole files.
#[derive(Serialize, Clone, Debug)]
pub struct SymbolContext {
    pub name: String,
    pub kind: String,
    pub signature: String,
    pub defined_at: Location,
    pub usage_count: usize,
    pub usages: Vec<Location>,
    /// Why a symbol with no visible uses is still not dead (decorator,
    /// attribute, hook, entry point); absent for ordinary symbols.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reached: Option<&'static str>,
}

/// One entry in a project outline.
#[derive(Serialize, Clone, Debug)]
pub struct DefInfo {
    pub name: String,
    pub kind: String,
    pub location: Location,
    pub usage_count: usize,
    /// Whether the definition is part of the module's public API surface.
    pub public: bool,
    /// Why a def with no visible uses is still not dead (see `SymbolContext`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reached: Option<&'static str>,
}

/// One definition in a project overview.
#[derive(Serialize, Clone, Debug)]
pub struct SymbolSummary {
    pub name: String,
    pub kind: String,
    /// Whether the definition is part of the module's public API surface.
    pub public: bool,
}

/// One file in a project overview: its definitions and dependencies.
#[derive(Serialize, Clone, Debug)]
pub struct FileSummary {
    pub path: String,
    pub symbols: Vec<SymbolSummary>,
    pub depends_on: Vec<String>,
}

/// A compact architecture map of the whole project.
#[derive(Serialize, Clone, Debug)]
pub struct ProjectOverview {
    pub files: Vec<FileSummary>,
    pub problem_count: usize,
}

/// A file's place in the module graph.
#[derive(Serialize, Clone, Debug)]
pub struct DependencyReport {
    pub depends_on: Vec<String>,
    pub depended_by: Vec<String>,
}

/// A problem the engine found, in agent-consumable form.
#[derive(Serialize, Clone, Debug)]
pub struct DiagnosticInfo {
    pub severity: String,
    pub message: String,
    pub location: Location,
}

/// The result of an agent-issued edit. The agent never sees or writes text; it
/// gets back what the engine changed.
#[derive(Serialize, Clone, Debug, Default)]
pub struct EditReport {
    pub applied: bool,
    pub occurrences: usize,
    pub changed_files: Vec<String>,
    /// Rename only: member uses (`obj.name`) whose receiver type is unknown,
    /// so they may reach the renamed def. They were left unchanged and must
    /// be checked by hand. Absent when there are none.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unverified_uses: Vec<Location>,
}
