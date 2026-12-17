class_name Glyph
## Line icons for the round HUD keys, drawn in code so that they stay sharp at
## every size. `r` is half the icon's height; unknown names draw nothing.

static func draw(ci: CanvasItem, what: String, c: Vector2, r: float, col: Color) -> void:
	var w := maxf(1.6, r * 0.15)
	var at := func(x: float, y: float) -> Vector2: return c + Vector2(x, y) * r
	var line := func(pts: Array) -> void:
		var out := PackedVector2Array()
		for p in pts:
			out.append(c + (p as Vector2) * r)
		ci.draw_polyline(out, col, w, true)
	var fill := func(pts: Array) -> void:
		var out := PackedVector2Array()
		for p in pts:
			out.append(c + (p as Vector2) * r)
		ci.draw_colored_polygon(out, col)
	var ring := func(x: float, y: float, radius: float, from: float = 0.0, to: float = TAU) -> void:
		ci.draw_arc(c + Vector2(x, y) * r, radius * r, from, to, 28, col, w, true)
	var dot := func(x: float, y: float, radius: float) -> void:
		ci.draw_circle(c + Vector2(x, y) * r, radius * r, col)
	match what:
		"bag":
			line.call([Vector2(-0.7, -0.3), Vector2(0.7, -0.3), Vector2(0.85, 0.9), Vector2(-0.85, 0.9), Vector2(-0.7, -0.3)])
			ring.call(0.0, -0.3, 0.45, PI, TAU)
			line.call([Vector2(-0.35, 0.15), Vector2(0.35, 0.15), Vector2(0.35, 0.5), Vector2(-0.35, 0.5), Vector2(-0.35, 0.15)])
		"clover":
			for k in range(4):
				var d := Vector2.UP.rotated(PI * 0.5 * k)
				var s := d.rotated(PI * 0.5)
				fill.call([d * 0.14, d * 0.5 + s * 0.4, d * 0.98, d * 0.5 - s * 0.4])
		"swords":
			line.call([Vector2(-0.8, -0.8), Vector2(0.6, 0.6)])
			line.call([Vector2(0.8, -0.8), Vector2(-0.6, 0.6)])
			line.call([Vector2(0.25, 0.75), Vector2(0.75, 0.25)])
			line.call([Vector2(-0.25, 0.75), Vector2(-0.75, 0.25)])
		"hand":
			line.call([Vector2(-0.45, 0.2), Vector2(-0.45, -0.5)])
			line.call([Vector2(-0.12, 0.1), Vector2(-0.12, -0.85)])
			line.call([Vector2(0.2, 0.1), Vector2(0.2, -0.75)])
			line.call([Vector2(0.52, 0.2), Vector2(0.52, -0.45)])
			line.call([Vector2(-0.45, 0.2), Vector2(-0.85, -0.1)])
			fill.call([Vector2(-0.55, 0.1), Vector2(0.6, 0.1), Vector2(0.45, 0.9), Vector2(-0.3, 0.9)])
		"auto":
			line.call([Vector2(-0.9, -0.7), Vector2(0.9, -0.7), Vector2(0.9, 0.45), Vector2(-0.9, 0.45), Vector2(-0.9, -0.7)])
			fill.call([Vector2(-0.25, -0.48), Vector2(0.42, -0.12), Vector2(-0.25, 0.24)])
			line.call([Vector2(-0.45, 0.85), Vector2(0.45, 0.85)])
		"potion":
			line.call([Vector2(-0.28, -0.9), Vector2(0.28, -0.9)])
			line.call([Vector2(-0.2, -0.85), Vector2(-0.2, -0.4)])
			line.call([Vector2(0.2, -0.85), Vector2(0.2, -0.4)])
			ring.call(0.0, 0.2, 0.65, -PI * 0.5 + 0.32, PI * 1.5 - 0.32)
			fill.call([Vector2(-0.62, 0.2), Vector2(0.62, 0.2), Vector2(0.4, 0.68), Vector2(0.0, 0.84), Vector2(-0.4, 0.68)])
		"person":
			ring.call(0.0, -0.45, 0.38)
			line.call([Vector2(-0.75, 0.9), Vector2(-0.6, 0.35), Vector2(-0.25, 0.12), Vector2(0.25, 0.12), Vector2(0.6, 0.35), Vector2(0.75, 0.9), Vector2(-0.75, 0.9)])
		"book":
			line.call([Vector2(0.0, -0.6), Vector2(-0.9, -0.75), Vector2(-0.9, 0.6), Vector2(0.0, 0.8), Vector2(0.9, 0.6), Vector2(0.9, -0.75), Vector2(0.0, -0.6), Vector2(0.0, 0.8)])
			line.call([Vector2(-0.65, -0.3), Vector2(-0.25, -0.22)])
			line.call([Vector2(0.65, -0.3), Vector2(0.25, -0.22)])
		"scroll":
			line.call([Vector2(-0.6, -0.8), Vector2(0.6, -0.8), Vector2(0.6, 0.8), Vector2(-0.6, 0.8), Vector2(-0.6, -0.8)])
			line.call([Vector2(-0.85, -0.8), Vector2(0.85, -0.8)])
			line.call([Vector2(-0.85, 0.8), Vector2(0.85, 0.8)])
			line.call([Vector2(0.0, -0.45), Vector2(0.0, 0.15)])
			dot.call(0.0, 0.45, 0.1)
		"gourd":
			dot.call(0.0, 0.38, 0.56)
			dot.call(0.0, -0.42, 0.34)
			line.call([Vector2(0.0, -0.7), Vector2(0.06, -0.92), Vector2(0.3, -1.0)])
			ci.draw_line(at.call(-0.26, -0.1), at.call(0.26, -0.1), Color(0.6, 0.12, 0.1), w * 1.4)
		"flag":
			line.call([Vector2(-0.6, -0.95), Vector2(-0.6, 0.95)])
			fill.call([Vector2(-0.55, -0.85), Vector2(0.8, -0.55), Vector2(0.4, -0.2), Vector2(0.8, 0.15), Vector2(-0.55, 0.15)])
		"people":
			ring.call(-0.35, -0.4, 0.3)
			ring.call(0.5, -0.3, 0.24)
			line.call([Vector2(-0.95, 0.75), Vector2(-0.8, 0.25), Vector2(-0.35, 0.08), Vector2(0.1, 0.25), Vector2(0.25, 0.75), Vector2(-0.95, 0.75)])
			line.call([Vector2(0.4, 0.15), Vector2(0.8, 0.25), Vector2(0.95, 0.75), Vector2(0.45, 0.75)])
		"hammer":
			line.call([Vector2(-0.7, 0.85), Vector2(0.15, -0.15)])
			fill.call([Vector2(-0.25, -0.6), Vector2(0.15, -0.95), Vector2(0.9, -0.1), Vector2(0.5, 0.25)])
		"list":
			line.call([Vector2(-0.7, -0.9), Vector2(0.7, -0.9), Vector2(0.7, 0.9), Vector2(-0.7, 0.9), Vector2(-0.7, -0.9)])
			for y in [-0.45, 0.0, 0.45]:
				line.call([Vector2(-0.4, y), Vector2(0.4, y)])
		"gear":
			ring.call(0.0, 0.0, 0.58)
			ring.call(0.0, 0.0, 0.22)
			for k in range(8):
				var g := Vector2.UP.rotated(PI * 0.25 * k)
				line.call([g * 0.6, g * 0.92])
		"gift":
			fill.call([Vector2(-0.95, -0.4), Vector2(-0.14, -0.4), Vector2(-0.14, -0.05), Vector2(-0.95, -0.05)])
			fill.call([Vector2(0.14, -0.4), Vector2(0.95, -0.4), Vector2(0.95, -0.05), Vector2(0.14, -0.05)])
			fill.call([Vector2(-0.8, 0.1), Vector2(-0.14, 0.1), Vector2(-0.14, 0.95), Vector2(-0.8, 0.95)])
			fill.call([Vector2(0.14, 0.1), Vector2(0.8, 0.1), Vector2(0.8, 0.95), Vector2(0.14, 0.95)])
			ring.call(-0.33, -0.68, 0.26)
			ring.call(0.33, -0.68, 0.26)
		"ingot":
			# A shoe-shaped 元宝: two horns and the round middle.
			fill.call([Vector2(-1.0, -0.35), Vector2(-0.6, 0.0), Vector2(0.6, 0.0), Vector2(1.0, -0.35), Vector2(0.68, 0.7), Vector2(-0.68, 0.7)])
			ci.draw_circle(c + Vector2(0, -0.12) * r, 0.45 * r, col)
			ci.draw_arc(c + Vector2(0, -0.12) * r, 0.47 * r, 0.15, PI - 0.15, 20, Color(0.2, 0.13, 0.04), w * 0.8, true)
		"stall":
			fill.call([Vector2(-0.7, -0.85), Vector2(0.7, -0.85), Vector2(0.95, -0.2), Vector2(-0.95, -0.2)])
			line.call([Vector2(-0.75, -0.2), Vector2(-0.75, 0.9)])
			line.call([Vector2(0.75, -0.2), Vector2(0.75, 0.9)])
			line.call([Vector2(-0.75, 0.35), Vector2(0.75, 0.35)])
		"letter":
			line.call([Vector2(-0.95, -0.6), Vector2(0.95, -0.6), Vector2(0.95, 0.65), Vector2(-0.95, 0.65), Vector2(-0.95, -0.6), Vector2(0.0, 0.15), Vector2(0.95, -0.6)])
		"podium":
			line.call([Vector2(-0.95, 0.9), Vector2(-0.95, 0.1), Vector2(-0.32, 0.1), Vector2(-0.32, -0.35), Vector2(0.32, -0.35), Vector2(0.32, 0.35), Vector2(0.95, 0.35), Vector2(0.95, 0.9), Vector2(-0.95, 0.9)])
			dot.call(0.0, -0.7, 0.18)
		"horseshoe":
			ring.call(0.0, -0.1, 0.68, PI * 0.75, PI * 2.25)
			line.call([Vector2(-0.48, 0.38), Vector2(-0.62, 0.85)])
			line.call([Vector2(0.48, 0.38), Vector2(0.62, 0.85)])
		"aim":
			ring.call(0.0, 0.0, 0.6)
			dot.call(0.0, 0.0, 0.12)
			for k in range(4):
				var a := Vector2.UP.rotated(PI * 0.5 * k)
				line.call([a * 0.4, a * 0.98])
		"jump":
			ring.call(-0.05, 0.55, 0.75, PI * 1.05, PI * 1.85)
			line.call([Vector2(0.2, 0.05), Vector2(0.68, 0.3), Vector2(0.82, -0.25)])
			line.call([Vector2(-0.9, 0.85), Vector2(0.9, 0.85)])
		"paw":
			dot.call(0.0, 0.4, 0.42)
			for toe in [Vector2(-0.68, -0.05), Vector2(-0.26, -0.5), Vector2(0.26, -0.5), Vector2(0.68, -0.05)]:
				dot.call(toe.x, toe.y, 0.2)
		"right":
			line.call([Vector2(-0.35, -0.65), Vector2(0.35, 0.0), Vector2(-0.35, 0.65)])
		"left":
			line.call([Vector2(0.35, -0.65), Vector2(-0.35, 0.0), Vector2(0.35, 0.65)])
