//! Text of a client error report: the panic message the page's Sentry
//! bridge receives, and the anonymous character tag.

/// Panic text: `panicked at <file>:<line>:<column>:`, the message, then the
/// backtrace when the platform captured one (WASM does not; the bridge's JS
/// error carries the wasm stack frames instead).
pub(crate) fn panic_text(
    message: &str,
    location: Option<(&str, u32, u32)>,
    backtrace: Option<&str>,
) -> String {
    let mut text = match location {
        Some((file, line, column)) => format!("panicked at {file}:{line}:{column}:\n"),
        None => "panicked at an unknown location:\n".to_owned(),
    };
    text.push_str(if message.is_empty() {
        "Box<dyn Any>"
    } else {
        message
    });
    if let Some(backtrace) = backtrace.map(str::trim).filter(|value| !value.is_empty()) {
        text.push_str("\nbacktrace:\n");
        text.push_str(backtrace);
    }
    text
}

/// The message of a panic payload (`&str` or `String`), empty otherwise.
pub(crate) fn payload_message(payload: &(dyn std::any::Any + Send)) -> &str {
    payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("")
}

/// The backtrace text, only when one was really captured.
pub(crate) fn captured_backtrace(backtrace: &std::backtrace::Backtrace) -> Option<String> {
    (backtrace.status() == std::backtrace::BacktraceStatus::Captured).then(|| backtrace.to_string())
}

/// The character's report tag: a keyed hash of its identity, never the name
/// itself (support derives the same tag from a name a player reports).
pub(crate) fn character_tag(identity: &str) -> Option<String> {
    let identity = identity.trim();
    if identity.is_empty() {
        return None;
    }
    let hash = blake3::derive_key("xlqy client error report character v1", identity.as_bytes());
    Some(hash[..8].iter().map(|byte| format!("{byte:02x}")).collect())
}
