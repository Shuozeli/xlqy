//! The 受伤 actor effect `KmNpc::BeAttacked` adds to a monster victim:
//! `sprintf(Buf, "\\Skill\\效果\\受伤\\%03d.txt", GmRandom(1, 2)); AddEffect(Buf, 0)`.

use xlqy_core::{SkillPresentation, SkillPresentationKind};

/// The exported effect id for one `GmRandom(1, 2)` roll.
pub(crate) fn hurt_effect_id(roll: u32) -> String {
    xlqy_core::tr!("效果/受伤/{:03}", 1 + roll % 2)
}

/// Only `TYPE_NPC` victims get the effect; players, pets and summons do not.
/// The local hit frame decides it, as in the source client: a monster the
/// server killed a moment before that frame still shows it.
pub(crate) fn receives_hurt_effect(target: &xlqy_core::Entity) -> bool {
    matches!(target.kind.as_str(), "enemy" | "corpse")
}

/// An owner-attached ActorEffect on the victim, like the attached login and
/// level-up effects (`vfx::map_presentation`).
pub(crate) fn hurt_effect(
    target: &xlqy_core::Entity,
    map_id: &str,
    roll: u32,
    sequence: u64,
) -> SkillPresentation {
    let x = u16::try_from(target.x.max(0)).unwrap_or(u16::MAX);
    let y = u16::try_from(target.y.max(0)).unwrap_or(u16::MAX);
    let cast_id = format!("hurt/{}/{sequence}", target.id);
    SkillPresentation {
        kind: SkillPresentationKind::ActorEffect,
        cast_id: cast_id.clone(),
        geometry_seed: cast_id,
        actor_id: target.id.clone(),
        target_id: String::new(),
        skill_id: hurt_effect_id(roll),
        level: 1,
        actor_x: x,
        actor_y: y,
        target_x: x,
        target_y: y,
        direction: u8::try_from(target.direction.rem_euclid(8)).unwrap_or(0),
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: map_id.to_owned(),
        timer_carry: 0,
        duration_ms: 0,
    }
}
