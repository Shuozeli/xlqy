use crate::{Actions, Walker};
use bevy::prelude::*;
use xlqy_core::{Entity, WorldSnapshot};

pub(in crate::game_render::input) fn pointer(
    keys: &ButtonInput<KeyCode>,
    world: &WorldSnapshot,
    target: Option<&Entity>,
    point: Vec2,
    actions: &mut Actions,
    walker: &mut Walker,
) -> bool {
    if world.char.dead || world.char.life[0] <= 0 {
        return false;
    }
    let shift = keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight);
    // GameMain.cpp:667/686: a plain click replaces `m_Spc.m_Object`, which the
    // living pet/summon adopts at once (KmNpc.cpp:1137) while the owner walks.
    if let Some(command) = xlqy_app::companions::combat_object_command(
        shift,
        has_living_companion(world),
        &world.char.map,
        target,
    ) {
        actions.push_typed(xlqy_app::ClientCommand::Companion(command));
    }
    let Some(command) =
        xlqy_app::companions::pointer_command(shift, &world.char.map, target, (point.x, point.y))
    else {
        return false;
    };
    walker.pending = None;
    actions.push_typed(xlqy_app::ClientCommand::Companion(command));
    true
}

fn has_living_companion(world: &WorldSnapshot) -> bool {
    world.entities.iter().any(|entity| {
        matches!(entity.kind.as_str(), "pet" | "summon")
            && entity.owner_name == world.char.name
            && entity.hp > 0
            && entity.state != 8
    })
}
