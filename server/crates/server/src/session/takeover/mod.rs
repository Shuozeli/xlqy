//! Newer login takes over a live session of the same account.
//!
//! The web text client and the graphical client are two clients of the same
//! game. A login from either one, with the right password, replaces a live
//! session of the same account: the old connection receives `S2cKick` with
//! [`TAKEN_OVER`] and closes, and the new login proceeds once the account
//! is released. This holds for every client, including desktop builds from
//! before the web client (`ClientKind::Unspecified`, 0.3.0 and older).
//!
//! The replaced session does not save its character for the new login to
//! load (stage 3a): it parks the character, which stays in the world without
//! a connection for `TAKEOVER_DETACH_GRACE` (the offline-trust actor runs
//! it meanwhile). Selecting it again rebinds the live character to the new
//! connection; choosing another character, or not coming back in time,
//! saves and releases it. A session that had to be forced saves instead.
//!
//! A takeover never gives up on a session that does not answer (a dead
//! link, or a task stuck in an await): after [`TAKEOVER_RELEASE_GRACE`] the
//! release is forced, which drops whatever the session awaits and runs its
//! normal save/leave path with its own authoritative state. Only if that
//! also fails within [`TAKEOVER_FORCE_GRACE`] is the session's task aborted
//! and its ownership released without a save; the durable row then keeps the
//! last committed state (every item and gold change is a revision-checked
//! commit, so nothing is lost twice or duplicated). Before 2026-11-23 the
//! newer login was refused instead, locking the player out until a restart.
//!
//! Those legacy clients do not understand `S2cKick`: a kicked one sees a
//! plain close and reconnects with its saved credentials (1, 2, 4, 8, 16 s
//! backoff, then it gives up), which would kick the newer login straight
//! back. So for [`LEGACY_RECONNECT_GUARD`] after a takeover, a legacy login
//! may not take the account over again; it gets the original
//! 「您要登录的帐号已经在线」 refusal and its retry sequence runs out. Clients
//! that send a `client_kind` stop reconnecting when kicked and are never
//! held back.

/// The engine's takeover signal (`engine_session::takeover`).
pub(crate) use engine_session::takeover::Takeover as SessionTakeover;

use std::{collections::HashMap, time::Duration};

use engine_session::takeover::{escalate, Escalation, Reason};
use tokio::time::Instant;
use xlqy3_shared::models::ClientKind;

use crate::world::SharedWorld;

/// Sent to the replaced connection just before it closes.
pub(crate) const TAKEN_OVER: &str = "您的帐号已在别处登录";

/// How long a takeover waits for the replaced session to save and release
/// on its own before forcing it.
pub(crate) const TAKEOVER_RELEASE_GRACE: Duration = Duration::from_millis(1_000);

/// How long a forced release may take before the session task is aborted.
pub(crate) const TAKEOVER_FORCE_GRACE: Duration = Duration::from_millis(1_000);

/// How long after a takeover a legacy client may not take the account back:
/// longer than its whole automatic reconnect sequence (about 31 s).
pub(crate) const LEGACY_RECONNECT_GUARD: Duration = Duration::from_secs(60);

/// When each account was last taken over (only entries younger than
/// [`LEGACY_RECONNECT_GUARD`] matter; older ones are pruned on insert).
#[derive(Debug, Default)]
pub(crate) struct RecentTakeovers(HashMap<String, Instant>);

impl RecentTakeovers {
    pub(crate) fn record(&mut self, account: &str, now: Instant) {
        self.0
            .retain(|_, at| now.duration_since(*at) < LEGACY_RECONNECT_GUARD);
        self.0.insert(account.to_owned(), now);
    }

    fn guarded(&self, account: &str, now: Instant) -> bool {
        self.0
            .get(account)
            .is_some_and(|at| now.duration_since(*at) < LEGACY_RECONNECT_GUARD)
    }
}

/// A legacy login inside the reconnect guard: refused outright, whether or
/// not the newer login has entered the world yet (a kicked 0.3.0 client
/// reconnects within a second, often while the newer one is still on the
/// character list, and would otherwise win the account back).
pub(crate) async fn legacy_reconnect_guarded(
    world: &SharedWorld,
    account: &str,
    kind: ClientKind,
) -> bool {
    crate::session::world_job::on_world(world, |job_world| {
        legacy_reconnect_guarded_in(&mut *job_world, account, kind)
    })
    .await
}

