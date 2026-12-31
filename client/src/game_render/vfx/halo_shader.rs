//! Bevy `Material2d` pipeline for 3.0.8 skill-VFX alpha-halo removal.
//!
//! Only skill VFX quads in `vfx::spawn_active` use `VfxHaloMaterial`; actors,
//! monsters, terrain, scene objects, and UI stay completely untouched.

use bevy::asset::uuid_handle;
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::render::render_resource::AsBindGroup;
use bevy::shader::ShaderRef;
use bevy::sprite_render::{AlphaMode2d, Material2d, Material2dPlugin};
use xlqy_core::skill_presentation::{VfxHaloParams, DEFAULT_VFX_HALO_PRESET};

/// Embedded WGSL shader handle (zero external file-path dependency).
const VFX_HALO_SHADER_HANDLE: Handle<Shader> =
    uuid_handle!("5d2e1b4a-8c34-4f9a-9e12-3b7f40c8a308");

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone)]
pub(crate) struct VfxHaloMaterial {
    /// `[alpha_cut, inv_range, alpha_gamma, discard_epsilon]` (`std140` 16B aligned).
    #[uniform(0)]
    pub params: Vec4,
    #[texture(1)]
    #[sampler(2)]
    pub texture: Handle<Image>,
}

impl Material2d for VfxHaloMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(VFX_HALO_SHADER_HANDLE)
    }

    fn alpha_mode(&self) -> AlphaMode2d {
        AlphaMode2d::Blend
    }
}

/// Shared unit quad + cached per-image `VfxHaloMaterial` handles.
#[derive(Resource)]
pub(crate) struct VfxHaloShaderState {
    pub unit_quad: Handle<Mesh>,
    pub params: VfxHaloParams,
    materials: HashMap<AssetId<Image>, Handle<VfxHaloMaterial>>,
}

impl VfxHaloShaderState {
    pub(crate) fn is_active(&self) -> bool {
        self.params.is_active()
    }

    /// Return (or create) a cached `VfxHaloMaterial` for `texture`.
    pub(crate) fn material_for(
        &mut self,
        materials: &mut Assets<VfxHaloMaterial>,
        texture: Handle<Image>,
    ) -> Handle<VfxHaloMaterial> {
        let id = texture.id();
        if let Some(existing) = self.materials.get(&id) {
            return existing.clone();
        }
        let u = self.params.to_uniform_vec4();
        let handle = materials.add(VfxHaloMaterial {
            params: Vec4::from_array(u),
            texture,
        });
        // Keep cache bounded so long play sessions never accumulate stale handles.
        if self.materials.len() >= 1024 {
            self.materials.clear();
        }
        self.materials.insert(id, handle.clone());
        handle
    }

    /// Upsert one skill-VFX quad using `VfxHaloMaterial`. Returns `true` if drawn.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn try_upsert_quad(
        &mut self,
        materials: &mut Assets<VfxHaloMaterial>,
        commands: &mut Commands,
        registry: &mut crate::game_render::WorldVisualRegistry,
        key: &str,
        image: Handle<Image>,
        x: f32,
        y: f32,
        z: f32,
        width: f32,
        height: f32,
        anchor: bevy::sprite::Anchor,
    ) -> bool {
        if !self.is_active()
            || !xlqy_core::skill_presentation::VfxRenderLayer::SkillVfx.uses_vfx_halo_shader()
        {
            return false;
        }
        let [cx, cy] = xlqy_core::skill_presentation::vfx_quad_center(
            x,
            y,
            width,
            height,
            [anchor.0.x, anchor.0.y],
        );
        let material = self.material_for(materials, image);
        registry.upsert(
            commands,
            key.to_owned(),
            (
                Name::new(key.to_owned()),
                Mesh2d(self.unit_quad.clone()),
                bevy::sprite_render::MeshMaterial2d(material),
                Transform::from_xyz(cx, cy, z).with_scale(Vec3::new(width, height, 1.0)),
            ),
        );
        true
    }
}

pub(crate) struct VfxHaloShaderPlugin;

impl Plugin for VfxHaloShaderPlugin {
    fn build(&self, app: &mut App) {
        if let Some(mut shaders) = app.world_mut().get_resource_mut::<Assets<Shader>>() {
            let _ = shaders.insert(
                &VFX_HALO_SHADER_HANDLE,
                Shader::from_wgsl(include_str!("vfx_halo.wgsl"), "vfx_halo.wgsl"),
            );
        }
        app.add_plugins(Material2dPlugin::<VfxHaloMaterial>::default())
            .add_systems(Startup, setup_vfx_halo_shader);
    }
}

fn setup_vfx_halo_shader(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>) {
    let unit_quad = meshes.add(Rectangle::new(1.0, 1.0));
    commands.insert_resource(VfxHaloShaderState {
        unit_quad,
        params: DEFAULT_VFX_HALO_PRESET.params(),
        materials: HashMap::new(),
    });
}
