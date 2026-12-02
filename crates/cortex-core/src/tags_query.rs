//! the tags query a language runs for symbol extraction, held in two parts.

use tree_sitter::Query;

/// A language's tags query in two parts: the dynamic-import patterns slow
/// every file's extraction for a feature almost no file uses, so they live in
/// a small second query, run only for files that can hold `import(`. It is
/// compiled on a background thread, off the load's critical path.
pub struct TagsQuery {
    main: Query,
    dynamic: Option<std::sync::Arc<std::sync::OnceLock<Result<Query, String>>>>,
    dynamic_text: String,
    language: tree_sitter::Language,
}

impl TagsQuery {
    /// `tags` is the full pattern text; its `import.dyn` lines are the
    /// dynamic ones.
    pub fn new(language: &tree_sitter::Language, tags: &str) -> Result<Self, String> {
        let (dynamic, main): (Vec<&str>, Vec<&str>) =
            tags.lines().partition(|l| l.contains("import.dyn"));
        let dynamic_text = dynamic.join("\n");
        let cell =
            (!dynamic_text.is_empty()).then(|| std::sync::Arc::new(std::sync::OnceLock::new()));
        if let Some(cell) = &cell {
            let (cell, language, text) = (cell.clone(), language.clone(), dynamic_text.clone());
            std::thread::spawn(move || {
                Self::compile_dynamic(&cell, &language, &text);
            });
        }
        Ok(Self {
            main: Query::new(language, &main.join("\n")).map_err(|e| e.to_string())?,
            dynamic: cell,
            dynamic_text,
            language: language.clone(),
        })
    }

    /// get_or_init blocks a second caller until the first finishes, so a file
    /// that needs the query before the background thread is done just waits.
    /// A compile error is stored, not panicked, so the background thread never
    /// poisons the cell; it surfaces as a panic in the caller that needs the
    /// query, like the main query's `expect` in the engine.
    fn compile_dynamic<'c>(
        cell: &'c std::sync::OnceLock<Result<Query, String>>,
        language: &tree_sitter::Language,
        text: &str,
    ) -> &'c Result<Query, String> {
        cell.get_or_init(|| Query::new(language, text).map_err(|e| e.to_string()))
    }

    /// the queries to run on this source: the main one, then the dynamic one
    /// when the source can hold a dynamic import. A tree with syntax errors
    /// always runs it: error recovery can splice tokens in anywhere, so the
    /// text prefilter cannot rule a call out.
    pub(crate) fn for_source(&self, text: &str, has_error: bool) -> Vec<&Query> {
        let mut passes = vec![&self.main];
        if let Some(cell) = &self.dynamic {
            if has_error || crate::ts_dynamic::may_have_dynamic(text) {
                let compiled = Self::compile_dynamic(cell, &self.language, &self.dynamic_text);
                passes.push(compiled.as_ref().expect("valid dynamic query"));
            }
        }
        passes
    }
}
