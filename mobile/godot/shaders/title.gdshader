shader_type canvas_item;
render_mode unshaded;

// The lettering of a title with the light around it: the desktop's
// `client/src/game_render/title_shader/v3_title_vfx.wgsl`, number for number.
// `title_view.rs` draws the quads. TEXTURE tells how far a letter is away.

// 1.5 pixels of a cell of the picture
const vec2 EPS = vec2(1.5 / 512.0, 1.5 / 96.0);
const vec2 CELLS = vec2(2.0, 12.0);

/// mode / 8, tier / 8, strength of the effect / 2, strength of the glow / 2
varying flat vec4 look;

void vertex() {
	look = COLOR;
}

// `smoothstep` is only defined for a rising edge.
float ramp(float from, float to, float x) {
	float k = clamp((x - from) / (to - from), 0.0, 1.0);
	return k * k * (3.0 - 2.0 * k);
}

float hash21(vec2 at) {
	vec2 p = fract(at * vec2(123.34, 456.21));
	p += vec2(dot(p, p + vec2(45.32)));
	return fract(p.x * p.y);
}

float vnoise(vec2 p) {
	vec2 i = floor(p);
	vec2 f = fract(p);
	vec2 u = f * f * (3.0 - 2.0 * f);
	return mix(
		mix(hash21(i), hash21(i + vec2(1.0, 0.0)), u.x),
		mix(hash21(i + vec2(0.0, 1.0)), hash21(i + vec2(1.0, 1.0)), u.x),
		u.y
	);
}

float fbm(vec2 at) {
	vec2 p = at;
	float v = 0.0;
	float a = 0.5;
	mat2 rot = mat2(vec2(0.80, -0.60), vec2(0.60, 0.80));
	for (int i = 0; i < 3; i++) {
		v += a * vnoise(p);
		p = rot * p * 2.02 + vec2(17.3, 31.7);
		a *= 0.5;
	}
	return v;
}

float warped_fbm(vec2 p, float t) {
	vec2 q = vec2(fbm(p + vec2(0.0, t * 1.15)), fbm(p + vec2(5.2, 1.3 + t * 0.95)));
	return fbm(p + 3.0 * q + vec2(1.7, t * 1.55));
}

vec2 voronoi_f1f2(vec2 x, float t) {
	vec2 n = floor(x);
	vec2 f = fract(x);
	float f1 = 8.0;
	float f2 = 8.0;
	for (int j = -1; j <= 1; j++) {
		for (int i = -1; i <= 1; i++) {
			vec2 g = vec2(float(i), float(j));
			vec2 o_raw = vec2(hash21(n + g), hash21(n + g + vec2(37.1, 17.3)));
			vec2 o = vec2(0.5) + 0.40 * sin(vec2(t * 1.4) + 6.28318 * o_raw);
			vec2 r = g + o - f;
			float d = dot(r, r);
			if (d < f1) {
				f2 = f1;
				f1 = d;
			} else if (d < f2) {
				f2 = d;
			}
		}
	}
	return vec2(sqrt(f1), sqrt(f2));
}

vec3 rainbow(float t, float middle, float range) {
	return vec3(middle) + range * cos(6.28318 * (vec3(t) + vec3(0.0, 0.33, 0.67)));
}

float bell(float x) {
	return exp(-x * x);
}

float lightning_arc(vec2 p, float t, float seed) {
	float step_t = floor(t * 14.0) * 1.37 + seed;
	float env = sin(clamp((p.x + 0.42) / 0.84, 0.0, 1.0) * 3.14159);
	float y = 0.0;
	float amp = 0.058;
	float freq = 6.2;
	for (int k = 0; k < 4; k++) {
		y += amp * sin(p.x * freq + sin(step_t * float(k + 1) * 3.1) * 6.28318);
		freq *= 2.07;
		amp *= 0.52;
	}
	float away = abs(p.y - y * env);
	float core = 0.0028 / (away + 0.0024);
	float halo = 0.010 / (away + 0.015);
	return (core + halo * 0.60) * ramp(0.44, 0.34, abs(p.x)) * env;
}

