//! Hide the OS cursor while the source cursor image is drawn.
//!
//! The original client has exactly one cursor: `KmGame::LoadCursor` loads
//! `\face\cursor\*.ani` with `LoadCursorFromFile` and `KmGame::SetCursor`
//! makes it the form's OS cursor (GameMain.cpp:2689-2723). We draw those
//! frames in egui instead, so the OS cursor must be hidden.
//!
//! egui's `CursorIcon::None` does not do that here: bevy_egui
//! 0.41 maps it to `SystemCursorIcon::Default` (helpers.rs:48 / output.rs:104),
//! which leaves the arrow showing next to the in-game cursor. The window's
//! `CursorOptions::visible` is the setting winit honours on every platform
//! (on the web and in Electron it sets the canvas style to `cursor: none`).

use bevy::prelude::*;
use bevy::window::{CursorOptions, PrimaryWindow};

/// Copy the screen frame's decision onto the primary window. Only writes on a
/// change so winit is not asked to re-apply the cursor every frame.
pub fn sync_system_cursor(
    runtime: Res<crate::screen_ui::root::ScreenUiRuntime>,
    mut windows: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    let visible = !runtime.hide_system_cursor;
    for mut options in &mut windows {
        if options.visible != visible {
            options.visible = visible;
        }
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;
    use bevy::prelude::*;
    use bevy::window::{CursorOptions, PrimaryWindow};

    use super::sync_system_cursor;
    use crate::screen_ui::root::ScreenUiRuntime;

    fn window_cursor_visible(hide_system_cursor: bool) -> bool {
        let mut world = World::new();
        let mut runtime = ScreenUiRuntime::default();
        runtime.hide_system_cursor = hide_system_cursor;
        world.insert_resource(runtime);
        let window = world.spawn((PrimaryWindow, CursorOptions::default())).id();
        world.run_system_once(sync_system_cursor).unwrap();
        world.get::<CursorOptions>(window).unwrap().visible
    }

    #[test]
    fn os_cursor_is_hidden_while_the_source_cursor_is_drawn() {
        // Arrange / Act
        let visible = window_cursor_visible(true);

        // Assert
        assert!(!visible);
    }

    #[test]
    fn os_cursor_returns_when_no_source_cursor_is_drawn() {
        // Arrange / Act: pre-game screens and the letterbox draw no source cursor.
        let visible = window_cursor_visible(false);

        // Assert
        assert!(visible);
    }
}
