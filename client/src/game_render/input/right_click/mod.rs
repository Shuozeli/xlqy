use bevy::prelude::Vec2;

mod player_menu;
pub(super) use player_menu::popmenu;

/// Reproduce `KmGame::OnMouseDown(mbRight)` + `UseQuickSkill(m_UseSkill)`.
/// The last selected quick slot is repeated at the hovered entity, else the
/// locked skill/combat target (`m_Spc.m_Npc`), else the clicked world point.
pub(super) fn skill_command(
    current_slot: u8,
    world: &xlqy_core::WorldSnapshot,
    cursor_world: Vec2,
    selected: Option<&xlqy_core::Entity>,
    locked_target_id: Option<&str>,
) -> Option<xlqy_app::ClientCommand> {
    let skill_id = world.quick_skill_ids.get(usize::from(current_slot))?.trim();
    if skill_id.is_empty() {
        return None;
    }
    let point = (
        source_coordinate(cursor_world.x),
        source_coordinate(cursor_world.y),
    );
    let aim = xlqy_core::source_quick_skill_aim_with_locked(
        world,
        skill_id,
        selected,
        locked_target_id,
        Some(point),
    );
    Some(xlqy_app::ClientCommand::UseSkill {
        skill_id: skill_id.to_owned(),
        target_id: aim.target_id,
        target_x: aim.x,
        target_y: aim.y,
        client_action_id: 0,
    })
}

fn source_coordinate(value: f32) -> u16 {
    value.round().clamp(0.0, f32::from(u16::MAX)) as u16
}

#[cfg(test)]
mod tests;
