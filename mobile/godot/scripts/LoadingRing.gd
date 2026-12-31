class_name LoadingRing
extends Control
## The waiting notice of a page: a small turning ring in gold and jade with the
## text beside it, for any request that waits for the server. The desktop draws
## the same ring (`screen_ui/loading_ring.rs`). It turns by the clock, not by
## the frame, and works only while it is in sight.

const TURN_MS := 1100
const SWEEP := TAU * 0.32
const SEGMENTS := 14
const FRAME_MS := 33
const COL_TRACK := Color(0.925, 0.776, 0.455, 0.28)

var _drawn_ms := 0

func _init(diameter: float = 18.0) -> void:
	custom_minimum_size = Vector2(diameter, diameter)
	size_flags_vertical = Control.SIZE_SHRINK_CENTER
	mouse_filter = Control.MOUSE_FILTER_IGNORE

func _process(_delta: float) -> void:
	var now := Time.get_ticks_msec()
	if now - _drawn_ms >= FRAME_MS and is_visible_in_tree():
		_drawn_ms = now
		queue_redraw()

func _draw() -> void:
	var c := size * 0.5
	var w := maxf(2.0, minf(size.x, size.y) * 0.13)
	var r := minf(size.x, size.y) * 0.5 - w * 0.5
	draw_arc(c, r, 0.0, TAU, 32, COL_TRACK, w, true)
	var head := float(Time.get_ticks_msec() % TURN_MS) / TURN_MS * TAU
	var points := PackedVector2Array()
	var colors := PackedColorArray()
	for k in range(SEGMENTS + 1):
		var part := float(k) / SEGMENTS
		points.append(c + Vector2.from_angle(head - SWEEP * (1.0 - part)) * r)
		var col := UIKit.COL_JADE.lerp(UIKit.COL_GOLD, part)
		colors.append(Color(col, 0.25 + 0.75 * part))
	draw_polyline_colors(points, colors, w, true)

## The ring with `text` beside it, on one line.
static func line(text: String, px: int = 13, hud_id: String = "") -> HBoxContainer:
	var row := HBoxContainer.new()
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_theme_constant_override("separation", 6)
	row.add_child(LoadingRing.new(UIKit.fs(px) * 0.95))
	var words := UIKit.label(text, px, UIKit.COL_TEXT, hud_id)
	words.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_child(words)
	return row

## The ring and `text` on `button` in place of its label; its size stays.
static func on_button(button: Button, text: String, px: int = 12) -> void:
	button.custom_minimum_size = button.custom_minimum_size.max(button.get_combined_minimum_size())
	button.clip_text = true
	# The real text stays readable for the control export; it is not seen.
	button.text = text
	for name in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color",
			"font_hover_pressed_color", "font_disabled_color"]:
		button.add_theme_color_override(name, Color(0, 0, 0, 0))
	button.add_child(_centered(line(text, px)))

## A light veil with the ring in its middle, to lay over what is being saved.
static func veil(text: String, hud_id: String = "") -> Control:
	var shade := ColorRect.new()
	shade.color = Color(0.02, 0.05, 0.06, 0.52)
	shade.mouse_filter = Control.MOUSE_FILTER_STOP
	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD_DIM, 10, 14, 8)
	card.mouse_filter = Control.MOUSE_FILTER_IGNORE
	card.add_child(line(text, 14, hud_id))
	shade.add_child(_centered(card))
	return shade

static func _centered(inner: Control) -> CenterContainer:
	var center := CenterContainer.new()
	center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	center.mouse_filter = Control.MOUSE_FILTER_IGNORE
	center.add_child(inner)
	return center
