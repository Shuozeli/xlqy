use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::{
    render_asset::RenderAssets,
    render_resource::{BindGroup, BindGroupEntry, BindingResource, PipelineCache, SamplerId, TextureViewId},
    renderer::RenderDevice,
    sync_world::MainEntity,
    texture::GpuImage,
    Render, RenderApp, RenderSystems,
};
use bevy::ecs::schedule::ScheduleCleanupPolicy;
use bevy_egui::render::{
    systems::{queue_bind_groups_system, EguiTextureBindGroups, EguiTextureId, ExtractedEguiTextures},
    EguiPipeline,
};

use super::cache::ReuseCache;

/// Must be added after `EguiPlugin`, so its `finish` runs after egui's.
pub(crate) struct TextureBindGroupsPlugin;

impl Plugin for TextureBindGroupsPlugin {
    fn build(&self, _app: &mut App) {}

    fn finish(&self, app: &mut App) {
        let Some(render_app) = app.get_sub_app_mut(RenderApp) else {
            return;
        };
        // Bindless mode packs textures into arrays; keep egui's system there.
        if render_app.world().resource::<EguiPipeline>().bindless.is_some() {
            return;
        }
        if render_app
            .remove_systems_in_set(Render, queue_bind_groups_system, ScheduleCleanupPolicy::RemoveSystemsOnly)
            .is_err()
        {
            return;
        }
        render_app
            .init_resource::<TextureBindGroupCache>()
            .add_systems(Render, queue_cached_bind_groups.in_set(RenderSystems::Queue));
    }
}

#[derive(Resource, Default)]
struct TextureBindGroupCache(ReuseCache<TextureKey, (TextureViewId, SamplerId), BindGroup>);

/// `EguiTextureId` is not `Copy`; this is the same identity.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum TextureKey {
    Managed(MainEntity, u64),
    User(u64),
}

impl TextureKey {
    fn of(id: &EguiTextureId) -> Self {
        match id {
            EguiTextureId::Managed(entity, texture) => Self::Managed(*entity, *texture),
            EguiTextureId::User(texture) => Self::User(*texture),
        }
    }

    fn id(self) -> EguiTextureId {
        match self {
            Self::Managed(entity, texture) => EguiTextureId::Managed(entity, texture),
            Self::User(texture) => EguiTextureId::User(texture),
        }
    }
}

/// `queue_bind_groups_system` (single-texture branch) with reuse.
fn queue_cached_bind_groups(
    mut commands: Commands,
    mut cache: ResMut<TextureBindGroupCache>,
    egui_textures: ExtractedEguiTextures,
    render_device: Res<RenderDevice>,
    gpu_images: Res<RenderAssets<GpuImage>>,
    pipeline_cache: Res<PipelineCache>,
    egui_pipeline: Res<EguiPipeline>,
) {
    let current: Vec<_> = egui_textures
        .handles()
        .filter_map(|(texture, handle_id)| Some((texture, gpu_images.get(handle_id)?)))
        .collect();
    let views: HashMap<TextureKey, &GpuImage> =
        current.iter().map(|(id, image)| (TextureKey::of(id), *image)).collect();
    let layout = pipeline_cache.get_bind_group_layout(&egui_pipeline.texture_bind_group_layout);
    let bind_groups = cache.0.refresh(
        current
            .iter()
            .map(|(texture, image)| (TextureKey::of(texture), (image.texture_view.id(), image.sampler.id()))),
        |texture| {
            let image = views[texture];
            render_device.create_bind_group(
                None,
                &layout,
                &[
                    BindGroupEntry {
                        binding: 0,
                        resource: BindingResource::TextureView(&image.texture_view),
                    },
                    BindGroupEntry {
                        binding: 1,
                        resource: BindingResource::Sampler(&image.sampler),
                    },
                ],
            )
        },
    );
    commands.insert_resource(EguiTextureBindGroups(
        bind_groups
            .into_iter()
            .map(|(texture, bind_group)| (texture.id(), (bind_group, None::<u32>)))
            .collect(),
    ));
}