// The light behind the letters; `a` is how much it covers.
vec4 aura(int mode, vec2 tp, float t, float fx) {
	float r = length(tp * vec2(0.58, 1.25));
	float ang = atan(-tp.y, tp.x);
	if (mode == 0) {
		// 龙炎神火: rising flames
		float wf = warped_fbm(vec2(tp.x * 2.3, -tp.y * 2.8), t * 1.15);
		float env = exp(-tp.x * tp.x * 1.55)
				* ramp(-0.48, 0.10, -tp.y)
				* ramp(0.54, -0.14, -tp.y - wf * 0.32);
		float fv = clamp(env * (0.44 + wf * 1.35), 0.0, 1.0);
		vec3 fc = mix(vec3(0.42, 0.02, 0.0), vec3(0.98, 0.30, 0.02), ramp(0.08, 0.48, fv));
		fc = mix(fc, vec3(1.0, 0.76, 0.18), ramp(0.48, 0.85, fv));
		return vec4(fc * (0.95 * fx), fv * 0.82 * fx);
	}
	if (mode == 1) {
		// 九霄神雷: cracks of light and two bolts
		vec2 vor = voronoi_f1f2(tp * 4.5 + vec2(t * 0.42, -t * 0.22), t * 2.0);
		float cracks = ramp(0.095, 0.0, vor.y - vor.x);
		float mask = exp(-r * 3.6) * ramp(1.0, 0.22, r);
		float b1 = lightning_arc(tp * 0.46 + vec2(0.0, 0.16), t, 1.1);
		float b2 = lightning_arc(tp * 0.46 - vec2(0.0, 0.16), t * 1.17, 4.7);
		float bolts = clamp(b1 + b2, 0.0, 1.5);
		vec3 bolt_c = mix(vec3(0.38, 0.72, 1.0), vec3(0.95, 0.99, 1.0), clamp(bolts, 0.0, 1.0));
		vec3 rgb = vec3(0.34, 0.68, 1.0) * cracks * mask * 1.35 * fx
				+ vec3(0.26, 0.12, 0.82) * exp(-r * 3.3) * 0.52 * fx
				+ bolt_c * bolts * 0.80 * fx;
		float a = (cracks * mask * 0.85 + exp(-r * 3.3) * 0.45 + bolts * 0.65) * fx;
		return vec4(rgb, clamp(a, 0.0, 0.90));
	}
	if (mode == 2) {
		// 御剑仙轮: rays and two golden rings turning against each other
		float rays1 = pow(0.5 + 0.5 * sin(ang * 12.0 + t * 1.5), 3.4);
		float rays2 = pow(0.5 + 0.5 * cos(ang * 6.0 - t * 1.0), 2.8);
		float rays = (rays1 * 0.65 + rays2 * 0.45) * exp(-r * 2.15) * ramp(0.16, 0.40, r);
		float ring1 = bell((r - 0.52) / 0.024) * (0.55 + 0.45 * sin(ang * 16.0 - t * 2.8));
		float ring2 = bell((r - 0.39) / 0.016) * (0.60 + 0.40 * cos(ang * 8.0 + t * 2.0));
		float s = (rays * 0.58 + ring1 * 0.95 + ring2 * 0.68) * fx;
		vec3 rgb = vec3(0.98, 0.78, 0.26) * s + vec3(0.16, 0.58, 0.60) * exp(-r * 2.9) * 0.25 * fx;
		return vec4(rgb, clamp(s * 0.82 + exp(-r * 2.9) * 0.26 * fx, 0.0, 0.88));
	}
	if (mode == 3) {
		// 鸿蒙幻彩: a rainbow cloud with a ring
		float wf = warped_fbm(tp * 2.3, t * 0.55);
		vec3 irid = rainbow(wf * 0.75 + ang * 0.16 - t * 0.26, 0.50, 0.44);
		float cloud = exp(-r * 2.35) * (0.35 + 0.65 * wf);
		float m = (cloud * 0.78 + bell((r - 0.48) / 0.025) * 0.90) * fx;
		return vec4(irid * m, clamp(m * 0.82, 0.0, 0.88));
	}
	// 冰魄寒霜: frost crystals in mist
	vec2 vor = voronoi_f1f2(tp * 4.8 + vec2(0.0, t * 0.18), t * 0.6);
	float facets = ramp(0.12, 0.0, vor.y - vor.x) * 0.65 + (1.0 - vor.x) * 0.22;
	float mist = fbm(tp * 2.8 + vec2(t * 0.38, -t * 0.22));
	float m = exp(-r * 2.65) * (0.45 + mist * 0.65) * fx;
	vec3 frost = mix(vec3(0.12, 0.52, 0.86), vec3(0.68, 0.94, 1.0), facets);
	return vec4(frost * m, clamp(m * 0.78, 0.0, 0.82));
}

