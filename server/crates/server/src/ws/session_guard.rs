//! Failure containment for one WebSocket session.
//!
//! A panicking session must not leave a half-open link or a character that
//! can never log in again: the socket pump is aborted with the session, and
//! the character's online ownership is released. A link that sends nothing
//! for 300 s is closed, like the source game server dropping an idle
//! connection (GameMain.cpp:5832-5845).

use std::time::Duration;

use crate::world::SharedWorld;
use xlqy3_shared::models::PlayerState;

/// Source game server: a connection silent for 300 s is dropped. Live clients
/// never reach it: the source client sends NM_PING every 60 s, and the web
/// client offers that ping on each 1 s server heartbeat too, so a hidden
/// browser tab (no animation frames) keeps its session.
pub(super) const INBOUND_IDLE_TIMEOUT: Duration = Duration::from_secs(300);

/// Aborts the wrapped task when dropped, including during a panic unwind.
pub(super) struct AbortOnDrop(pub(super) tokio::task::JoinHandle<()>);

impl Drop for AbortOnDrop {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// Releases an admitted character's online ownership if the session task
/// unwinds without reaching its save-and-unregister path.
pub(super) struct ReleaseOnPanic {
    world: SharedWorld,
    account: String,
    character: String,
    token: String,
}

impl ReleaseOnPanic {
    pub(super) fn new(world: &SharedWorld, account: &str, character: &str, token: &str) -> Self {
        Self {
            world: world.clone(),
            account: account.to_owned(),
            character: character.to_owned(),
            token: token.to_owned(),
        }
    }
}

impl Drop for ReleaseOnPanic {
    fn drop(&mut self) {
        if !std::thread::panicking() {
            return;
        }
        let Ok(runtime) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let world = self.world.clone();
        let account = std::mem::take(&mut self.account);
        let character = std::mem::take(&mut self.character);
        let token = std::mem::take(&mut self.token);
        runtime.spawn(async move {
            let player = world
                .lock()
                .await
                .online
                .get(&character)
                .cloned()
                .unwrap_or_else(|| PlayerState {
                    name: character.clone(),
                    ..Default::default()
                });
            let released =
                crate::session::unregister_online_player(&world, &account, &player, &token).await;
            tracing::error!(
                character = %character,
                released,
                "[ws] session panicked; released the character without a save"
            );
        });
    }
}

/// The panic message of a failed session task.
pub(super) fn panic_message(error: tokio::task::JoinError) -> String {
    if !error.is_panic() {
        return error.to_string();
    }
    let payload = error.into_panic();
    payload
        .downcast_ref::<&str>()
        .map(|text| (*text).to_owned())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "non-string panic payload".into())
}

/// Inbound silence after which the link is closed.
pub(super) fn inbound_idle_timeout(character: &str) -> Duration {
    #[cfg(test)]
    if let Some(timeout) = test_hooks::idle_override(character) {
        return timeout;
    }
    let _ = character;
    INBOUND_IDLE_TIMEOUT
}

/// Read one frame, failing when the peer stays silent past the idle limit.
pub(super) async fn read_frame_within<R>(recv: &mut R) -> anyhow::Result<Vec<u8>>
where
    R: tokio::io::AsyncReadExt + Unpin,
{
    tokio::time::timeout(INBOUND_IDLE_TIMEOUT, super::read_frame(recv))
        .await
        .map_err(|_| engine_net::disconnect::InboundIdle {
            seconds: INBOUND_IDLE_TIMEOUT.as_secs(),
        })?
}

#[cfg(test)]
pub(super) mod test_hooks {
    //! Test-only session faults keyed by character, so parallel tests never
    //! affect each other's sessions.

    use std::collections::{HashMap, HashSet};
    use std::sync::{LazyLock, Mutex};
    use std::time::Duration;

    static PANIC_ARMED: LazyLock<Mutex<HashSet<String>>> = LazyLock::new(Default::default);
    static IDLE_OVERRIDE: LazyLock<Mutex<HashMap<String, Duration>>> =
        LazyLock::new(Default::default);

    pub(crate) fn arm_panic(character: &str) {
        PANIC_ARMED.lock().unwrap().insert(character.to_owned());
    }

    pub(crate) fn set_idle_timeout(character: &str, timeout: Duration) {
        IDLE_OVERRIDE
            .lock()
            .unwrap()
            .insert(character.to_owned(), timeout);
    }

    pub(super) fn idle_override(character: &str) -> Option<Duration> {
        IDLE_OVERRIDE.lock().unwrap().get(character).copied()
    }

    /// Panics the calling session once when its character was armed.
    pub(crate) fn panic_if_armed(character: &str) {
        if PANIC_ARMED.lock().unwrap().remove(character) {
            panic!("test-injected session panic for {character}");
        }
    }
}
