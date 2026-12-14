//! `KmFallItem` weather layers (GameClient/Src/FallItem.cpp): screen-space
//! particles started by `KmGame::WeatherEffect`, advanced once per source
//! tick by `KmGame::OnAnimation` and drawn above the world, after the chat
//! bubbles and before the screen fade (GameMain.cpp 176, 331).

mod model;
mod render;
#[cfg(test)]
mod tests;

pub(crate) use render::{draw_weather, WeatherLayer};

use bevy::prelude::*;

pub(crate) struct WeatherPlugin;

impl Plugin for WeatherPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<WeatherLayer>().add_systems(
            Update,
            draw_weather
                .run_if(crate::runtime::window_idle::drawn)
                .after(super::vfx::advance_vfx)
                .before(super::WorldFrameSet::Projection),
        );
    }
}
