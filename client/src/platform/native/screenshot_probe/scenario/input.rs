//! The local-only scenario injects Bevy button state after InputSystems clears
//! the previous frame, before the production Update keyboard/pointer systems.
//! It does not synthesize a macOS event or validate the physical input stack.

use bevy::prelude::*;
use bevy::window::PrimaryWindow;

use super::{Scenario, Stage};

pub(super) fn inject(
    mut scenario: ResMut<Scenario>,
    mut keys: ResMut<ButtonInput<KeyCode>>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if scenario.input_sent {
        return;
    }
    match scenario.stage {
        Stage::InventoryOpening | Stage::InventoryClosing => {
            keys.press(KeyCode::KeyE);
            scenario.input_sent = true;
            eprintln!("native E2E synthesized Bevy KeyE press");
        }
        Stage::Move => {
            let Some(click) = scenario.pending_click else {
                return;
            };
            let Ok(mut window) = windows.single_mut() else {
                scenario.failure = Some("native E2E has no primary window for ground click".into());
                return;
            };
            window.set_cursor_position(Some(click.cursor));
            mouse.press(MouseButton::Left);
            scenario.input_sent = true;
            eprintln!(
                "native E2E synthesized Bevy ground click at {:.1},{:.1}",
                click.cursor.x, click.cursor.y
            );
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net::screenshot_probe::scenario::{config::Mode, Config, WalkClick};

    fn app(stage: Stage) -> App {
        let mut app = App::new();
        app.add_plugins(bevy::input::InputPlugin)
            .insert_resource(Scenario::new(Config {
                dir: std::env::temp_dir(),
                mode: Mode::Fresh,
                account: "synthetic_input".into(),
                character: "Hero".into(),
            }))
            .add_systems(PreUpdate, inject.after(bevy::input::InputSystems));
        app.world_mut().resource_mut::<Scenario>().stage = stage;
        app.world_mut().spawn((
            Window {
                resolution: (800, 600).into(),
                ..Default::default()
            },
            PrimaryWindow,
        ));
        app
    }

    #[test]
    fn keyboard_press_is_visible_after_bevy_input_clear() {
        // Arrange
        let mut app = app(Stage::InventoryOpening);

        // Act
        app.update();

        // Assert
        assert!(app
            .world()
            .resource::<ButtonInput<KeyCode>>()
            .just_pressed(KeyCode::KeyE));
        assert!(app.world().resource::<Scenario>().input_sent);
    }

    #[test]
    fn click_sets_primary_window_cursor_and_mouse_edge_in_same_frame() {
        // Arrange
        let mut app = app(Stage::Move);
        app.world_mut().resource_mut::<Scenario>().pending_click = Some(WalkClick {
            cursor: Vec2::new(464.0, 300.0),
            destination: Vec2::new(1_064.0, 1_000.0),
        });

        // Act
        app.update();

        // Assert
        let mut query = app
            .world_mut()
            .query_filtered::<&Window, With<PrimaryWindow>>();
        assert_eq!(
            query.single(app.world()).unwrap().cursor_position(),
            Some(Vec2::new(464.0, 300.0))
        );
        assert!(app
            .world()
            .resource::<ButtonInput<MouseButton>>()
            .just_pressed(MouseButton::Left));
    }
}
