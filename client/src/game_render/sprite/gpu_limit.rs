//! Tells the picture loaders what the graphics device can do: its texture size
//! limit and whether it reads BC7 blocks.

use bevy::prelude::*;
use bevy::render::render_resource::WgpuFeatures;
use bevy::render::{renderer::RenderDevice, RenderApp, RenderStartup};

pub(crate) struct GpuAtlasLimitPlugin;

impl Plugin for GpuAtlasLimitPlugin {
    fn build(&self, app: &mut App) {
        if let Some(render_app) = app.get_sub_app_mut(RenderApp) {
            render_app.add_systems(RenderStartup, |device: Res<RenderDevice>| {
                super::set_max_direct_atlas_side(device.limits().max_texture_dimension_2d);
                let blocks = device
                    .features()
                    .contains(WgpuFeatures::TEXTURE_COMPRESSION_BC);
                crate::runtime_config::art_set::read_blocks(blocks);
            });
        }
    }
}
