//! `KmGame::UseQuickSkill` (GameClient/Src/GameMain.cpp:2279-2315): the point
//! a quick-skill cast (hotkey F1-F10, skill bar or right click) starts from.

use super::rule::{source_skill_aim, SkillAim};
use crate::{Entity, WorldSnapshot};

/// KmNpc::ProcessAI (blade2/src/KmNpc.cpp:1050-1056) drops the locked
/// `m_Npc` once it is more than 400 x 300 pixels from the hero.
const LOCK_RANGE_X: i64 = 400;
const LOCK_RANGE_Y: i64 = 300;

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
        .filter(|entity| {
            (entity.x - world.char.x).abs() <= LOCK_RANGE_X
                && (entity.y - world.char.y).abs() <= LOCK_RANGE_Y
        })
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
    let candidate = hovered
        .filter(|entity| is_actor(entity))
        .or_else(|| locked_target(world));
    let own = (
        world.char.x.clamp(0, i64::from(u16::MAX)) as u16,
        world.char.y.clamp(0, i64::from(u16::MAX)) as u16,
    );
    source_skill_aim(world, skill_id, candidate, mouse.unwrap_or(own))
}
