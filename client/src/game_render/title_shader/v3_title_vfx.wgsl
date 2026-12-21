// XLQY 3.0 60fps Procedural Calligraphy Title VFX Shader (WebGL2 + Desktop Native WGSL).
//
// Combines an exact Euclidean SDF calligraphy atlas with 5 mathematical Legend/Xianxia
// VFX schools:
//   mode 0 = 龙炎神火 (Inigo Quilez 2-stage Domain-Warped FBM Flames)
//   mode 1 = 九霄神雷 (Worley/Voronoi Thunder Cracks + Twin Harmonic Lightning Bolts)
//   mode 2 = 御剑仙轮 (Polar God-Rays + Dual Counter-Rotating Golden Mandala Rings)
//   mode 3 = 鸿蒙幻彩 (Inigo Quilez Cosine Iridescent Rainbow Nebula)
//   mode 4 = 冰魄寒霜 (Voronoi Frost Crystal Facets + Jade Mist)
// Plus true SDF gradient 3D metallic bevel normals, dark ink contrast cushion
// (zero letter wash-out!), crisp outer rim, exponential glow, and Gaussian sheen sweep.

#import bevy_sprite::mesh2d_vertex_output::VertexOutput

#ifdef SRGB_OUTPUT
#import bevy_render::color_operations::linear_to_srgb
#endif

struct V3TitleVfxUniform {
    // u0, v0, u_span, v_span into the 2x12 titles_sdf_atlas.png
    cell_uv: vec4<f32>,
    // x: time_secs, y: mode (0..4), z: tier (0..4), w: fx_intensity
    time_mode_tier_fx: vec4<f32>,
    // x: bevel_depth, y: sheen_speed, z: glow_strength, w: alpha_scale
    style_params: vec4<f32>,
};

@group(#{MATERIAL_BIND_GROUP}) @binding(0) var<uniform> mat: V3TitleVfxUniform;
@group(#{MATERIAL_BIND_GROUP}) @binding(1) var sdf_tex: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(2) var sdf_sampler: sampler;

fn hash21(p_in: vec2<f32>) -> f32 {
    var p = fract(p_in * vec2<f32>(123.34, 456.21));
    p += vec2<f32>(dot(p, p + vec2<f32>(45.32)));
    return fract(p.x * p.y);
}

fn vnoise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(hash21(i), hash21(i + vec2<f32>(1.0, 0.0)), u.x),
        mix(hash21(i + vec2<f32>(0.0, 1.0)), hash21(i + vec2<f32>(1.0, 1.0)), u.x),
        u.y,
    );
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.5;
    let rot = mat2x2<f32>(0.80, -0.60, 0.60, 0.80);
    for (var i = 0; i < 3; i = i + 1) {
        v += a * vnoise(p);
        p = rot * p * 2.02 + vec2<f32>(17.3, 31.7);
        a *= 0.5;
    }
    return v;
}

fn warped_fbm(p: vec2<f32>, t: f32) -> f32 {
    let q = vec2<f32>(
        fbm(p + vec2<f32>(0.0, t * 1.15)),
        fbm(p + vec2<f32>(5.2, 1.3 + t * 0.95)),
    );
    return fbm(p + 3.0 * q + vec2<f32>(1.7, t * 1.55));
}

fn voronoi_f1f2(x: vec2<f32>, t: f32) -> vec2<f32> {
    let n = floor(x);
    let f = fract(x);
    var f1 = 8.0;
    var f2 = 8.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let g = vec2<f32>(f32(i), f32(j));
            let o_raw = vec2<f32>(hash21(n + g), hash21(n + g + vec2<f32>(37.1, 17.3)));
            let o = vec2<f32>(0.5) + 0.40 * sin(vec2<f32>(t * 1.4) + 6.28318 * o_raw);
            let r = g + o - f;
            let d = dot(r, r);
            if d < f1 {
                f2 = f1;
                f1 = d;
            } else if d < f2 {
                f2 = d;
            }
        }
    }
    return vec2<f32>(sqrt(f1), sqrt(f2));
}

