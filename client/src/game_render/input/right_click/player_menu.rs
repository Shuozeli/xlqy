use bevy::prelude::Vec2;

/// `GameMain.cpp:760-768`: Ctrl+right-click on another player (`TYPE_MPC`)
/// opens the player interaction PopMenu at the cursor instead of casting.
/// `cursor` is the click in logical 800x600 plane coordinates.
pub(in crate::game_render::input) fn popmenu(
    control: bool,
    world: &xlqy_core::WorldSnapshot,
    selected: Option<&xlqy_core::Entity>,
    cursor: Vec2,
) -> Option<xlqy_core::PlayerMenu> {
    let player = selected.filter(|entity| {
        control
            && entity.kind == "player"
            && !entity.name.trim().is_empty()
            && entity.name != world.char.name
    })?;
    let anchor = [cursor.x.round() as i16, cursor.y.round() as i16];
    xlqy_core::PlayerMenu::for_world_player(world, &player.name, anchor)
}

#[cfg(test)]
#[path = "player_menu_tests.rs"]
mod tests;
