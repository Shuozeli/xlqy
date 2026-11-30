//! One-shot local actor action requested by any input source (UI button,
//! console, hotkey) and consumed by the Bevy actor renderer.

use std::sync::{LazyLock, Mutex};

/// pending one-shot player animation (action key) requested by any input source
/// (UI button, console, hotkey); consumed by the Bevy actor renderer.
pub(crate) static PENDING_ANIM: LazyLock<Mutex<Option<PendingActorAction>>> =
    LazyLock::new(|| Mutex::new(None));

/// Tests that run the local action reducer own `PENDING_ANIM` (and the other
/// local-action inboxes) one at a time.
#[cfg(test)]
pub(crate) static LOCAL_ACTION_TEST_SERIAL: Mutex<()> = Mutex::new(());

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PendingActorAction {
    pub(crate) action: String,
    /// Authoritative source direction. Non-combat local presentation requests
    /// retain the current facing by leaving this empty.
    pub(crate) direction: Option<u8>,
}

/// The local pose change for a basic-attack outcome: a server-started swing,
/// nothing when it confirms a swing already started on click, or an empty
/// action cancelling a rejected local swing (`local_prediction`).
#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn accepted_local_basic_attack_action(
    world: &xlqy_core::WorldSnapshot,
    action: &xlqy_wire::ActionOutcome,
) -> Option<PendingActorAction> {
    super::local_prediction::reconcile_swing(
        &mut super::local_prediction::LOCAL_SWING.lock().unwrap(),
        &format!("entity/player/{}", world.char.name),
        action,
    )
}

#[cfg_attr(not(any(target_arch = "wasm32", test)), allow(dead_code))]
pub(crate) fn accepted_local_appearance_action(
    world: &xlqy_core::WorldSnapshot,
    action: &xlqy_wire::ActionOutcome,
) -> Option<PendingActorAction> {
    (action.kind == 3
        && action.result == 1
        && action.actor_id == format!("entity/player/{}", world.char.name)
        && xlqy_core::appearance_action_id(&action.ability).is_some())
    .then(|| PendingActorAction {
        action: action.ability.clone(),
        direction: Some(action.direction),
    })
}
