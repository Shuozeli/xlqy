//! Commits as storage requests (stage 3a-1b, docs/design/engine-framework.md).
//!
//! A revision-checked commit used to block a worker thread in place, and
//! some held the world for the whole write so nobody could touch the
//! character meanwhile. A storage request instead gates the characters'
//! keys among the world owner's gates (`engine_host::Ctx::gate`), runs the
//! write on the world's storage writer thread (`engine_persist::writer`)
//! without holding the world, and hands the result back with a [`KeyHold`].
//! The caller applies the outcome (keeps the change, or rolls it back) and
//! then drops the hold, which releases the keys.
//!
//! While a key is gated, other parties' keyed access to that character
//! (`lease_for`, `run_for`) waits; everything else, including the holder's
//! own jobs for its player, keeps running. Two requests never wait on each
//! other: a request gates all its keys at once, only when none is gated.
//!
//! A task can act for a holder (a session or the offline-trust actor,
//! [`acting_for`]): keys gated while acting for it are recorded as its own
//! (`World::key_holders`), and a later request of the same holder re-enters
//! them instead of waiting. A session holds its character's key for each
//! handler ([`hold_character`]), so another party's change to the character
//! waits until the handler ends and never lands between the handler's
//! snapshot and its commit.

use crate::world::{SharedWorld, World};

tokio::task_local! {
    static HOLDER: u64;
}

/// A new holder identity, one per session or offline-trust actor.
pub(crate) fn new_holder() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// Run `body` acting for `holder` (see the module docs).
pub(crate) async fn acting_for<F: std::future::Future>(holder: u64, body: F) -> F::Output {
    HOLDER.scope(holder, body).await
}

fn current_holder() -> Option<u64> {
    HOLDER.try_with(|holder| *holder).ok()
}

/// Whether `key` is gated by someone other than the current holder.
fn held_by_another(world: &mut engine_host::Lease<'_, World, String>, key: &String) -> bool {
    if !world.ctx().is_gated(key) {
        return false;
    }
    let holder = current_holder();
    holder.is_none() || world.key_holders.get(key).copied() != holder
}

/// Keys gated for a storage request, released when dropped.
#[must_use = "the keys stay gated until the hold is dropped"]
pub(crate) struct KeyHold {
    world: SharedWorld,
    keys: Vec<String>,
}

impl std::fmt::Debug for KeyHold {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("KeyHold").field(&self.keys).finish()
    }
}

impl KeyHold {
    /// A hold that gates nothing (a commit with nothing to write).
    pub(crate) fn empty(world: &SharedWorld) -> Self {
        Self {
            world: world.clone(),
            keys: Vec::new(),
        }
    }

    /// The keys this hold gated (and releases).
    pub(crate) fn keys(&self) -> &[String] {
        &self.keys
    }

    /// One hold per key, each releasing its own key when dropped.
    pub(crate) fn split(mut self) -> Vec<KeyHold> {
        std::mem::take(&mut self.keys)
            .into_iter()
            .map(|key| KeyHold {
                world: self.world.clone(),
                keys: vec![key],
            })
            .collect()
    }

    /// Gate `keys` from inside a lease when none of them is held by another
    /// holder; `None` when one is (the caller waits with `lease_for` and
    /// tries again). Keys the current holder already holds are re-entered:
    /// this hold does not release them.
    pub(crate) fn try_gate(
        world: &SharedWorld,
        lease: &mut engine_host::Lease<'_, World, String>,
        keys: Vec<String>,
    ) -> Option<Self> {
        if keys.iter().any(|key| held_by_another(lease, key)) {
            return None;
        }
        let holder = current_holder();
        let mut gated = Vec::with_capacity(keys.len());
        for key in keys {
            if lease.ctx().is_gated(&key) || gated.contains(&key) {
                continue;
            }
            lease.ctx().gate(key.clone());
            if let Some(holder) = holder {
                lease.key_holders.insert(key.clone(), holder);
            }
            gated.push(key);
        }
        Some(Self {
            world: world.clone(),
            keys: gated,
        })
    }
}

impl Drop for KeyHold {
    fn drop(&mut self) {
        release_keys(&self.world, std::mem::take(&mut self.keys));
    }
}

fn release_in(lease: &mut engine_host::Lease<'_, World, String>, keys: &[String]) {
    for key in keys {
        lease.key_holders.remove(key);
        lease.ctx().release(key);
    }
}

/// Release `keys`: at once when the world is free, otherwise from a short
/// task (a hold often drops while the world is leased).
pub(crate) fn release_keys(world: &SharedWorld, keys: Vec<String>) {
    if keys.is_empty() {
        return;
    }
    if let Some(mut lease) = world.try_lease() {
        release_in(&mut lease, &keys);
        return;
    }
    let world = world.clone();
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn(async move {
                release_in(&mut world.lease().await, &keys);
            });
        }
        Err(_) => release_in(&mut world.blocking_lease(), &keys),
    }
}

