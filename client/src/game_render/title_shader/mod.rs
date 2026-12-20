//! Bevy 0.19 GPU `Material2d` WGSL shader layer for live world-space overhead
//! Calligraphy Art-Text Titles (60fps on both Desktop Native & WebGL2 WASM).
//!
//! Reads `WorldVisualRegistry.overhead_titles` each frame and maintains one
//! pooled quad + `V3TitleVfxMaterial` per titled actor at `z = 112.0` (cleanly
//! above actors/names/hurt-numbers and cleanly below egui HUD & windows).

use std::collections::{HashMap, HashSet};

use bevy::asset::{uuid_handle, RenderAssetUsages};
use bevy::image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, Extent3d, TextureDimension, TextureFormat};
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin, MeshMaterial2d};

use crate::game_render::WorldVisualRegistry;
use crate::screen_ui::title_vfx::art_atlas::{
    shader_mode_for_title, title_atlas_cell_uv, TITLES_SDF_PNG,
};
use crate::screen_ui::title_vfx::classify_motif;

/// Embedded handle for `v3_title_vfx.wgsl` (zero external asset path dependency).
const TITLE_VFX_SHADER_HANDLE: Handle<Shader> =
    uuid_handle!("9f6e448e-3c9c-49e2-938b-1d7e2517d301");

/// Overhead GPU title quad depth: cleanly above names/HP bars/hurt numbers,
/// cleanly below egui HUD/windows/world map.
const WORLD_TITLE_Z: f32 = 112.0;

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub struct V3TitleVfxMaterial {
    /// `u0, v0, u_span, v_span` into `titles_sdf_atlas.png` (`std140` 16B aligned).
    #[uniform(0)]
    pub cell_uv: Vec4,
    /// `time_secs, mode (0..4), tier (0..4), fx_intensity`.
    #[uniform(0)]
    pub time_mode_tier_fx: Vec4,
    /// `bevel_depth, sheen_speed, glow_strength, alpha_scale`.
    #[uniform(0)]
    pub style_params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub sdf_atlas: Handle<Image>,
}

impl Material2d for V3TitleVfxMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(TITLE_VFX_SHADER_HANDLE)
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Shared unit quad mesh + embedded SDF atlas texture + pooled actor entities.
#[derive(Resource)]
struct TitleShaderPool {
    unit_quad: Handle<Mesh>,
    sdf_atlas: Handle<Image>,
    actors: HashMap<String, (Entity, Handle<V3TitleVfxMaterial>)>,
}

/// Marker resource signaling `screen_ui::title_vfx::world_layer` that live Bevy
/// GPU `Material2d` quads are rendering baked overhead titles (so egui avoids
/// double-drawing the text while still running ground auras, bursts & traces).
#[derive(Resource, Default)]
pub struct V3GpuTitleLayerActive(pub bool);

pub struct TitleShaderPlugin;

impl Plugin for TitleShaderPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(
                &TITLE_VFX_SHADER_HANDLE,
                Shader::from_wgsl(include_str!("v3_title_vfx.wgsl"), "v3_title_vfx.wgsl"),
            );
        }
        app.add_plugins(Material2dPlugin::<V3TitleVfxMaterial>::default())
            .init_resource::<V3GpuTitleLayerActive>()
            .add_systems(Startup, setup_title_shader_pool)
            .add_systems(
                Update,
                sync_gpu_overhead_titles.after(crate::game_render::WorldFrameSet::Projection),
            );
    }
}

fn setup_title_shader_pool(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut images: ResMut<Assets<Image>>,
    mut gpu_active: ResMut<V3GpuTitleLayerActive>,
) {
    let decoded = match image::load_from_memory_with_format(TITLES_SDF_PNG, image::ImageFormat::Png)
    {
        Ok(img) => img.to_rgba8(),
        Err(err) => {
            bevy::log::error!(error = %err, "Failed to decode embedded titles_sdf_atlas.png");
            return;
        }
    };
    let (w, h) = decoded.dimensions();
    let mut image = Image::new(
        Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        decoded.into_raw(),
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::ClampToEdge,
        address_mode_v: ImageAddressMode::ClampToEdge,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        ..default()
    });
    let sdf_atlas = images.add(image);
    let unit_quad = meshes.add(Rectangle::new(1.0, 1.0));
    commands.insert_resource(TitleShaderPool {
        unit_quad,
        sdf_atlas,
        actors: HashMap::new(),
    });
    gpu_active.0 = true;
}

