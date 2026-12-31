//! `KmGame::UseQuickSkill` (GameClient/Src/GameMain.cpp:2279-2315): the point
//! a quick-skill cast (hotkey F1-F10, skill bar or right click) starts from.

use super::rule::{source_skill_aim, SkillAim};
use crate::{Entity, SkillFunction, WorldSnapshot};

/// KmNpc::ProcessAI (blade2/src/KmNpc.cpp:1050-1056) drops the locked
/// `m_Npc` once it is more than 400 x 300 pixels from the hero.
const LOCK_RANGE_X: i64 = 400;
const LOCK_RANGE_Y: i64 = 300;

fn is_relive_skill(world: &WorldSnapshot, skill_id: &str) -> bool {
    world
        .skill_defs
        .iter()
        .find(|def| def.skill_id == skill_id)
        .is_some_and(|def| def.automation.function == SkillFunction::Relive)
}

fn is_actor(entity: &Entity) -> bool {
    if entity.state == 8 || entity.kind == "corpse" {
        return false;
    }
    if entity.kind == "enemy" && entity.hp_max > 0 && entity.hp <= 0 {
        return false;
    }
    matches!(
        entity.kind.as_str(),
        "enemy" | "npc" | "player" | "pet" | "summon"
    )
}

/// Whether `entity` can become or stay the locked skill target (`m_Spc.m_Npc`)
/// for `skill_id` (`KmSpc::UseSkill` lines 288-324): excludes ground items,
/// corpses and dig/gather/task objects; allows a dead player only for
/// `FUNC_RELIVE`.
pub fn is_skill_lockable_actor(world: &WorldSnapshot, skill_id: &str, entity: &Entity) -> bool {
    if entity.kind == "player" && entity.state == 8 && is_relive_skill(world, skill_id) {
        return true;
    }
    is_actor(entity)
}

fn within_lock_range(world: &WorldSnapshot, entity: &Entity) -> bool {
    (entity.x - world.char.x).abs() <= LOCK_RANGE_X
        && (entity.y - world.char.y).abs() <= LOCK_RANGE_Y
}

/// The locked attack target (`m_Spc.m_Npc`), if it is still on the map and
/// within the lock range.
pub fn locked_target(world: &WorldSnapshot) -> Option<&Entity> {
    let combat = world.combat.as_ref()?;
    world
        .entities
        .iter()
        .find(|entity| {
            (!combat.target_id.is_empty() && entity.id == combat.target_id)
                || (combat.target_id.is_empty() && entity.name == combat.name)
        })
        .filter(|entity| is_actor(entity))
        .filter(|entity| within_lock_range(world, entity))
}

fn locked_target_for_skill<'a>(
    world: &'a WorldSnapshot,
    skill_id: &str,
    locked_target_id: Option<&str>,
) -> Option<&'a Entity> {
    if let Some(target_id) = locked_target_id.filter(|id| !id.is_empty()) {
        if let Some(entity) = world
            .entities
            .iter()
            .find(|entity| entity.id == target_id)
            .filter(|entity| is_skill_lockable_actor(world, skill_id, entity))
            .filter(|entity| within_lock_range(world, entity))
        {
            return Some(entity);
        }
    }
    locked_target(world)
}

/// Resolve a quick-skill cast. Source order: the hovered object (`m_SelObj`,
/// which also becomes the locked target), else the locked target, else the
/// mouse world point `m_MouseX + m_Map.GetX()`. `mouse` is `None` only when
/// no cursor is known; the cast then starts from the hero.
pub fn source_quick_skill_aim(
    world: &WorldSnapshot,
    skill_id: &str,
    hovered: Option<&Entity>,
    mouse: Option<(u16, u16)>,
) -> SkillAim {
    source_quick_skill_aim_with_locked(world, skill_id, hovered, None, mouse)
}

/// Same as [`source_quick_skill_aim`], also honoring the client's UI-locked
/// target (`model.locked_target_id`, corresponding to original `m_Spc.m_Npc`,
/// which persists across skill casts after the server clears melee
/// `world.combat`).
pub fn source_quick_skill_aim_with_locked(
    world: &WorldSnapshot,
    skill_id: &str,
    hovered: Option<&Entity>,
    locked_target_id: Option<&str>,
    mouse: Option<(u16, u16)>,
) -> SkillAim {
    let candidate = hovered
        .filter(|entity| is_skill_lockable_actor(world, skill_id, entity))
        .or_else(|| locked_target_for_skill(world, skill_id, locked_target_id));
    let own = (
        world.char.x.clamp(0, i64::from(u16::MAX)) as u16,
        world.char.y.clamp(0, i64::from(u16::MAX)) as u16,
    );
    source_skill_aim(world, skill_id, candidate, mouse.unwrap_or(own))
}
