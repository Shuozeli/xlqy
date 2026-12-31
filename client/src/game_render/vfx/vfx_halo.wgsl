// XLQY 3.0.8 Skill-VFX Alpha-Halo Removal Shader (Desktop Native + WebGL2 WGSL).
//
// Strictly applied to skill VFX quads (never actors, terrain, scene objects,
// or UI). Eliminates legacy low-alpha dark fringe rings via parameterized
// soft-cut remap + power curve matching `vfx_halo_ab_highcut`:
//   Col 5: alpha_cut = 31/255, alpha_gamma = 1.6 (default)
//   Col 6: alpha_cut = 47/255, alpha_gamma = 1.8

#import bevy_sprite::mesh2d_vertex_output::VertexOutput

#ifdef SRGB_OUTPUT
#import bevy_render::color_operations::linear_to_srgb
#endif

struct VfxHaloUniform {
    // x: alpha_cut, y: inv_range (1 / (1 - alpha_cut)), z: alpha_gamma, w: discard_epsilon
    params: vec4<f32>,
};

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> mat: VfxHaloUniform;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var vfx_tex: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var vfx_sampler: sampler;

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let sample = textureSample(vfx_tex, vfx_sampler, mesh.uv);
    let alpha_cut = mat.params.x;
    let inv_range = mat.params.y;
    let alpha_gamma = mat.params.z;
    let discard_eps = mat.params.w;

    if sample.a <= alpha_cut {
        discard;
    }

    let remapped = clamp((sample.a - alpha_cut) * inv_range, 0.0, 1.0);
    let out_alpha = pow(remapped, alpha_gamma);
    if out_alpha <= discard_eps {
        discard;
    }

    var rgb = sample.rgb;
#ifdef SRGB_OUTPUT
    rgb = linear_to_srgb(rgb);
#endif
    return vec4<f32>(rgb, out_alpha);
}
