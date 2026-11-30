//! `S2cNpcDied.life_before_death`: the killing-blow number of
//! `KmGame::RecvNpcDie` (GameClient/Src/GameMain.cpp:1503-1520), which shows
//! `AddHurtEffect(4, m_Life)` because NM_NPC_DIE replaces NM_NPC_LIFE.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex};

/// Life before death per NPC id, drained by the hurt-number projection.
pub(crate) static NPC_DEATH_LIFE: LazyLock<Mutex<HashMap<String, i64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// The killing-blow life an event carries; an older server sends 0.
pub(crate) fn death_life(event: &xlqy_wire::S2cKind) -> Option<(&str, i64)> {
    match event {
        xlqy_wire::S2cKind::NpcDied {
            id,
            life_before_death,
        } if *life_before_death > 0 => Some((id.as_str(), i64::from(*life_before_death))),
        _ => None,
    }
}

/// Platform route for a decoded NPC death.
pub(crate) fn record_npc_death(event: &xlqy_wire::S2cKind) {
    if let Some((id, life)) = death_life(event) {
        NPC_DEATH_LIFE.lock().unwrap().insert(id.to_owned(), life);
    }
}

/// Browser route for every world event: deaths and basic-attack outcomes.
#[cfg(target_arch = "wasm32")]
pub(crate) fn record_combat_event(event: &xlqy_wire::S2cKind) {
    record_npc_death(event);
    if let xlqy_wire::S2cKind::ActionResult(outcome) = event {
        super::local_prediction::record_combat_outcome(outcome);
    }
}

/// Take every recorded killing-blow life.
pub(crate) fn take_npc_deaths() -> HashMap<String, i64> {
    std::mem::take(&mut *NPC_DEATH_LIFE.lock().unwrap())
}