/// [`legacy_reconnect_guarded`] on the world itself (inside a world job).
pub(crate) fn legacy_reconnect_guarded_in(
    world: &mut crate::world::World,
    account: &str,
    kind: ClientKind,
) -> bool {
    kind == ClientKind::Unspecified && world.recent_takeovers.guarded(account, Instant::now())
}

/// Signal every live session of `account` to close. Returns how many
/// sessions were signalled.
#[cfg(test)]
pub(crate) async fn request_account_takeover(world: &SharedWorld, account: &str) -> usize {
    // A world job (stage 3a-5, `session::world_job`).
    let job_result = crate::session::world_job::on_world(world, |job_world| {
        let world = &mut *job_world;
        {
            world
                .owners
                .linked
                .values()
                .filter(|session| session.account == account)
                .map(|session| session.takeover.request())
                .count()
        }
    })
    .await;
    job_result
}

fn account_sessions(world: &crate::world::World, account: &str) -> Vec<(String, String, SessionTakeover)> {
    world
        .owners
        .linked
        .iter()
        .filter(|(_, session)| session.account == account)
        .map(|(name, session)| (name.clone(), session.token.clone(), session.takeover.clone()))
        .collect()
}

/// Signal the live sessions of `account`, wait up to `grace` for them to
/// save and release, then force them (see the module docs and
/// `engine_session::takeover::escalate`). Returns once the account is free
/// for the new login; that is always the outcome.
pub(crate) async fn take_over_account(world: &SharedWorld, account: &str, grace: Duration) -> bool {
    let sessions: Vec<SessionTakeover> = crate::session::world_job::on_world(world, |job_world| {
        account_sessions(&*job_world, account)
            .into_iter()
            .map(|(_, _, takeover)| takeover)
            .collect()
    })
    .await;
    if sessions.is_empty() {
        return true;
    }
    world
        .lease()
        .await
        .recent_takeovers
        .record(account, Instant::now());
    let outcome = escalate(
        &sessions,
        Reason::Takeover,
        grace,
        TAKEOVER_FORCE_GRACE,
        || super::account_online(world, account),
    )
    .await;
    match outcome {
        Escalation::Released => {}
        Escalation::ReleasedAfterForce => tracing::warn!(
            account = %account,
            sessions = sessions.len(),
            "takeover: previous session did not release until its save and release were forced"
        ),
        Escalation::Stuck => release_without_save(world, account).await,
    }
    true
}

/// Last resort: abort the sessions of `account` that ignored a forced
/// release and drop their ownership. A stale task that wakes later can no
/// longer save or unregister: both check the session token.
///
/// A character whose disconnect save is being written is not stuck: its
/// release task unregisters it as soon as the write ends (bounded by the
/// storage busy timeout). Dropping it earlier would let the new login load
/// the save before that write lands, so it is left alone.
async fn release_without_save(world: &SharedWorld, account: &str) {
    crate::session::world_job::on_world(world, |job_world| {
        release_without_save_in(&mut *job_world, account)
    })
    .await
}

/// [`release_without_save`] on the world itself (inside a world job).
fn release_without_save_in(world: &mut crate::world::World, account: &str) {
    let stuck = {
        account_sessions(&world, account)
            .into_iter()
            .filter(|(character, _, _)| {
                let saving = world.disconnect_saves_in_flight.contains(character);
                if saving {
                    tracing::warn!(
                        account = %account,
                        character = %character,
                        "takeover: previous session is still writing its disconnect save; it releases when the write ends"
                    );
                }
                !saving
            })
            .collect::<Vec<_>>()
    };
    for (character, token, takeover) in stuck {
        takeover.abort_task();
        let player = world.online.get(&character).cloned().unwrap_or_else(|| {
            xlqy3_shared::models::PlayerState {
                name: character.clone(),
                ..Default::default()
            }
        });
        let released = super::unregister_online_player_in(world, account, &player, &token);
        tracing::error!(
            account = %account,
            character = %character,
            released,
            "takeover: session ignored a forced release; aborted it and released the character without a save"
        );
    }
}

#[cfg(test)]
mod tests;
