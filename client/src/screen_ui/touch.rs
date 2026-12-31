//! A lifted finger is still there for the click it makes.

use bevy::ecs::entity::EntityHashSet;
use bevy::prelude::*;
use bevy_egui::{egui, EguiInput, EguiPreUpdateSet};

pub(super) struct TouchPlugin;

impl Plugin for TouchPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(
            PreUpdate,
            finger_stays_for_its_click
                .after(EguiPreUpdateSet::ProcessInput)
                .before(EguiPreUpdateSet::BeginPass)
                .run_if(crate::runtime::window_idle::drawn),
        );
    }
}

/// The screen UI hears that a finger is gone one frame after it lifted: a
/// window that asks where a click was (to close a menu on a tap beside it)
/// finds the pointer there, as with a mouse. Runs before the UI's pass begins.
fn finger_stays_for_its_click(
    mut contexts: Query<(Entity, &mut EguiInput)>,
    mut late: Local<EntityHashSet>,
) {
    for (context, mut input) in &mut contexts {
        let events = &input.events;
        let lifted = events.iter().any(|event| {
            matches!(
                event,
                egui::Event::Touch {
                    phase: egui::TouchPhase::End,
                    ..
                }
            )
        });
        let gone = lifted && events.last() == Some(&egui::Event::PointerGone);
        if !gone && !late.contains(&context) {
            continue;
        }
        if gone {
            input.events.pop();
        }
        if late.remove(&context) {
            input.events.insert(0, egui::Event::PointerGone);
        }
        if gone {
            late.insert(context);
        }
    }
}

#[cfg(test)]
#[path = "touch_tests.rs"]
mod tests;
