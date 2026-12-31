//! A finger on the picture is the left mouse button.
//!
//! The screen UI reads touches itself (`screen_ui::touch`), but world clicks, the
//! held run and the hovered object read the mouse. The first finger down
//! presses the left button at its place, moves the cursor with it and lets go
//! when it lifts. The browser sends a touch either as a touch or as a mouse,
//! never as both (winit listens to pointer events and leaves the mouse events
//! a browser makes up after a touch alone), so nothing happens twice. A real
//! mouse is untouched: without a finger this system changes nothing.

use bevy::input::touch::{TouchInput, TouchPhase};
use bevy::prelude::*;
use bevy::window::PrimaryWindow;

pub struct FingerPlugin;

impl Plugin for FingerPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FingerPointer>().add_systems(
            PreUpdate,
            finger_is_left_button.after(bevy::input::InputSystems),
        );
    }
}

#[derive(Resource, Default, Debug)]
struct FingerPointer {
    /// The finger that is the pointer; further fingers do nothing here.
    finger: Option<u64>,
    /// Where the finger lifted: the cursor stays there for this frame's click
    /// and is then nowhere until the mouse moves or clicks. A run that goes on
    /// after a long hold keeps its direction so.
    lifted: Option<Vec2>,
}

/// Runs after the frame's mouse input is read (`InputSystems`).
fn finger_is_left_button(
    mut touches: MessageReader<TouchInput>,
    mut pointer: ResMut<FingerPointer>,
    mut mouse: ResMut<ButtonInput<MouseButton>>,
    mut windows: Query<&mut Window, With<PrimaryWindow>>,
) {
    if touches.is_empty() && pointer.lifted.is_none() {
        return;
    }
    let Ok(mut window) = windows.single_mut() else {
        return;
    };
    // The window is written past change detection: a changed cursor would make
    // winit move the real one (a browser cannot, and logs an error).
    let window = window.bypass_change_detection();
    if let Some(at) = pointer.lifted.take() {
        // Unless the mouse has come in meanwhile.
        if window.cursor_position() == Some(at) {
            window.set_cursor_position(None);
        }
    }
    for touch in touches.read() {
        match touch.phase {
            TouchPhase::Started if pointer.finger.is_none() => {
                pointer.lifted = None;
                pointer.finger = Some(touch.id);
                window.set_cursor_position(Some(touch.position));
                mouse.press(MouseButton::Left);
            }
            TouchPhase::Moved if pointer.finger == Some(touch.id) => {
                window.set_cursor_position(Some(touch.position));
            }
            TouchPhase::Ended | TouchPhase::Canceled if pointer.finger == Some(touch.id) => {
                pointer.finger = None;
                pointer.lifted = window.cursor_position();
                mouse.release(MouseButton::Left);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;
