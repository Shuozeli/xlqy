//! Who a touch press targets when nothing is hovered: the locked target,
//! else the nearest hostile inside the source 400x300 window, else the
//! hero (`KmNpc::ProcessAI` drops `m_Npc` beyond 400x300, and
//! `source_magic_target_in_range` refuses casts past it).

use glam::Vec2;
use xlqy_core::{Entity, EntityInteraction, WorldSnapshot};

/// Source magic/lock window around the hero.
pub const MAGIC_RANGE_X: u16 = 400;
pub const MAGIC_RANGE_Y: u16 = 300;

/// The resolved target of a press.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AutoTarget<'a> {
    Locked(&'a Entity),
    Nearest(&'a Entity),
    Hero,
}

impl<'a> AutoTarget<'a> {
    pub fn entity(self) -> Option<&'a Entity> {
        match self {
            Self::Locked(entity) | Self::Nearest(entity) => Some(entity),
            Self::Hero => None,
        }
    }
}

/// A living monster the hero may attack.
pub fn is_hostile(entity: &Entity) -> bool {
    let attackable = match entity.interaction {
        EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack => true,
        EntityInteraction::Unspecified => entity.kind == "enemy",
        _ => false,
    };
    attackable && entity.kind == "enemy" && entity.hp > 0 && entity.state != 8
}

/// Inside the 400x300 window around `hero`.
pub fn in_magic_window(entity: &Entity, hero: Vec2) -> bool {
    (entity.x as f32 - hero.x).abs() <= f32::from(MAGIC_RANGE_X)
        && (entity.y as f32 - hero.y).abs() <= f32::from(MAGIC_RANGE_Y)
}

fn is_actor(entity: &Entity) -> bool {
    if entity.state == 8 || entity.kind == "corpse" {
        return false;
    }
    if entity.kind == "enemy" && entity.hp <= 0 {
        return false;
    }
    matches!(
        entity.kind.as_str(),
        "enemy" | "npc" | "player" | "pet" | "summon"
    ) && entity.hp >= 0
}

/// The press target: `locked` (the client's own lock, else the server's
/// combat target) when it is still in the window, else the nearest hostile
/// in the window, else the hero.
pub fn auto_target<'a>(
    world: &'a WorldSnapshot,
    locked: Option<&str>,
    hero: Vec2,
) -> AutoTarget<'a> {
    let server_lock = world
        .combat
        .as_ref()
        .map(|combat| combat.target_id.as_str())
        .filter(|id| !id.is_empty());
    let lock = locked.or(server_lock).and_then(|id| {
        world
            .entities
            .iter()
            .find(|entity| entity.id == id && is_actor(entity) && in_magic_window(entity, hero))
    });
    if let Some(entity) = lock {
        return AutoTarget::Locked(entity);
    }
    let distance = |entity: &Entity| Vec2::new(entity.x as f32, entity.y as f32).distance(hero);
    world
        .entities
        .iter()
        .filter(|entity| is_hostile(entity) && in_magic_window(entity, hero))
        .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        .map_or(AutoTarget::Hero, AutoTarget::Nearest)
}
