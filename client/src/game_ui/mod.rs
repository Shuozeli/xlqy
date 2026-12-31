//! Renderer-neutral UI semantics and world-text resources.

pub mod binding;
pub mod root;
pub mod screens;
pub mod semantics;
pub mod skin;
pub mod theme;
pub mod trace;

use bevy::prelude::*;

/// Installs the typed renderer/application boundary and world-text font.
pub struct GameUiPlugin;

impl Plugin for GameUiPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<semantics::UiEventQueue>()
            .init_resource::<skin::UiSkin>()
            .add_systems(Startup, skin::load)
            .add_systems(
                Update,
                (
                    binding::advance_ui_clock,
                    crate::runtime::chat_store::observe,
                    crate::runtime::side_chat::poll_actions,
                    binding::drain_ui_events,
                    crate::runtime::side_chat::push_state,
                    crate::runtime::chat_store::save,
                    skin::apply_font,
                )
                    .chain()
                    .before(crate::game_render::input::keyboard_actions),
            );
    }
}
