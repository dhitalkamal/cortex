//! mcp protocol version negotiation for the handshake-based revisions.
//! 2025-03-26 is left out on purpose: it requires accepting json-rpc
//! batches, which this server does not.

/// newest revision cortex speaks, answered when the client asks for a newer
/// or unknown one
pub const LATEST_PROTOCOL: &str = "2025-11-25";

// newest first; revisions are dates, so string order is release order
const SUPPORTED: &[&str] = &[LATEST_PROTOCOL, "2025-06-18", "2024-11-05"];

/// The version to answer an initialize request with: the requested one when
/// supported, else the newest supported one older than it (a client that
/// asks for a revision usually still speaks the ones before it), else the
/// latest.
pub fn negotiate(requested: Option<&str>) -> &'static str {
    let Some(req) = requested else {
        return LATEST_PROTOCOL;
    };
    SUPPORTED
        .iter()
        .find(|v| **v <= req)
        .copied()
        .unwrap_or(LATEST_PROTOCOL)
}
