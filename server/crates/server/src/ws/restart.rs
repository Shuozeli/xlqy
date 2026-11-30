//! Graceful restart of the dedicated server (SIGTERM / Ctrl-C).
//!
//! A deploy used to kill the process: every player lost the progress since
//! their last durable save and saw a plain disconnect. Now a stop request
//! refuses new connections, asks every live session to save and leave like
//! a takeover (but without a kick), and closes each socket with code 1012
//! (Service Restart). Clients treat that as an ordinary interruption and
//! reconnect with backoff until the new process is up. Sessions that do not
//! leave in time are forced like a stuck takeover.

use std::time::Duration;

use crate::world::SharedWorld;

/// How long sessions may take to save and leave on their own.
const SAVE_GRACE: Duration = Duration::from_secs(10);
/// How long a forced release may take before shutdown proceeds anyway.
const FORCE_GRACE: Duration = Duration::from_secs(3);

/// Completes on SIGTERM or Ctrl-C.
pub(super) async fn stop_requested() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut terminate) => {
                tokio::select! {
                    _ = terminate.recv() => {}
                    _ = tokio::signal::ctrl_c() => {}
                }
            }
            Err(error) => {
                tracing::warn!(%error, "cannot watch SIGTERM; only Ctrl-C stops gracefully");
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

/// Number of live sessions.
async fn live_sessions(world: &SharedWorld) -> usize {
    world.lock().await.character_sessions.len()
}

async fn wait_for_release(world: &SharedWorld, grace: Duration) -> usize {
    let deadline = tokio::time::Instant::now() + grace;
    loop {
        let live = live_sessions(world).await;
        if live == 0 || tokio::time::Instant::now() >= deadline {
            return live;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Refuse new connections and save every live session.
pub(super) async fn save_everyone(world: &SharedWorld) {
    let sessions = {
        let mut world = world.lock().await;
        world.restarting = true;
        world
            .character_sessions
            .values()
            .map(|session| session.takeover.clone())
            .collect::<Vec<_>>()
    };
    tracing::info!(
        sessions = sessions.len(),
        "server stopping: saving every session before the restart"
    );
    for session in &sessions {
        session.request_restart();
    }
    let live = wait_for_release(world, SAVE_GRACE).await;
    if live == 0 {
        tracing::info!("server stopping: every session saved");
        return;
    }
    tracing::warn!(live, "server stopping: forcing sessions that did not save in time");
    for session in &sessions {
        session.force();
    }
    let live = wait_for_release(world, FORCE_GRACE).await;
    if live == 0 {
        tracing::info!("server stopping: every session saved");
    } else {
        tracing::error!(live, "server stopping: sessions still unsaved; exiting anyway");
    }
}
