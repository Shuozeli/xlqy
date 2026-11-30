//! Source corpse-peeling (剥取) eligibility.
//!
//! The original client marks a dying NPC peelable when its display name is a
//! section of the 剥取 table (`KmGame::RecvNpcDie`, GameMain.cpp:1509-1513
//! sets `m_Kind`). `KmObj::PtInObj` (KmObj.cpp:405-407) then makes a dead NPC
//! hoverable and clickable only while it is peelable, so an unpeelable corpse
//! never shows the pick hand and a click falls through to the ground.

mod targets {
    include!(concat!(env!("OUT_DIR"), "/peel_targets.rs"));
}

/// Source `EntityState::Dead`, as carried by `NpcDied` and typed views.
const DEAD_STATE: i64 = 8;

/// A dead source NPC enemy. Snapshot views already decode it as `corpse`;
/// a live `NpcDied` event keeps the `enemy` kind and sets the dead state.
/// A zero life only counts against a known maximum, so an enemy view whose
/// life fields are absent is not mistaken for a corpse.
pub fn is_dead_enemy(entity: &crate::ui::Entity) -> bool {
    entity.kind == "corpse"
        || (entity.kind == "enemy"
            && (entity.state == DEAD_STATE || (entity.hp <= 0 && entity.hp_max > 0)))
}

/// `NPC_DIE && m_Kind`: a dead enemy whose display name the 剥取 table lists.
/// The skill level is deliberately not checked here; the original shows the
/// hand and reports the level requirement only on the click.
pub fn is_peelable_corpse(entity: &crate::ui::Entity) -> bool {
    is_dead_enemy(entity)
        && targets::PEEL_TARGETS
            .binary_search(&entity.name.as_str())
            .is_ok()
}

/// An opened ACT_ITEM chest (or other task object in NPC_DIE). Its name is
/// never a 剥取 section, so `m_Kind` stays 0: `KmObj::PtInObj` rejects it,
/// `KmObj::DrawName` draws no name and `KmGame::OpenItem` ignores it.
pub fn is_dead_task_object(entity: &crate::ui::Entity) -> bool {
    entity.kind == "task" && entity.state == DEAD_STATE
}

/// `KmObj::PtInObj` selection: everything except an unpeelable corpse.
pub fn is_selectable(entity: &crate::ui::Entity) -> bool {
    (!is_dead_enemy(entity) || is_peelable_corpse(entity)) && !is_dead_task_object(entity)
}

#[cfg(test)]
mod tests;