fn sync_gpu_overhead_titles(
    mut commands: Commands,
    pool: Option<ResMut<TitleShaderPool>>,
    registry: Res<WorldVisualRegistry>,
    windows: Query<&Window>,
    walker: Res<crate::Walker>,
    timeline: Res<crate::clock::RenderTimeline>,
    mut materials: ResMut<Assets<V3TitleVfxMaterial>>,
    mut transforms: Query<(&mut Transform, &mut Visibility)>,
) {
    let Some(mut pool) = pool else {
        return;
    };
    let Ok(win) = windows.single() else {
        return;
    };
    let plane_scale = crate::game_ui::root::logical_scale(win.width(), win.height());
    let scale = walker.view.world_scale(plane_scale);
    let now = timeline.now_seconds() as f32;

    let mut live_keys = HashSet::with_capacity(registry.overhead_titles.len());
    for (idx, anchor) in registry.overhead_titles.iter().enumerate() {
        let Some(uv) = title_atlas_cell_uv(&anchor.title) else {
            continue;
        };
        live_keys.insert(anchor.actor_id.clone());

        let motif = classify_motif(&anchor.title, anchor.tier);
        let mode = shader_mode_for_title(&anchor.title, motif, anchor.tier) as f32;
        let tier_f = f32::from(anchor.tier);
        let fx_intensity = match anchor.tier {
            0 => 0.25,
            1 => 0.55,
            2 => 0.78,
            3 => 0.95,
            _ => 1.12,
        };
        let sheen_speed = if anchor.tier >= 2 { 1.0 } else { 0.0 };
        let glow_strength = match anchor.tier {
            0 => 0.45,
            1 => 0.65,
            2 => 0.85,
            3 => 1.0,
            _ => 1.15,
        };

        // Gentle ethereal levitation bobbing in world space
        let bob = match anchor.tier {
            4.. => (now * 2.4 + idx as f32).sin() * 1.6,
            3 => (now * 2.0 + idx as f32).sin() * 1.1,
            2 => (now * 1.7 + idx as f32).sin() * 0.65,
            _ => 0.0,
        };
        // Quad size includes generous breathing margin around the inner 0.76x0.46 text strip
        let quad_w = match anchor.tier {
            0 => 142.0,
            1 => 152.0,
            2 => 164.0,
            3 => 176.0,
            _ => 190.0,
        } * scale;
        let quad_h = quad_w * 0.34;
        let screen_x = (anchor.head_logical[0] - 400.0) * scale;
        let screen_y = -(anchor.head_logical[1] + bob - 300.0) * scale;
        let z = WORLD_TITLE_Z + (idx as f32) * 0.01;

        if let Some((entity, mat_handle)) = pool.actors.get(&anchor.actor_id).cloned() {
            if let Some(mut m) = materials.get_mut(&mat_handle) {
                m.cell_uv = Vec4::from_array(uv);
                m.time_mode_tier_fx = Vec4::new(now, mode, tier_f, fx_intensity);
                m.style_params = Vec4::new(1.0, sheen_speed, glow_strength, 1.0);
            }
            if let Ok((mut tf, mut vis)) = transforms.get_mut(entity) {
                tf.translation = Vec3::new(screen_x, screen_y, z);
                tf.scale = Vec3::new(quad_w, quad_h, 1.0);
                *vis = Visibility::Visible;
            }
        } else {
            let mat_handle = materials.add(V3TitleVfxMaterial {
                cell_uv: Vec4::from_array(uv),
                time_mode_tier_fx: Vec4::new(now, mode, tier_f, fx_intensity),
                style_params: Vec4::new(1.0, sheen_speed, glow_strength, 1.0),
                sdf_atlas: pool.sdf_atlas.clone(),
            });
            let entity = commands
                .spawn((
                    Name::new(format!("v3.gpu_title.{}", anchor.actor_id)),
                    Mesh2d(pool.unit_quad.clone()),
                    MeshMaterial2d(mat_handle.clone()),
                    Transform::from_xyz(screen_x, screen_y, z)
                        .with_scale(Vec3::new(quad_w, quad_h, 1.0)),
                    Visibility::Visible,
                ))
                .id();
            pool.actors.insert(anchor.actor_id.clone(), (entity, mat_handle));
        }
    }

    // Despawn titles for actors no longer visible or unequipped
    let stale: Vec<String> = pool
        .actors
        .keys()
        .filter(|k| !live_keys.contains(*k))
        .cloned()
        .collect();
    for key in stale {
        if let Some((entity, _)) = pool.actors.remove(&key) {
            commands.entity(entity).despawn();
        }
    }
}
