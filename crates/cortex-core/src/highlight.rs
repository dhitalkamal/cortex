use tree_sitter_highlight::{HighlightConfiguration, HighlightEvent, Highlighter};

/// The token kinds we color. Presentation (the actual colors) lives in the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HlKind {
    Keyword,
    Type,
    Function,
    String,
    Number,
    Comment,
    Constant,
}

#[derive(Clone, Copy, Debug)]
pub struct HlSpan {
    pub start: usize,
    pub end: usize,
    pub kind: HlKind,
}

/// The capture names we recognize. `configure` maps a grammar's highlight
/// captures (e.g. `function.method`) to the best-matching name here by prefix.
pub const HIGHLIGHT_NAMES: &[&str] = &[
    "keyword",
    "type",
    "constructor",
    "function",
    "string",
    "number",
    "comment",
    "constant",
    "property",
    "operator",
    "variable",
    "punctuation",
];

fn kind_of(index: usize) -> Option<HlKind> {
    match *HIGHLIGHT_NAMES.get(index)? {
        "keyword" => Some(HlKind::Keyword),
        "type" | "constructor" => Some(HlKind::Type),
        "function" => Some(HlKind::Function),
        "string" => Some(HlKind::String),
        "number" => Some(HlKind::Number),
        "comment" => Some(HlKind::Comment),
        "constant" => Some(HlKind::Constant),
        _ => None,
    }
}

/// Flat, non-overlapping colored spans for a source buffer. The highlighter
/// applies capture precedence and predicates; we keep only spans whose active
/// capture is one we color.
pub fn compute(
    highlighter: &mut Highlighter,
    config: &HighlightConfiguration,
    source: &[u8],
) -> Vec<HlSpan> {
    let mut spans = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    let Ok(events) = highlighter.highlight(config, source, None, |_| None) else {
        return spans;
    };
    for event in events.flatten() {
        match event {
            HighlightEvent::HighlightStart(h) => stack.push(h.0),
            HighlightEvent::HighlightEnd => {
                stack.pop();
            }
            HighlightEvent::Source { start, end } => {
                if let Some(kind) = stack.last().copied().and_then(kind_of) {
                    spans.push(HlSpan { start, end, kind });
                }
            }
        }
    }
    spans
}
