shader_type canvas_item;
render_mode unshaded, blend_premul_alpha;

// The light of a precious item: the desktop's `client/src/screen_ui/slot_aura`,
// number for number. It runs alike on every slot; only colour and brightness
// tell the grades apart. `SlotLight.gd` draws the quads.
// UV.x = u + 2 * width, UV.y = v + 2 * (height + 512 * look)

const float QUARTER = 1.5707963;
const float STREAM_SPEED = 0.52;
const float STREAM_TAIL = 0.44;
const float RAYS = 8.0;
const float SWEEP_SECS = 1.85;
const float SWEEP_SHARE = 0.42;

const int TREASURE = 1;
const int IMMORTAL = 2;
const int DIVINE = 3;
const int MYTHIC = 4;

/// From the middle of the slot, in its own pixels
varying vec2 at;
varying flat vec2 slot;
varying flat int look;

float scale_of(vec2 size) {
	return clamp(min(size.x, size.y) / 40.0, 0.7, 1.7);
}

void vertex() {
	float high = floor(UV.y / 2.0);
	float code = floor(high / 512.0);
	slot = vec2(floor(UV.x / 2.0), high - 512.0 * code);
	look = int(code + 0.5);
	vec2 uv = UV - 2.0 * vec2(slot.x, high);
	at = (uv - 0.5) * (slot + 14.0 * scale_of(slot));
}

void lay(inout vec4 acc, vec3 colour, float alpha) {
	float a = clamp(alpha, 0.0, 1.0);
	acc = vec4(mix(acc.rgb, colour, a), acc.a + (1.0 - acc.a) * a);
}

vec3 rgb(float r, float g, float b) {
	return vec3(r, g, b) / 255.0;
}

vec3 prism(float u) {
	vec3 stops[4] = {
		vec3(1.0, 0.8, 0.188), vec3(1.0, 0.376, 0.69), vec3(0.643, 0.424, 1.0), vec3(0.267, 0.91, 1.0)
	};
	float p = fract(u) * 4.0;
	int k = int(p) % 4;
	return mix(stops[k], stops[(k + 1) % 4], fract(p));
}