fn cosine_palette(t: f32, a: vec3<f32>, b: vec3<f32>, c: vec3<f32>, d: vec3<f32>) -> vec3<f32> {
    return a + b * cos(6.28318 * (c * t + d));
}

fn lightning_arc(p: vec2<f32>, t: f32, seed: f32) -> f32 {
    let step_t = floor(t * 14.0) * 1.37 + seed;
    let env = sin(clamp((p.x + 0.42) / 0.84, 0.0, 1.0) * 3.14159);
    var y = 0.0;
    var amp = 0.058;
    var freq = 6.2;
    for (var k = 0; k < 4; k = k + 1) {
        y += amp * sin(p.x * freq + sin(step_t * f32(k + 1) * 3.1) * 6.28318);
        freq *= 2.07;
        amp *= 0.52;
    }
    let dist = abs(p.y - y * env);
    let core = 0.0028 / (dist + 0.0024);
    let halo = 0.010 / (dist + 0.015);
    let mask = smoothstep(0.44, 0.34, abs(p.x));
    return (core + halo * 0.60) * mask * env;
}

fn sample_cell_sdf(local_uv: vec2<f32>) -> f32 {
    if local_uv.x < 0.0 || local_uv.x > 1.0 || local_uv.y < 0.0 || local_uv.y > 1.0 {
        return 0.0;
    }
    let atlas_uv = mat.cell_uv.xy + local_uv * mat.cell_uv.zw;
    return textureSampleLevel(sdf_tex, sdf_sampler, atlas_uv, 0.0).r;
}

