//! Source compositing space of the world camera.
//!
//! The original engine blends every sprite in its gamma-encoded 16-bit
//! framebuffer: `GmDrawImageAlpha` (blade/src/GmDrawImageAlpha.cpp:172-204)
//! copies a run whose alpha byte is >= 0xC0 and otherwise writes
//! `(src * a + dst * (32 - a)) / 32` with `a = alpha >> 3` on the stored 565
//! values. Skill effects reach it through `KmEffect` -> `KmObj::DrawImage` ->
//! `KmImgFile::DrawAlpha` (blade2/src/KmObj.cpp:85-96, 310-319); there is no
//! additive or highlight mode for effects.
//!
//! Bevy's default 2D camera blends in linear light instead. Linear blending
//! of a low-alpha glow over a dark ground is far brighter than the source's
//! gamma blend (a 6 % white haze reads ~67/255 instead of ~15/255), which
//! turned the faint glow rings of effects such as 冰盾护域 or 千剑万仞 into a
//! pale "white halo". The world camera therefore composites in sRGB
//! (gamma) space, as the original did.
//!
//! `CompositingSpace::Srgb` on an 8-bit camera needs a view-format texture
//! that WebGL2 cannot create, so the world camera keeps its intermediate
//! texture in `Rgba16Float` (`Hdr`) and stores gamma-encoded values there; the
//! final blit converts them for the sRGB surface. `Camera2d` keeps
//! `Tonemapping::None`, so nothing remaps those values in between.
//! Sprites are axis-aligned quads, so the camera draws without MSAA like the
//! source blitter.
//!
//! A device that cannot render to and blend on `Rgba16Float` (WebGL2 without
//! `EXT_color_buffer_float`) keeps the previous single linear `Camera2d`, so
//! it never shows a blank world (`runtime_config::world_compositing`).

use bevy::camera::{CompositingSpace, Hdr};
use bevy::prelude::*;
use bevy::render::renderer::RenderAdapter;
use bevy::render::view::Msaa;

use crate::runtime_config::world_compositing::{self, WorldCompositing};

/// The world camera: sprites, map, actors, text and VFX.
pub fn world_camera() -> impl Bundle {
    (Camera2d, Hdr, CompositingSpace::Srgb, Msaa::Off)
}

/// Spawns the world camera on the path this device supports.
pub(crate) struct CompositingPlugin;

impl Plugin for CompositingPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Startup, spawn_world_camera);
    }
}

fn spawn_world_camera(mut commands: Commands, adapter: Option<Res<RenderAdapter>>) {
    let (path, detail) = world_compositing::decide(adapter.as_deref());
    world_compositing::report(path, &detail);
    match path {
        WorldCompositing::SourceGamma => commands.spawn((world_camera(), path)),
        WorldCompositing::LinearFallback => commands.spawn((Camera2d, path)),
    };
}

#[cfg(test)]
#[path = "compositing_tests.rs"]
mod tests;
