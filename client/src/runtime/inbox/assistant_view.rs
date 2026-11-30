//! Server-authored Assistant status shared by the platform adapter and UI.

use std::sync::atomic::AtomicU64;
use std::sync::{LazyLock, Mutex};

use crate::assistant;

pub(crate) static ASSISTANT_SERVER_VIEW: LazyLock<Mutex<assistant::AssistantServerStatus>> =
    LazyLock::new(|| Mutex::new(assistant::AssistantServerStatus::default()));
pub(crate) static ASSISTANT_CLIENT_REQUEST_ID: AtomicU64 = AtomicU64::new(10);