@fragment
fn fragment(mesh: VertexOutput) -> @location(0) vec4<f32> {
    let t = mat.time_mode_tier_fx.x;
    let mode = i32(round(mat.time_mode_tier_fx.y));
    let tier = mat.time_mode_tier_fx.z;
    let fx_i = mat.time_mode_tier_fx.w;
    let bev_d = mat.style_params.x;
    let sh_spd = mat.style_params.y;
    let glow_s = mat.style_params.z;
    let alpha_scale = mat.style_params.w;

    // Quad UV (0..1, y=0 at top, y=1 at bottom in Bevy Rectangle).
    // Map inner text strip cleanly into the center of the larger VFX halo quad
    // so flames/lightning/rays breathe well beyond the text without clipping!
    let text_scale = vec2<f32>(0.76, 0.46);
    let tuv = (mesh.uv - (vec2<f32>(0.5) - text_scale * 0.5)) / text_scale;
    // Aspect-corrected local VFX coordinates centered on the title (y up = -tp.y)
    let tp = (mesh.uv - vec2<f32>(0.5)) * vec2<f32>(2.4, 1.0);
    let r = length(tp * vec2<f32>(0.58, 1.25));
    let ang = atan2(-tp.y, tp.x);

    // Soft elliptical fade to zero well before quad edges (ZERO hard box border!)
    let edge_fade = smoothstep(0.50, 0.36, abs(mesh.uv.x - 0.5))
                  * smoothstep(0.50, 0.32, abs(mesh.uv.y - 0.5));

    // === LAYER 1: MATHEMATICAL BACKGROUND AURA ===
    var aura_rgb = vec3<f32>(0.0);
    var aura_a = 0.0;

    if tier >= 1.0 {
        if mode == 0 {
            // 龙炎神火: Domain-warped rising FBM flames
            let fp = vec2<f32>(tp.x * 2.3, -tp.y * 2.8);
            let wf = warped_fbm(fp, t * 1.15);
            let env = exp(-tp.x * tp.x * 1.55)
                    * smoothstep(-0.48, 0.10, -tp.y)
                    * smoothstep(0.54, -0.14, -tp.y - wf * 0.32);
            let fv = clamp(env * (0.44 + wf * 1.35), 0.0, 1.0);
            var fc = mix(vec3<f32>(0.42, 0.02, 0.0), vec3<f32>(0.98, 0.30, 0.02), smoothstep(0.08, 0.48, fv));
            fc = mix(fc, vec3<f32>(1.0, 0.76, 0.18), smoothstep(0.48, 0.85, fv));
            aura_rgb = fc * (0.95 * fx_i);
            aura_a = fv * 0.82 * fx_i;
        } else if mode == 1 {
            // 九霄神雷: Tight Voronoi thunder halo + twin snapping harmonic bolts
            let vor = voronoi_f1f2(tp * 4.5 + vec2<f32>(t * 0.42, -t * 0.22), t * 2.0);
            let cracks = smoothstep(0.095, 0.0, vor.y - vor.x);
            let mask = exp(-r * 3.6) * smoothstep(1.0, 0.22, r);
            let b1 = lightning_arc(tp * 0.46 + vec2<f32>(0.0, 0.16), t, 1.1);
            let b2 = lightning_arc(tp * 0.46 - vec2<f32>(0.0, 0.16), t * 1.17, 4.7);
            let bolts = clamp(b1 + b2, 0.0, 1.5);
            aura_rgb = vec3<f32>(0.34, 0.68, 1.0) * cracks * mask * 1.35 * fx_i
                     + vec3<f32>(0.26, 0.12, 0.82) * exp(-r * 3.3) * 0.52 * fx_i
                     + mix(vec3<f32>(0.38, 0.72, 1.0), vec3<f32>(0.95, 0.99, 1.0), clamp(bolts, 0.0, 1.0)) * bolts * 0.80 * fx_i;
            aura_a = clamp((cracks * mask * 0.85 + exp(-r * 3.3) * 0.45 + bolts * 0.65) * fx_i, 0.0, 0.90);
        } else if mode == 2 {
            // 御剑仙轮: Polar god-rays + counter-rotating golden mandala rings
            let rays1 = pow(0.5 + 0.5 * sin(ang * 12.0 + t * 1.5), 3.4);
            let rays2 = pow(0.5 + 0.5 * cos(ang * 6.0 - t * 1.0), 2.8);
            let rays = (rays1 * 0.65 + rays2 * 0.45) * exp(-r * 2.15) * smoothstep(0.16, 0.40, r);
            let dr1 = (r - 0.52) / 0.024;
            let dr2 = (r - 0.39) / 0.016;
            let ring1 = exp(-(dr1 * dr1)) * (0.55 + 0.45 * sin(ang * 16.0 - t * 2.8));
            let ring2 = exp(-(dr2 * dr2)) * (0.60 + 0.40 * cos(ang * 8.0 + t * 2.0));
            let s = (rays * 0.58 + ring1 * 0.95 + ring2 * 0.68) * fx_i;
            aura_rgb = vec3<f32>(0.98, 0.78, 0.26) * s + vec3<f32>(0.16, 0.58, 0.60) * exp(-r * 2.9) * 0.25 * fx_i;
            aura_a = clamp(s * 0.82 + exp(-r * 2.9) * 0.26 * fx_i, 0.0, 0.88);
        } else if mode == 3 {
            // 鸿蒙幻彩: Cosine iridescent rainbow nebula + prismatic halo
            let wf = warped_fbm(tp * 2.3, t * 0.55);
            let irid = cosine_palette(wf * 0.75 + ang * 0.16 - t * 0.26, vec3<f32>(0.50), vec3<f32>(0.44), vec3<f32>(1.0), vec3<f32>(0.0, 0.33, 0.67));
            let cloud = exp(-r * 2.35) * (0.35 + 0.65 * wf);
            let dr_ir = (r - 0.48) / 0.025;
            let ring = exp(-(dr_ir * dr_ir));
            let m = (cloud * 0.78 + ring * 0.90) * fx_i;
            aura_rgb = irid * m;
            aura_a = clamp(m * 0.82, 0.0, 0.88);
        } else {
            // 冰魄寒霜: Voronoi frost crystals + jade-cyan mist
            let vor = voronoi_f1f2(tp * 4.8 + vec2<f32>(0.0, t * 0.18), t * 0.6);
            let facets = smoothstep(0.12, 0.0, vor.y - vor.x) * 0.65 + (1.0 - vor.x) * 0.22;
            let mist = fbm(tp * 2.8 + vec2<f32>(t * 0.38, -t * 0.22));
            let mask = exp(-r * 2.65);
            let m = mask * (0.45 + mist * 0.65) * fx_i;
            aura_rgb = mix(vec3<f32>(0.12, 0.52, 0.86), vec3<f32>(0.68, 0.94, 1.0), facets) * m;
            aura_a = clamp(m * 0.78, 0.0, 0.82);
        }
    }
    aura_rgb *= edge_fade;
    aura_a *= edge_fade;

    // === LAYER 2: RAZOR-CRISP SDF CALLIGRAPHY TEXT + DARK CONTRAST CUSHION ===
    let d = sample_cell_sdf(tuv);
    let cushion = smoothstep(0.06, 0.44, d) * 0.68;
    let d_sh = sample_cell_sdf(tuv - vec2<f32>(0.004, 0.024));
    let shadow_a = smoothstep(0.40, 0.52, d_sh) * 0.86;

    // True SDF gradient 3D metallic bevel normal
    let eps = vec2<f32>(1.5 / 512.0, 1.5 / 96.0);
    let gx = sample_cell_sdf(tuv + vec2<f32>(eps.x, 0.0)) - sample_cell_sdf(tuv - vec2<f32>(eps.x, 0.0));
    let gy = sample_cell_sdf(tuv + vec2<f32>(0.0, eps.y)) - sample_cell_sdf(tuv - vec2<f32>(0.0, eps.y));
    let nrm = normalize(vec3<f32>(-gx * 10.0 * bev_d, gy * 10.0 * bev_d, 0.55));
    let light_dir = normalize(vec3<f32>(sin(t * 0.75) * 0.42, 0.70, 0.78));
    let half_vec = normalize(light_dir + vec3<f32>(0.0, 0.0, 1.0));
    let ndotl = max(dot(nrm, light_dir), 0.0);
    let spec = pow(max(dot(nrm, half_vec), 0.0), 20.0);

    // Strictly true-width body (zero bloat!) + crisp outer dark rim + physical outer bloom
    let body = smoothstep(0.484, 0.516, d);
    let outline_mask = smoothstep(0.35, 0.385, d) * (1.0 - body);
    let glow = exp(-max(0.46 - d, 0.0) * (11.0 / max(0.3, glow_s))) * smoothstep(0.04, 0.36, d) * 0.76 * glow_s;

    // Vertical metallic color gradient per school (top bright -> bottom saturated)
    let v_grad = clamp(1.0 - (tuv.y - 0.14) / 0.72, 0.0, 1.0);
    var top_c = vec3<f32>(1.0, 0.97, 0.80);
    var mid_c = vec3<f32>(0.96, 0.76, 0.24);
    var bot_c = vec3<f32>(0.64, 0.36, 0.06);
    var out_c = vec3<f32>(0.12, 0.06, 0.02);
    var glow_c = vec3<f32>(1.0, 0.80, 0.26);

    if tier < 0.5 {
        top_c = vec3<f32>(0.97, 0.97, 0.94); mid_c = vec3<f32>(0.86, 0.84, 0.76); bot_c = vec3<f32>(0.56, 0.54, 0.48);
        out_c = vec3<f32>(0.05, 0.05, 0.07); glow_c = vec3<f32>(0.72, 0.76, 0.82);
    } else if mode == 0 {
        top_c = vec3<f32>(1.00, 0.96, 0.78); mid_c = vec3<f32>(1.00, 0.68, 0.16); bot_c = vec3<f32>(0.86, 0.22, 0.04);
        out_c = vec3<f32>(0.14, 0.03, 0.01); glow_c = vec3<f32>(1.00, 0.46, 0.08);
    } else if mode == 1 {
        top_c = vec3<f32>(0.96, 0.99, 1.00); mid_c = vec3<f32>(0.52, 0.84, 1.00); bot_c = vec3<f32>(0.24, 0.40, 0.95);
        out_c = vec3<f32>(0.04, 0.05, 0.16); glow_c = vec3<f32>(0.36, 0.72, 1.00);
    } else if mode == 3 {
        let ir = cosine_palette(tuv.x * 1.1 + v_grad * 0.35 - t * 0.28, vec3<f32>(0.62), vec3<f32>(0.36), vec3<f32>(1.0), vec3<f32>(0.0, 0.33, 0.67));
        top_c = mix(ir, vec3<f32>(1.0, 0.98, 0.92), 0.42); mid_c = ir; bot_c = ir * 0.62;
        out_c = vec3<f32>(0.10, 0.04, 0.16); glow_c = ir;
    } else if mode == 4 {
        top_c = vec3<f32>(0.96, 1.00, 1.00); mid_c = vec3<f32>(0.46, 0.90, 0.98); bot_c = vec3<f32>(0.14, 0.50, 0.84);
        out_c = vec3<f32>(0.03, 0.10, 0.20); glow_c = vec3<f32>(0.34, 0.86, 1.00);
    }

    var fill_c = mix(bot_c, mid_c, smoothstep(0.0, 0.52, v_grad));
    fill_c = mix(fill_c, top_c, smoothstep(0.48, 1.0, v_grad));
    fill_c = fill_c * (0.78 + 0.36 * ndotl) + vec3<f32>(1.0, 0.97, 0.88) * spec * (0.36 * bev_d);

    // Smooth Gaussian diagonal sheen sweep across letters
    let sweep_cycle = fract(t * 0.38 * sh_spd);
    let sweep_pos = -0.35 + sweep_cycle * 1.95;
    let sheen_d = ((tuv.x - 0.38 * tuv.y) - sweep_pos) / 0.055;
    let sheen = exp(-(sheen_d * sheen_d));
    fill_c += vec3<f32>(1.0, 0.98, 0.90) * sheen * 0.42 * step(0.01, sh_spd);

    // Porter-Duff over-composition in sRGB-designed space
    var col = aura_rgb;
    var alpha = aura_a;

    // Dark ink cushion beneath text separates glyphs cleanly from bright map tiles & aura
    let cush_a = cushion * 0.62;
    col = mix(col, vec3<f32>(0.02, 0.03, 0.05), cush_a);
    alpha = max(alpha, cush_a);

    // Drop shadow
    col = mix(col, vec3<f32>(0.01, 0.01, 0.02), shadow_a * 0.82);
    alpha = max(alpha, shadow_a * 0.72);

    // Outer SDF glow
    let ga = glow * (1.0 - body) * 0.75;
    col += glow_c * ga;
    alpha = max(alpha, ga * 0.85);

    // Crisp dark ink outline strictly outside strokes
    col = mix(col, out_c, outline_mask * 0.98);
    alpha = max(alpha, outline_mask * 0.98);

    // Razor-sharp calligraphic metallic letter face
    col = mix(col, fill_c, body);
    alpha = max(alpha, body);

    alpha = clamp(alpha * alpha_scale, 0.0, 1.0);
    if alpha < 0.008 {
        discard;
    }

    // Convert sRGB-authored palette cleanly for Bevy's compositing space
    var linear_rgb = pow(clamp(col, vec3<f32>(0.0), vec3<f32>(1.5)), vec3<f32>(2.2));
#ifdef SRGB_OUTPUT
    linear_rgb = linear_to_srgb(linear_rgb);
#endif
    return vec4<f32>(linear_rgb, alpha);
}
