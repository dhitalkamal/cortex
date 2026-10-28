use serde::Serialize;
use serde_json::Value;

/// Output style for the compact tools: one line per hit, or the full json.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Format {
    Compact,
    Json,
}

impl Format {
    /// Read the optional `format` argument. Absent means compact; anything
    /// that is not exactly "compact" or "json" (wrong case, empty, non-string,
    /// null) is an error naming the allowed values and the bad one.
    pub fn parse(args: &Value) -> Result<Format, String> {
        match args.get("format") {
            None => Ok(Format::Compact),
            Some(Value::String(s)) if s == "compact" => Ok(Format::Compact),
            Some(Value::String(s)) if s == "json" => Ok(Format::Json),
            Some(other) => Err(format!(
                "invalid format {other}: allowed values are \"compact\" and \"json\""
            )),
        }
    }

    /// Pick the output: pretty json of `value`, or the lazily built compact text.
    pub fn render<T: Serialize>(self, value: &T, compact: impl FnOnce() -> String) -> String {
        match self {
            Format::Compact => compact(),
            Format::Json => pretty(value),
        }
    }
}

/// Pretty-printed json, the pre-compact output shape for every tool.
pub fn pretty<T: Serialize>(value: &T) -> String {
    serde_json::to_string_pretty(value).unwrap_or_default()
}
