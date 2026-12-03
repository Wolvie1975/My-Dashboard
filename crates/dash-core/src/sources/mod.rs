pub mod calendar;
pub mod plex;
pub mod weather;

/// Read a JSON value as an integer, whether the API sent a number or a
/// numeric string (Tautulli does both).
pub(crate) fn as_u64(v: &serde_json::Value) -> Option<u64> {
    match v {
        serde_json::Value::Number(n) => n.as_u64().or_else(|| n.as_f64().map(|f| f as u64)),
        serde_json::Value::String(s) => s.trim().parse::<f64>().ok().map(|f| f as u64),
        _ => None,
    }
}

pub(crate) fn as_str(v: &serde_json::Value) -> Option<&str> {
    v.as_str().map(str::trim).filter(|s| !s.is_empty())
}
