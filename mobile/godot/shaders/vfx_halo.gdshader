shader_type canvas_item;
render_mode unshaded;

// XLQY 3.0.8 Skill-VFX Alpha-Halo Removal Shader (Godot 4 Mobile).
//
// Exact parity with `client/src/game_render/vfx/vfx_halo.wgsl` and
// `xlqy_core::skill_presentation::vfx_halo`:
//   Col 5 (default): alpha_cut = 31.0 / 255.0 (0.12156863), alpha_gamma = 1.6
//   Col 6:           alpha_cut = 47.0 / 255.0 (0.18431373), alpha_gamma = 1.8
//
// Strictly for skill VFX quads — never bind to actors, terrain, or UI.

uniform float alpha_cut : hint_range(0.0, 0.5) = 0.12156863;
uniform float alpha_gamma : hint_range(0.5, 4.0) = 1.6;

varying vec4 v_modulate;

void vertex() {
	v_modulate = COLOR;
}

void fragment() {
	vec4 sample_col = texture(TEXTURE, UV);
	if (sample_col.a <= alpha_cut) {
		discard;
	}
	float inv_range = 1.0 / max(1.0 - alpha_cut, 0.0001);
	float remapped = clamp((sample_col.a - alpha_cut) * inv_range, 0.0, 1.0);
	float out_alpha = pow(remapped, alpha_gamma);
	if (out_alpha <= 0.001) {
		discard;
	}
	COLOR = vec4(sample_col.rgb, out_alpha) * v_modulate;
}
