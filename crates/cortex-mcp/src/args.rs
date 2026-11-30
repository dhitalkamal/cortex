//! Tool argument readers and checks shared by the server dispatch.

use serde_json::Value;

/// An optional number argument; absent or not a number is `None`.
pub(crate) fn opt_num_arg(args: &Value, key: &str) -> Option<usize> {
    args.get(key).and_then(Value::as_u64).map(|n| n as usize)
}

/// An optional flag argument; absent or not a bool is false.
pub(crate) fn bool_arg(args: &Value, key: &str) -> bool {
    args.get(key).and_then(Value::as_bool).unwrap_or(false)
}

pub(crate) fn num_arg(args: &Value, key: &str) -> Result<usize, String> {
    args.get(key)
        .and_then(Value::as_u64)
        .map(|n| n as usize)
        .ok_or_else(|| format!("missing number argument: {key}"))
}

pub(crate) fn str_arg(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| format!("missing argument: {key}"))
}

/// Reject a byte range that would panic when sliced: empty/inverted,
/// past the end of the file, or landing mid-character in a multi-byte
/// UTF-8 sequence. Checked against the file's current text before the
/// range ever reaches the engine's slicing code.
pub(crate) fn validate_range(src: &str, start: usize, end: usize) -> Result<(), String> {
    if start >= end || end > src.len() {
        return Err(format!(
            "invalid range {start}..{end}: start must be less than end and within the file ({} bytes)",
            src.len()
        ));
    }
    if !src.is_char_boundary(start) || !src.is_char_boundary(end) {
        return Err(format!(
            "invalid range {start}..{end}: offsets must fall on a UTF-8 character boundary"
        ));
    }
    Ok(())
}

/// Reject a rename/extract target that isn't a valid identifier - empty,
/// or containing whitespace or other characters that would splice into
/// broken code silently.
pub(crate) fn validate_identifier(name: &str) -> Result<(), String> {
    let mut chars = name.chars();
    let starts_ok = chars.next().is_some_and(|c| c.is_alphabetic() || c == '_');
    let rest_ok = chars.all(|c| c.is_alphanumeric() || c == '_');
    if starts_ok && rest_ok {
        Ok(())
    } else {
        Err(format!("invalid identifier: {name:?}"))
    }
}