float inside(vec2 at) {
	vec2 k = step(vec2(0.0), at) * step(at, vec2(1.0));
	return k.x * k.y;
}

// How near a letter is, 0.5 on its edge. TEXTURE cannot be handed to a function.
#define NEAR(at) (textureLod(TEXTURE, (cell + clamp(at, vec2(0.0), vec2(1.0))) / CELLS, 0.0).r * inside(at))

void fragment() {
	float t = TIME;
	int mode = int(round(look.x * 8.0));
	float tier = round(look.y * 8.0);
	float fx = look.z * 2.0;
	float glow_s = look.w * 2.0;

	float index = floor(UV.x / 4.0);
	vec2 cell = vec2(mod(index, 2.0), floor(index / 2.0));
	vec2 uv = vec2(UV.x - index * 4.0 - 1.0, UV.y);

	// The letters take the middle of the quad, the light all of it.
	vec2 text_scale = vec2(0.76, 0.46);
	vec2 tuv = (uv - (vec2(0.5) - text_scale * 0.5)) / text_scale;
	vec2 tp = (uv - vec2(0.5)) * vec2(2.4, 1.0);

	vec4 light = tier >= 1.0 ? aura(mode, tp, t, fx) : vec4(0.0);
	// Nothing is left at the edges, so the quad does not show.
	light *= ramp(0.50, 0.36, abs(uv.x - 0.5)) * ramp(0.50, 0.32, abs(uv.y - 0.5));

	float d = NEAR(tuv);
	float cushion = ramp(0.06, 0.44, d) * 0.68;
	float shadow = ramp(0.40, 0.52, NEAR(tuv - vec2(0.004, 0.024))) * 0.86;

	// The letters are raised metal, lit from a light that sways.
	float gx = NEAR(tuv + vec2(EPS.x, 0.0)) - NEAR(tuv - vec2(EPS.x, 0.0));
	float gy = NEAR(tuv + vec2(0.0, EPS.y)) - NEAR(tuv - vec2(0.0, EPS.y));
	vec3 nrm = normalize(vec3(-gx * 10.0, gy * 10.0, 0.55));
	vec3 light_dir = normalize(vec3(sin(t * 0.75) * 0.42, 0.70, 0.78));
	vec3 half_vec = normalize(light_dir + vec3(0.0, 0.0, 1.0));
	float ndotl = max(dot(nrm, light_dir), 0.0);
	float spec = pow(max(dot(nrm, half_vec), 0.0), 20.0);

	float body = ramp(0.484, 0.516, d);
	float outline = ramp(0.35, 0.385, d) * (1.0 - body);
	float glow = exp(-max(0.46 - d, 0.0) * (11.0 / max(0.3, glow_s))) * ramp(0.04, 0.36, d) * 0.76 * glow_s;

	// Bright above, deep below.
	float v_grad = clamp(1.0 - (tuv.y - 0.14) / 0.72, 0.0, 1.0);
	vec3 top_c = vec3(1.0, 0.97, 0.80);
	vec3 mid_c = vec3(0.96, 0.76, 0.24);
	vec3 bot_c = vec3(0.64, 0.36, 0.06);
	vec3 out_c = vec3(0.12, 0.06, 0.02);
	vec3 glow_c = vec3(1.0, 0.80, 0.26);
	if (tier < 0.5) {
		top_c = vec3(0.97, 0.97, 0.94);
		mid_c = vec3(0.86, 0.84, 0.76);
		bot_c = vec3(0.56, 0.54, 0.48);
		out_c = vec3(0.05, 0.05, 0.07);
		glow_c = vec3(0.72, 0.76, 0.82);
	} else if (mode == 0) {
		top_c = vec3(1.00, 0.96, 0.78);
		mid_c = vec3(1.00, 0.68, 0.16);
		bot_c = vec3(0.86, 0.22, 0.04);
		out_c = vec3(0.14, 0.03, 0.01);
		glow_c = vec3(1.00, 0.46, 0.08);
	} else if (mode == 1) {
		top_c = vec3(0.96, 0.99, 1.00);
		mid_c = vec3(0.52, 0.84, 1.00);
		bot_c = vec3(0.24, 0.40, 0.95);
		out_c = vec3(0.04, 0.05, 0.16);
		glow_c = vec3(0.36, 0.72, 1.00);
	} else if (mode == 3) {
		vec3 ir = rainbow(tuv.x * 1.1 + v_grad * 0.35 - t * 0.28, 0.62, 0.36);
		top_c = mix(ir, vec3(1.0, 0.98, 0.92), 0.42);
		mid_c = ir;
		bot_c = ir * 0.62;
		out_c = vec3(0.10, 0.04, 0.16);
		glow_c = ir;
	} else if (mode == 4) {
		top_c = vec3(0.96, 1.00, 1.00);
		mid_c = vec3(0.46, 0.90, 0.98);
		bot_c = vec3(0.14, 0.50, 0.84);
		out_c = vec3(0.03, 0.10, 0.20);
		glow_c = vec3(0.34, 0.86, 1.00);
	}

	vec3 fill_c = mix(bot_c, mid_c, ramp(0.0, 0.52, v_grad));
	fill_c = mix(fill_c, top_c, ramp(0.48, 1.0, v_grad));
	fill_c = fill_c * (0.78 + 0.36 * ndotl) + vec3(1.0, 0.97, 0.88) * spec * 0.36;
	if (tier >= 2.0) {
		// A strip of light runs over the letters.
		float sweep = -0.35 + fract(t * 0.38) * 1.95;
		fill_c += vec3(1.0, 0.98, 0.90) * bell((tuv.x - 0.38 * tuv.y - sweep) / 0.055) * 0.42;
	}

	// From the back to the front: light, dark cushion, shadow, glow, rim, letters.
	vec3 col = light.rgb;
	float alpha = light.a;
	float cush_a = cushion * 0.62;
	col = mix(col, vec3(0.02, 0.03, 0.05), cush_a);
	alpha = max(alpha, cush_a);
	col = mix(col, vec3(0.01, 0.01, 0.02), shadow * 0.82);
	alpha = max(alpha, shadow * 0.72);
	float ga = glow * (1.0 - body) * 0.75;
	col += glow_c * ga;
	alpha = max(alpha, ga * 0.85);
	col = mix(col, out_c, outline * 0.98);
	alpha = max(alpha, outline * 0.98);
	col = mix(col, fill_c, body);
	alpha = max(alpha, body);
	COLOR = vec4(clamp(col, vec3(0.0), vec3(1.0)), clamp(alpha, 0.0, 1.0));
}
