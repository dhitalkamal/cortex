//! Framing and location parsing for the lsp client. Pure functions only.

use crate::model::RawLoc;
use serde_json::Value;
use std::io::{self, BufRead};
use std::path::{Path, PathBuf};

pub fn encode_message(msg: &Value) -> Vec<u8> {
    let body = msg.to_string();
    let mut out = format!("Content-Length: {}\r\n\r\n", body.len()).into_bytes();
    out.extend_from_slice(body.as_bytes());
    out
}

fn bad(msg: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.into())
}

pub fn read_message(r: &mut impl BufRead) -> io::Result<Value> {
    let mut len: Option<usize> = None;
    loop {
        let mut line = String::new();
        if r.read_line(&mut line)? == 0 {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "lsp stream closed",
            ));
        }
        let line = line.trim_end_matches(['\r', '\n']);
        if line.is_empty() {
            break;
        }
        if let Some((k, v)) = line.split_once(':') {
            if k.trim().eq_ignore_ascii_case("content-length") {
                len = Some(v.trim().parse().map_err(|_| bad("bad Content-Length"))?);
            }
        }
    }
    let len = len.ok_or_else(|| bad("missing Content-Length"))?;
    let mut buf = vec![0u8; len];
    r.read_exact(&mut buf)?;
    serde_json::from_slice(&buf).map_err(|e| bad(e.to_string()))
}

fn point(v: &Value) -> Option<(u32, u32)> {
    let line = u32::try_from(v.get("line")?.as_u64()?).ok()?;
    let ch = u32::try_from(v.get("character")?.as_u64()?).ok()?;
    Some((line, ch))
}

fn one_location(v: &Value) -> Option<RawLoc> {
    // LocationLink carries targetUri, plain Location carries uri
    let (uri, start) = match v.get("targetUri") {
        Some(u) => (u, v.get("targetSelectionRange")?.get("start")?),
        None => (v.get("uri")?, v.get("range")?.get("start")?),
    };
    let abs_path = uri_to_path(uri.as_str()?)?;
    let (line0, char0) = point(start)?;
    Some(RawLoc {
        abs_path,
        line0,
        char0,
    })
}

pub fn parse_locations(result: &Value) -> Vec<RawLoc> {
    match result {
        Value::Array(items) => items.iter().filter_map(one_location).collect(),
        Value::Object(_) => one_location(result).into_iter().collect(),
        _ => Vec::new(),
    }
}

pub fn path_to_uri(p: &Path) -> String {
    use std::os::unix::ffi::OsStrExt;
    let mut out = String::from("file://");
    for &b in p.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'/' | b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn uri_to_path(uri: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let rest = uri.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    Some(PathBuf::from(std::ffi::OsString::from_vec(out)))
}

/// ContentModified (-32801) and RequestCancelled (-32800): the server's state
/// moved under the request; the lsp spec expects the client to send it again.
pub fn is_retryable(err: &Value) -> bool {
    matches!(
        err.get("code").and_then(Value::as_i64),
        Some(-32801 | -32800)
    )
}
