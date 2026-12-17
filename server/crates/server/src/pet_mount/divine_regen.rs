//! 神兽自动回血 (owner request 2026-11-26, design §10 decision 38).
//!
//! The original game had no pet regeneration outside 打坐 and food; this is
//! an owner-requested change. Every summoned, living 神兽 — a pet item whose
//! source class `m_Class` is 4 ([`ARTIFACT_CLASS`], labelled 神兽 for pets and
//! 神器 for other equipment) — regains [`DIVINE_PET_REGEN_PER_SECOND`] life on
//! every server effect second, in or out of combat. It never exceeds the
//! pet's live maximum life and never revives a dead pet (life 0). Pets of a
//! lower class are unchanged.
//!
//! The heal writes the durable `ItemSlot::pet_life`, the same field owned-pet
//! hits commit; the session then sets the runtime pet's life in place with
//! `MapInstance::set_owned_pet_life` (keeping its timers and effects), which
//! broadcasts `NpcChanged` (the HUD bar) every second. The inventory update
//! (the item tooltip) carries the whole bag, so it follows only every
//! [`INVENTORY_REFRESH_SECONDS`] and when the pet is full ([`shows_in_bag`]):
//! at 10 life per second a fighting pet is below its maximum all the time.
use xlqy3_shared::models::{ItemSlot, PlayerState};

use super::{PET_KIND, PET_SLOT};
use crate::equipment_progression::classes::ARTIFACT_CLASS;
use crate::items::ItemCatalogue;

/// Life a 神兽 regains each second. Tune here; the logic reads only this.
pub(crate) const DIVINE_PET_REGEN_PER_SECOND: i32 = 10;

/// Seconds between inventory updates while a pet keeps regenerating.
pub(crate) const INVENTORY_REFRESH_SECONDS: i32 = 5;

/// Whether this second's regeneration is sent as an inventory update.
pub(crate) fn shows_in_bag(player: &PlayerState, items: &ItemCatalogue) -> bool {
    let full = player
        .inventory
        .equip
        .get(PET_SLOT)
        .and_then(Option::as_ref)
        .is_some_and(|pet| {
            super::spring::pet_life_max(pet, items).is_some_and(|max| pet.pet_life >= max)
        });
    full || player.online_time_secs % INVENTORY_REFRESH_SECONDS == 0
}

/// Whether `pet` is a 神兽 (pet item of source class 4).
pub(crate) fn is_divine(pet: &ItemSlot) -> bool {
    pet.kind == PET_KIND && pet.item_class >= ARTIFACT_CLASS
}

/// `seconds` of regeneration on `pet`. Returns whether its life changed.
pub(crate) fn heal(pet: &mut ItemSlot, life_max: i32, seconds: i32) -> bool {
    if !is_divine(pet) || seconds <= 0 || pet.pet_life <= 0 || pet.pet_life >= life_max {
        return false;
    }
    let amount = i64::from(DIVINE_PET_REGEN_PER_SECOND) * i64::from(seconds);
    pet.pet_life = (i64::from(pet.pet_life) + amount).min(i64::from(life_max)) as i32;
    true
}

/// Regenerate the equipped pet for one effect second when it is `summoned`
/// (its live runtime entity is on the owner's map). Returns the pet's life
/// before and after when it changed.
pub(crate) fn tick_player(
    player: &mut PlayerState,
    items: &ItemCatalogue,
    summoned: bool,
) -> Option<(i32, i32)> {
    if !summoned {
        return None;
    }
    let pet = player
        .inventory
        .equip
        .get_mut(PET_SLOT)
        .and_then(Option::as_mut)?;
    let life_max = super::spring::pet_life_max(pet, items)?;
    let before = pet.pet_life;
    heal(pet, life_max, 1).then_some((before, pet.pet_life))
}
