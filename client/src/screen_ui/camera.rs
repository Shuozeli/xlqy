//! The screen-UI camera: egui and Bevy UI drawn over the world camera.
//!
//! The world camera composites in the source's gamma space (see
//! `game_render::sprite::compositing`), but bevy_egui's pipeline only targets
//! an sRGB (linear-blending) main texture. The screen UI therefore renders on
//! its own camera above the world: it draws no world sprites, clears to
//! transparent and lays its premultiplied result over the world's output.
//! On the linear fallback path the world camera is the old single camera, so
//! the primary egui context goes back onto it.

use bevy::camera::visibility::RenderLayers;
use bevy::camera::CameraOutputMode;
use bevy::prelude::*;
use bevy::render::render_resource::BlendState;
use bevy::render::view::Msaa;
use bevy::ui::IsDefaultUiCamera;
use bevy_egui::PrimaryEguiContext;

use crate::runtime_config::world_compositing::WorldCompositing;

/// Draw order of the screen-UI camera; the world camera keeps order 0.
pub const UI_CAMERA_ORDER: isize = 1;

/// The camera that owns the primary egui context and the default Bevy UI.
pub fn ui_camera() -> impl Bundle {
    (
        Camera2d,
        Camera {
            order: UI_CAMERA_ORDER,
            clear_color: ClearColorConfig::Custom(Color::NONE),
            // egui and Bevy UI blend "over" into a transparent target, so the
            // texture holds premultiplied colour; keep the world beneath it.
            output_mode: CameraOutputMode::Write {
                blend_state: Some(BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                clear_color: ClearColorConfig::None,
            },
            ..default()
        },
        // World sprites and Text2d belong to the world camera only.
        RenderLayers::none(),
        Msaa::Off,
        IsDefaultUiCamera,
        PrimaryEguiContext,
    )
}

/// Runs after the world camera exists (spawned in `Startup`).
pub(super) fn spawn_ui_camera(
    mut commands: Commands,
    world_cameras: Query<(Entity, &WorldCompositing)>,
) {
    for (camera, path) in &world_cameras {
        match path {
            WorldCompositing::SourceGamma => {
                commands.spawn(ui_camera());
            }
            WorldCompositing::LinearFallback => {
                commands.entity(camera).insert(PrimaryEguiContext);
            }
        }
    }
}

#[cfg(test)]
#[path = "camera_tests.rs"]
mod tests;
