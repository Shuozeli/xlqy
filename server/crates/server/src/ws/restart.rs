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

use engine_session::takeover::{escalate, Escalation, Reason};

use crate::world::SharedWorld;

/// How long sessions may take to save and leave on their own.
const SAVE_GRACE: Duration = Duration::from_secs(10);
/// How long a forced release may take before shutdown proceeds anyway.
const FORCE_GRACE: Duration = Duration::from_secs(3);

pub(super) use engine_session::shutdown::stop_requested;

/// Number of live sessions.
async fn live_sessions(world: &SharedWorld) -> usize {
    crate::session::world_job::on_world(world, |job_world| job_world.owners.linked.len()).await
}

/// Refuse new connections and save every live session and every character
/// that waits for one.
pub(super) async fn save_everyone(world: &SharedWorld) {
    let sessions = {
        // A world job (stage 3a-5, `session::world_job`).
        let job_result = crate::session::world_job::on_world(world, |job_world| {
            let world = &mut *job_world;
            world.restarting = true;
            world.save_teams_for_the_next_server();
            world.v3.unsaved.bosses = true;
            {
                world
                    .owners
                    .linked
                    .values()
                    .map(|session| session.takeover.clone())
                    .collect::<Vec<_>>()
            }
        })
        .await;
        job_result
    };
    tracing::info!(
        sessions = sessions.len(),
        "server stopping: saving every session before the restart"
    );
    let outcome = escalate(
        &sessions,
        Reason::Restart,
        SAVE_GRACE,
        FORCE_GRACE,
        || async { live_sessions(world).await > 0 },
    )
    .await;
    // Characters without a connection, waiting for the login that took over.
    crate::session::release_parked(world, |_, _| true).await;
    match outcome {
        Escalation::Released => tracing::info!("server stopping: every session saved"),
        Escalation::ReleasedAfterForce => tracing::warn!(
            "server stopping: every session saved after forcing the ones that did not save in time"
        ),
        Escalation::Stuck => {
            let live = live_sessions(world).await;
            tracing::error!(
                live,
                "server stopping: sessions still unsaved; exiting anyway"
            );
        }
    }
}
