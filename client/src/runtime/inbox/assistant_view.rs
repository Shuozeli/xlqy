//! Server-authored Assistant status shared by the platform adapter and UI.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{LazyLock, Mutex};

use crate::assistant;

pub(crate) static ASSISTANT_SERVER_VIEW: LazyLock<Mutex<assistant::AssistantServerStatus>> =
    LazyLock::new(|| Mutex::new(assistant::AssistantServerStatus::default()));
pub(crate) static ASSISTANT_CLIENT_REQUEST_ID: AtomicU64 = AtomicU64::new(10);

/// The id of the next request to the server's assistant.
pub(crate) fn next_assistant_request_id() -> u64 {
    ASSISTANT_CLIENT_REQUEST_ID.fetch_add(1, Ordering::Relaxed)
}
