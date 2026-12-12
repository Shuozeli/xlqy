use super::CompanionCommand;
use xlqy_core::{Entity, EntityInteraction, WorldSnapshot};

/// Whether the hero has a living pet or summon on the map: only then is the
/// owner's combat object worth publishing.
pub fn has_living_companion(world: &WorldSnapshot) -> bool {
    world.entities.iter().any(|entity| {
        matches!(entity.kind.as_str(), "pet" | "summon")
            && entity.owner_name == world.char.name
            && entity.hp > 0
            && entity.state != 8
    })
}

fn is_combat_object(target: &Entity) -> bool {
    target.hp > 0
        && target.state != 8
        && !target.id.is_empty()
        && (target.kind == "player"
            || matches!(
                target.interaction,
                EntityInteraction::PassiveAttack | EntityInteraction::ActiveAttack
            ))
}

/// GameMain::MouseDown without Shift: every left click first clears
/// `m_Spc.m_Object` (`GameMain.cpp:667`) and a clicked object replaces it
/// (`GameMain.cpp:686`). The owned TYPE_PET/TYPE_SMN AI (`KmNpc.cpp:1137`)
/// adopts only an attackable monster or another player, so every other click
/// is published as a clear. Only an owner with a living companion needs it.
pub fn combat_object_command(
    shift: bool,
    has_companion: bool,
    map_id: &str,
    target: Option<&Entity>,
) -> Option<CompanionCommand> {
    if shift || !has_companion || map_id.is_empty() {
        return None;
    }
    Some(CompanionCommand::CombatObject {
        map_id: map_id.into(),
        target_id: target
            .filter(|target| is_combat_object(target))
            .map(|target| target.id.clone())
            .unwrap_or_default(),
    })
}

/// GameMain::MouseDown: Shift changes only combat selection and empty ground.
/// Talk, items, mines, herbs and corpses retain their ordinary interactions.
pub fn pointer_command(
    shift: bool,
    map_id: &str,
    target: Option<&Entity>,
    point: (f32, f32),
) -> Option<CompanionCommand> {
    if !shift || map_id.is_empty() {
        return None;
    }
    if let Some(target) = target {
        return is_combat_object(target).then(|| CompanionCommand::Attack {
            map_id: map_id.into(),
            target_id: target.id.clone(),
        });
    }
    fn center(value: f32, cell: u16) -> Option<u16> {
        if !value.is_finite() || !(0.0..=f32::from(u16::MAX)).contains(&value) {
            return None;
        }
        let value = value as u16;
        Some(value - value % cell + cell / 2)
    }
    Some(CompanionCommand::Move {
        map_id: map_id.into(),
        x: center(point.0, 64)?,
        y: center(point.1, 32)?,
    })
}
