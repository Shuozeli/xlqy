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

use crate::world::SharedWorld;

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

    /// Gate `keys` from inside a lease when none of them is gated; `None`
    /// when one is (the caller waits with `lease_for` and tries again).
    pub(crate) fn try_gate(
        world: &SharedWorld,
        lease: &mut engine_host::Lease<'_, crate::world::World, String>,
        keys: Vec<String>,
    ) -> Option<Self> {
        if keys.iter().any(|key| lease.ctx().is_gated(key)) {
            return None;
        }
        for key in &keys {
            lease.ctx().gate(key.clone());
        }
        Some(Self {
            world: world.clone(),
            keys,
        })
    }
}

impl Drop for KeyHold {
    fn drop(&mut self) {
        release_keys(&self.world, std::mem::take(&mut self.keys));
    }
}

/// Release `keys`: at once when the world is free, otherwise from a short
/// task (a hold often drops while the world is leased).
pub(crate) fn release_keys(world: &SharedWorld, keys: Vec<String>) {
    if keys.is_empty() {
        return;
    }
    if let Some(mut lease) = world.try_lease() {
        for key in &keys {
            lease.ctx().release(key);
        }
        return;
    }
    let world = world.clone();
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn(async move {
                let mut lease = world.lease().await;
                for key in &keys {
                    lease.ctx().release(key);
                }
            });
        }
        Err(_) => {
            let mut lease = world.blocking_lease();
            for key in &keys {
                lease.ctx().release(key);
            }
        }
    }
}

/// Gate `keys` once none of them is gated.
pub(crate) async fn gate_keys(world: &SharedWorld, keys: Vec<String>) -> KeyHold {
    loop {
        let busy = {
            let mut lease = world.lease().await;
            match keys.iter().find(|key| lease.ctx().is_gated(key)) {
                Some(key) => key.clone(),
                None => {
                    return KeyHold::try_gate(world, &mut lease, keys)
                        .expect("no key is gated in this lease");
                }
            }
        };
        drop(world.lease_for(&busy).await);
    }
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
