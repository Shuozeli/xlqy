//! `S2cNpcDied.life_before_death`: the killing-blow number of
//! `KmGame::RecvNpcDie` (GameClient/Src/GameMain.cpp:1503-1520), which shows
//! `AddHurtEffect(4, m_Life)` because NM_NPC_DIE replaces NM_NPC_LIFE.

use std::collections::{HashMap, HashSet};
use std::sync::{LazyLock, Mutex};

/// Life before death per NPC id, drained by the hurt-number projection.
pub(crate) static NPC_DEATH_LIFE: LazyLock<Mutex<HashMap<String, i64>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

/// Target ids whose latest server-authored hit was a critical strike, drained
/// into the hurt-number projection so both desktop/web and mobile floaters
/// highlight critical damage.
pub(crate) static CRITICAL_HIT_TARGETS: LazyLock<Mutex<HashSet<String>>> =
    LazyLock::new(|| Mutex::new(HashSet::new()));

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

/// Take every recorded killing-blow life.
pub(crate) fn take_npc_deaths() -> HashMap<String, i64> {
    std::mem::take(&mut *NPC_DEATH_LIFE.lock().unwrap())
}

/// Record a critical hit target id from `S2cActionResult`.
pub(crate) fn record_critical_outcome(
    outcome: &xlqy_wire::ActionOutcome,
    local_player_name: Option<&str>,
) {
    if !outcome.critical || outcome.target_id.is_empty() {
        return;
    }
    let mut guard = CRITICAL_HIT_TARGETS.lock().unwrap();
    guard.insert(outcome.target_id.clone());
    if let Some(name) = local_player_name {
        if !name.is_empty() && outcome.target_id == format!("entity/player/{name}") {
            guard.insert("player.local".to_owned());
        }
    }
}

/// Record a critical hit from `S2cPlayerHit`.
pub(crate) fn record_player_hit_crit(
    target: &str,
    is_crit: bool,
    local_player_name: Option<&str>,
) {
    if !is_crit || target.is_empty() {
        return;
    }
    let mut guard = CRITICAL_HIT_TARGETS.lock().unwrap();
    guard.insert(format!("entity/player/{target}"));
    if local_player_name.is_some_and(|name| !name.is_empty() && name == target) {
        guard.insert("player.local".to_owned());
    }
}

/// Take every target id marked critical since the previous frame.
pub(crate) fn take_critical_hits() -> HashSet<String> {
    std::mem::take(&mut *CRITICAL_HIT_TARGETS.lock().unwrap())
}