/// Gate `keys` once none of them is held by another holder.
pub(crate) async fn gate_keys(world: &SharedWorld, keys: Vec<String>) -> KeyHold {
    loop {
        let busy = {
            let mut lease = world.lease().await;
            match keys.iter().find(|key| held_by_another(&mut lease, key)) {
                Some(key) => key.clone(),
                None => {
                    return KeyHold::try_gate(world, &mut lease, keys)
                        .expect("no key is held by another holder in this lease");
                }
            }
        };
        drop(world.lease_for(&busy).await);
    }
}

/// Hold `name`'s key for a handler of its owner, acting for the current
/// holder: wait while another party changes the character, then bring the
/// owner's cached player and revision into step with the world's.
pub(crate) async fn hold_character(
    world: &SharedWorld,
    player: &mut xlqy3_shared::models::PlayerState,
    revision: &mut i64,
) -> KeyHold {
    let hold = gate_keys(world, vec![player.name.clone()]).await;
    refresh_character(world, player, revision).await;
    hold
}

/// Hold the character's key, refresh its cached copy and revision, and take
/// its resting session view in a single `world.lease()` (instead of three).
pub(crate) async fn hold_character_and_view(
    world: &SharedWorld,
    player: &mut xlqy3_shared::models::PlayerState,
    revision: &mut i64,
    visibility: &mut crate::world::SessionVisibility,
    subscription: &mut Option<crate::world::MapSubscription>,
) -> KeyHold {
    loop {
        let busy = {
            let mut lease = world.lease().await;
            if held_by_another(&mut lease, &player.name) {
                player.name.clone()
            } else {
                let hold = KeyHold::try_gate(world, &mut lease, vec![player.name.clone()])
                    .expect("player key is not held by another holder in this lease");
                if let Some(current) = lease.online.get(&player.name) {
                    *player = current.clone();
                }
                sync_revision_in(&mut lease, &player.name, revision);
                if let Some(view) = lease.take_session_view(&player.name) {
                    *visibility = view.visibility;
                    *subscription = view.subscription;
                }
                return hold;
            }
        };
        drop(world.lease_for(&busy).await);
    }
}

/// Take the world's copy of the owner's character and bring the revisions
/// into step, in one lease: the copy and its revision always move together,
/// so a stale copy is never written with a newer revision.
pub(crate) async fn refresh_character(
    world: &SharedWorld,
    player: &mut xlqy3_shared::models::PlayerState,
    revision: &mut i64,
) {
    let mut lease = world.lease().await;
    if let Some(current) = lease.online.get(&player.name) {
        *player = current.clone();
    }
    sync_revision_in(&mut lease, &player.name, revision);
}

/// After a handler: record the owner's revision in the world, then release
/// the hold.
pub(crate) async fn settle_character(
    world: &SharedWorld,
    name: &str,
    revision: &mut i64,
    mut hold: KeyHold,
) {
    let mut lease = world.lease().await;
    sync_revision_in(&mut lease, name, revision);
    let keys = std::mem::take(&mut hold.keys);
    release_in(&mut lease, &keys);
}

/// After a handler: rest the session view, record the owner's revision, and
/// release the character key hold in a single `world.lease()` (avoiding the
/// `put_view` lease and the contended `release_keys` `tokio::spawn`).
pub(crate) async fn settle_character_and_view(
    world: &SharedWorld,
    player: &xlqy3_shared::models::PlayerState,
    revision: &mut i64,
    visibility: &mut crate::world::SessionVisibility,
    subscription: &mut Option<crate::world::MapSubscription>,
    mut hold: KeyHold,
) {
    let view = crate::world::SessionView::rest(player, visibility, subscription);
    let mut lease = world.lease().await;
    lease.rest_session_view(&player.name, view);
    sync_revision_in(&mut lease, &player.name, revision);
    let keys = std::mem::take(&mut hold.keys);
    release_in(&mut lease, &keys);
}

/// Bring `name`'s revision and the world's into step: both become the
/// newer (revisions only grow). Only an online character has one.
pub(crate) fn sync_revision_in(world: &mut World, name: &str, revision: &mut i64) {
    if !world.online.contains_key(name) {
        return;
    }
    let held = world
        .storage_revisions
        .entry(name.to_owned())
        .or_insert(*revision);
    let newest = (*held).max(*revision);
    *held = newest;
    *revision = newest;
}

/// Run `write` on the world's storage writer thread (after the storage
/// jobs submitted before it), without holding the world.
pub(crate) async fn write<T: Send + 'static>(
    world: &SharedWorld,
    write: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> anyhow::Result<T> {
    let writer = world.lease().await.storage_writer.clone();
    writer.run(write).await?
}

/// A storage request (see the module docs): gate `keys`, run `write` on the
/// storage writer thread, and hand back its result with the hold. Drop the
/// hold once the outcome is applied to the world.
pub(crate) async fn request<T: Send + 'static>(
    world: &SharedWorld,
    keys: Vec<String>,
    write_job: impl FnOnce() -> anyhow::Result<T> + Send + 'static,
) -> (anyhow::Result<T>, KeyHold) {
    let hold = gate_keys(world, keys).await;
    let result = write(world, write_job).await;
    (result, hold)
}

#[cfg(test)]
mod tests;