float box(vec2 p, vec2 reach, float r) {
	vec2 q = abs(p) - reach + r;
	return length(max(q, vec2(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

/// How far along the border the point next to `p` is, clockwise from the top left.
float along(vec2 p, vec2 reach, float r) {
	vec2 i = reach - r;
	float arc = QUARTER * r;
	float whole = 4.0 * (i.x + i.y + arc);
	vec2 over = abs(p) - i;
	float d;
	if (over.x > 0.0 && over.y > 0.0) {
		if (p.x > 0.0 && p.y < 0.0) {
			d = 2.0 * i.x + atan(over.x, over.y) * r;
		} else if (p.x > 0.0) {
			d = 2.0 * (i.x + i.y) + arc + atan(over.y, over.x) * r;
		} else if (p.y > 0.0) {
			d = 4.0 * i.x + 2.0 * i.y + 2.0 * arc + atan(over.x, over.y) * r;
		} else {
			d = 4.0 * (i.x + i.y) + 3.0 * arc + atan(over.y, over.x) * r;
		}
	} else if (reach.y - abs(p.y) < reach.x - abs(p.x)) {
		d = p.y < 0.0 ? p.x + i.x : 2.0 * (i.x + i.y + arc) + i.x - p.x;
	} else {
		d = p.x > 0.0
			? 2.0 * i.x + arc + p.y + i.y
			: 4.0 * i.x + 2.0 * i.y + 3.0 * arc + i.y - p.y;
	}
	return d / whole;
}

vec2 on_border(vec2 reach, float r, float u) {
	vec2 i = reach - r;
	float arc = QUARTER * r;
	float d = fract(u) * 4.0 * (i.x + i.y + arc);
	float turn = d >= 2.0 * (i.x + i.y + arc) ? -1.0 : 1.0;
	d = turn < 0.0 ? d - 2.0 * (i.x + i.y + arc) : d;
	vec2 p;
	if (d <= 2.0 * i.x) {
		p = vec2(d - i.x, -reach.y);
	} else if (d <= 2.0 * i.x + arc) {
		float a = (d - 2.0 * i.x) / r;
		p = vec2(i.x + sin(a) * r, -i.y - cos(a) * r);
	} else if (d <= 2.0 * (i.x + i.y) + arc) {
		p = vec2(reach.x, d - 2.0 * i.x - arc - i.y);
	} else {
		float a = (d - 2.0 * (i.x + i.y) - arc) / r;
		p = vec2(i.x + cos(a) * r, i.y + sin(a) * r);
	}
	return p * turn;
}

/// A line of `width` whose middle is `away`; `soft` is one pixel of the screen.
float line(float away, float width, float soft) {
	return clamp((width * 0.5 - abs(away)) / soft + 0.5, 0.0, 1.0);
}

float spike(vec2 p, float reach, float width, float soft) {
	float edge = 1.0 - abs(p.x) / reach - abs(p.y) / width;
	return clamp(edge * width / soft + 0.5, 0.0, 1.0) * step(abs(p.x), reach);
}

void star(inout vec4 acc, vec2 p, float reach, float s, float soft, vec3 halo, vec3 core, float a, float cross_share) {
	float far = length(p);
	if (far > reach + soft || a <= 0.02) {
		return;
	}
	lay(acc, halo, line(far, reach * 1.04, soft) * a * 0.34);
	lay(acc, core, line(far, reach * 0.56, soft) * a * 0.58);
	float w = max(reach * 0.115, 0.55 * s);
	lay(acc, core, max(spike(p, reach, w, soft), spike(p.yx, reach, w, soft)) * a * 0.96);
	vec2 d = vec2(p.x + p.y, p.x - p.y) * 0.7071;
	float dr = reach * cross_share;
	float dw = max(w * 0.78, 0.42 * s);
	lay(acc, halo, max(spike(d, dr, dw, soft), spike(d.yx, dr, dw, soft)) * a * 0.78);
	lay(acc, vec3(1.0), line(far, 2.0 * max(reach * 0.16, s), soft) * a);
}

vec4 behind(int grade, bool charmed, float s, float r, float soft, float t) {
	vec4 acc = vec4(0.0);
	float pulse = 0.82 + 0.18 * sin(t * 3.1);
	vec3 base = rgb(42.0, 138.0, 242.0);
	vec3 ray = rgb(130.0, 214.0, 255.0);
	float wash = 0.13 * pulse;
	float beam = 0.0;
	if (grade == IMMORTAL) {
		base = rgb(158.0, 72.0, 245.0);
		ray = rgb(224.0, 166.0, 255.0);
		wash = 0.19 * pulse;
		beam = 0.11 * pulse;
	} else if (grade == DIVINE) {
		base = rgb(238.0, 152.0, 18.0);
		ray = rgb(255.0, 224.0, 96.0);
		wash = 0.25 * pulse;
		beam = 0.16 * pulse;
	} else if (grade == MYTHIC) {
		base = prism(t * 0.48);
		ray = prism(t * 0.48 + 0.28);
		wash = 0.26 * pulse;
		beam = 0.17 * pulse;
	}
	vec2 reach = slot * 0.5 - 0.9 * s;
	float edge = box(at, reach, r);
	float in_slot = clamp(0.5 - edge / soft, 0.0, 1.0);
	lay(acc, base, wash * 0.62);
	float period = 4.0 * QUARTER / RAYS;
	float a = atan(at.y, at.x) - t * 0.62 + 0.5 * period;
	float nth = mod(floor(a / period), RAYS);
	float off = abs(mod(a, period) - 0.5 * period) * length(at);
	float half_ray = 4.0 * QUARTER / (RAYS * 4.4) * length(at);
	float ray_pulse = 0.72 + 0.28 * sin(t * 2.4 + nth * 1.3);
	lay(acc, ray, line(off, 2.0 * half_ray, soft) * beam * ray_pulse);
	vec2 forge = vec2(0.0, reach.y - 2.0 * reach.y * 0.22);
	lay(acc, ray, line(length(at - forge), 1.84 * min(reach.x, reach.y), soft) * wash * 0.52);
	lay(acc, ray, line(edge + 2.3 * s, 2.6 * s, soft) * wash * 0.72);
	if (charmed) {
		lay(acc, rgb(78.0, 236.0, 255.0), line(length(at - reach + 5.5 * s), 15.0 * s, soft) * 0.26 * pulse);
	}
	return acc * in_slot;
}

void sheen(inout vec4 acc, float x, float width, vec3 colour, float a, float soft) {
	lay(acc, colour, line(x, width, soft) * a);
}

vec4 before(int grade, bool charmed, bool rare, float s, float r, float soft, float t) {
	float pulse = 0.82 + 0.18 * sin(t * 3.2);
	vec2 reach = slot * 0.5 - 0.55 * s;
	vec2 inner = reach - 1.15 * s;
	bool high = grade >= DIVINE;

	vec3 warm = rgb(72.0, 180.0, 255.0);
	vec3 bright = rgb(216.0, 244.0, 255.0);
	vec3 rim = rgb(74.0, 174.0, 255.0);
	vec3 rim_light = rgb(198.0, 238.0, 255.0);
	float power = 0.52;
	float corner = 4.5;
	if (grade == IMMORTAL) {
		warm = rgb(184.0, 96.0, 255.0);
		bright = rgb(244.0, 214.0, 255.0);
		rim = rgb(178.0, 88.0, 255.0);
		rim_light = rgb(242.0, 208.0, 255.0);
		power = 0.8;
		corner = 5.5;
	} else if (grade == DIVINE) {
		warm = rgb(255.0, 174.0, 24.0);
		bright = rgb(255.0, 240.0, 152.0);
		rim = rgb(236.0, 152.0, 22.0);
		rim_light = rgb(255.0, 236.0, 134.0);
		power = rare ? 1.18 : 1.05;
		corner = 6.5;
	} else if (grade == MYTHIC) {
		warm = prism(t * 0.55 + 0.15);
		bright = rgb(255.0, 244.0, 198.0);
		rim = prism(t * 0.52);
		rim_light = rgb(255.0, 246.0, 200.0);
		power = 1.08;
		corner = 6.5;
	}

	// 1. The sheen that crosses the slot
	vec4 acc = vec4(0.0);
	float raw = fract(t / SWEEP_SECS) / SWEEP_SHARE;
	float passed = raw * raw * (3.0 - 2.0 * raw);
	bool sweeping = raw <= 1.0;
	if (sweeping) {
		float shown = min(raw * 4.2, 1.0) * min((1.0 - raw) * 4.2, 1.0) * power;
		float skew = inner.y * 1.12;
		float margin = inner.x * 1.1 + skew;
		float band = max(inner.x * 0.48, 7.5 * s);
		float middle = -inner.x - margin + passed * 2.0 * (inner.x + margin);
		float x = at.x - middle + skew * at.y / inner.y;
		sheen(acc, x, band * 2.05, warm, shown * 0.24, soft);
		sheen(acc, x, band * 1.1, bright, shown * 0.5, soft);
		sheen(acc, x, band * 0.36, rgb(255.0, 255.0, 248.0), shown * 0.84, soft);
		if (high) {
			x += band * 1.48;
			sheen(acc, x, band * 0.62, warm, shown * 0.22, soft);
			sheen(acc, x, band * 0.24, rgb(255.0, 253.0, 232.0), shown * 0.72, soft);
		}
		vec2 in_box = step(abs(at), inner);
		acc *= in_box.x * in_box.y;
	}

	// 2. The frame and its corners
	float edge = box(at, reach, r);
	if (grade >= IMMORTAL) {
		lay(acc, rim, line(edge + 0.55 * s, 2.4 * s, soft) * 0.34 * pulse);
	}
	float thick = (high ? 1.65 : 1.2) * s;
	lay(acc, rim, line(edge + 0.5 * thick, thick, soft) * 0.92 * pulse);
	if (high) {
		lay(acc, rim_light, line(edge + 1.175 * s, 0.75 * s, soft) * 0.65 * pulse);
	}
	vec2 q = reach - 0.5 * s - abs(at);
	float gilt = high ? 0.95 : 0.72 * pulse;
	float arm = corner * s;
	vec2 gold_arm = vec2(line(q.y, 2.1 * s, soft), line(q.x, 2.1 * s, soft)) * step(q, vec2(arm)) * step(vec2(-s), q);
	lay(acc, rim, max(gold_arm.x, gold_arm.y) * gilt * 0.92);
	vec2 light_arm = vec2(line(q.y, 1.05 * s, soft), line(q.x, 1.05 * s, soft)) * step(q, vec2(arm * 0.72)) * step(vec2(-s), q);
	lay(acc, rim_light, max(light_arm.x, light_arm.y) * gilt);
	if (grade == TREASURE) {
		return acc;
	}

	// 3. The two lights that run along the border
	float u = along(at, reach, r);
	for (int k = 0; k < 2; k++) {
		float nth = float(k);
		vec3 bloom = rgb(146.0, 52.0, 255.0);
		vec3 body = rgb(208.0, 124.0, 255.0);
		vec3 hot = rgb(250.0, 228.0, 255.0);
		if (grade == DIVINE) {
			bloom = mix(rgb(255.0, 112.0, 0.0), rgb(255.0, 138.0, 12.0), nth);
			body = mix(rgb(255.0, 206.0, 36.0), rgb(255.0, 222.0, 62.0), nth);
			hot = mix(rgb(255.0, 248.0, 186.0), rgb(255.0, 252.0, 210.0), nth);
		} else if (grade == MYTHIC) {
			bloom = prism(t * 0.55 + nth * 0.45);
			body = min(bloom + 0.294, vec3(1.0));
			hot = rgb(255.0, 252.0, 236.0);
		}
		float head = fract(t * STREAM_SPEED + nth * 0.5);
		float frac = fract(head - u) / STREAM_TAIL;
		if (frac < 1.0) {
			float fall = pow(1.0 - frac, 1.32);
			lay(acc, bloom, line(edge, (4.8 * fall + 0.7) * s, soft) * 0.36 * fall);
			lay(acc, body, line(edge, (2.65 * fall + 0.45) * s, soft) * 0.9 * fall);
			lay(acc, hot, line(edge, (1.4 * fall + 0.25) * s, soft) * 0.96 * fall);
			float white = 1.0 - frac / 0.38;
			if (white > 0.0) {
				lay(acc, rgb(255.0, 255.0, 252.0), line(edge, (0.95 * white + 0.2) * s, soft) * 0.98 * white);
			}
		}
		float reach_of = (high ? 6.8 : 4.8) * (rare ? 1.18 : 1.0) * s;
		star(acc, at - on_border(reach, r, head), reach_of, s, soft, bloom, hot, 0.98, 0.54);
	}

	// 4. The stars in the corners: top right, bottom left, top left, bottom right
	vec3 halo = grade == DIVINE ? rgb(255.0, 168.0, 24.0) : (grade == MYTHIC ? prism(t * 0.65) : rgb(188.0, 96.0, 255.0));
	vec3 core = grade == DIVINE ? rgb(255.0, 252.0, 212.0) : (grade == MYTHIC ? rgb(255.0, 254.0, 240.0) : rgb(248.0, 224.0, 255.0));
	for (int k = 0; k < (high ? 4 : 2); k++) {
		vec2 place = k == 0 ? vec2(1.0, -1.0) : (k == 1 ? vec2(-1.0, 1.0) : (k == 2 ? vec2(-1.0) : vec2(1.0)));
		float shine = pow(max(sin(t * 2.25 + float(k) * 1.57), 0.0), 2.2) * 0.85;
		if (sweeping && k == 2) {
			shine += max(1.0 - passed / 0.35, 0.0) * 0.9;
		} else if (sweeping && k == 3) {
			shine += max((passed - 0.65) / 0.35, 0.0) * 0.9;
		}
		shine = min(shine, 1.0);
		if (shine > 0.14) {
			float size = (high ? 6.2 : 4.4) * (0.45 + 0.65 * shine) * s;
			star(acc, at - place * reach, size, s, soft, halo, core, shine * 0.96, 0.48);
		}
	}
	if (charmed) {
		float beat = 0.55 + 0.45 * abs(sin(t * 4.4));
		star(acc, at - reach + 2.0 * s, 4.6 * s * beat, s, soft, rgb(48.0, 216.0, 255.0), rgb(220.0, 252.0, 255.0), 0.92 * beat, 0.42);
	}

	// 5. Sparks that rise inside
	if (high && box(at, inner, 0.0) < 0.0) {
		for (int k = 0; k < (grade == MYTHIC || rare ? 5 : 4); k++) {
			float nth = float(k);
			float p = fract(t * (0.68 + nth * 0.14) + nth * 0.23);
			vec2 spark = vec2(0.12 + fract(nth * 0.27) * 0.76, 0.92 - p * 0.86) * 2.0 - 1.0;
			float a = min(p * 4.5, 1.0) * pow(1.0 - p, 1.25) * 0.92;
			float size = (1.1 + (1.0 - p) * 1.15) * s;
			float far = length(at - spark * inner);
			lay(acc, rgb(255.0, 146.0, 16.0), line(far, size * 3.3, soft) * a * 0.38);
			lay(acc, grade == MYTHIC ? prism(t * 0.75 + nth * 0.25) : rgb(255.0, 224.0, 96.0), line(far, size * 1.5, soft) * a);
		}
	}
	return acc;
}

void fragment() {
	float s = scale_of(slot);
	float r = 2.5 * s;
	float soft = max(fwidth(at.x), 0.01);
	int grade = look & 7;
	bool charmed = (look & 8) != 0;
	vec4 light = (look & 32) != 0
		? before(grade, charmed, (look & 16) != 0, s, r, soft, TIME)
		: behind(grade, charmed, s, r, soft, TIME);
	COLOR = light * vec4(COLOR.rgb, 1.0) * COLOR.a;
}
