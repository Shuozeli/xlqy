class_name RoundButton
extends Button
## A circular HUD button for the bottom-right skill wheel: a round face and
## rim, an optional icon, a clockwise cooldown sweep (a dark pie that shrinks
## as the skill recovers) and a circular touch area.
##
## `text` stays the button's real text (the E2E HUD export reads it), but the
## Button's own text is drawn transparent and repainted on top of the sweep.

const COL_FACE := Color(0.13, 0.17, 0.23, 0.90)
const COL_FACE_GOLD := Color(0.50, 0.35, 0.12, 0.96)
const COL_FACE_PRESSED := Color(0.30, 0.24, 0.12, 0.96)
const COL_RIM := Color(0.925, 0.776, 0.455, 0.62)
const COL_SWEEP := Color(0.0, 0.0, 0.0, 0.62)
const SWEEP_STEPS := 40

var gold := false
## Draws a crisp jade halo rim around the key (used when attack skill-cycle mode is ON).
var accent_jade := false
var icon_tex: Texture2D = null
## What `icon_tex` shows or will show; see `show_icon`.
var icon_key: String = ""
## An icon: its painted picture (`KeyPicture`), or lines (`Glyph`) without one.
## The text then stands small under it.
var glyph: String = ""
## The painted picture, when keys with the same lines have different ones.
var picture: String = ""
## A picture of this key is still being read. Asked for while the key is still
## out of sight, so the first look at it is the painted one.
var waits_for_picture := true
## Cooldown: the sweep covers (end - now) / total of the face.
var cd_total_ms: float = 0.0
var cd_end_ms: int = 0
var font_px: int = 15
var _face := BakedFace.new()

func _init() -> void:
	focus_mode = Control.FOCUS_NONE
	var empty := StyleBoxEmpty.new()
	for st in ["normal", "hover", "pressed", "disabled", "focus", "hover_pressed"]:
		add_theme_stylebox_override(st, empty)
	var clear := Color(0, 0, 0, 0)
	for fc in ["font_color", "font_hover_color", "font_pressed_color", "font_focus_color",
			"font_hover_pressed_color", "font_disabled_color", "font_outline_color"]:
		add_theme_color_override(fc, clear)
	button_down.connect(queue_redraw)
	button_up.connect(queue_redraw)

func setup(diameter: float, label: String, hud_id: String, is_gold: bool, px: int) -> RoundButton:
	text = label
	gold = is_gold
	font_px = px
	add_theme_font_size_override("font_size", px)
	custom_minimum_size = Vector2(diameter, diameter)
	size = Vector2(diameter, diameter)
	if hud_id != "":
		UIKit.tag_hud(self, hud_id)
	pressed.connect(func() -> void: UIKit.play_ui_click())
	return self

## Show an icon with the text as its caption.
func with_glyph(icon: String, painted_as: String = "") -> RoundButton:
	glyph = icon
	picture = painted_as
	queue_redraw()
	return self

## The picture of an item or a skill, as soon as it is read; "" for none.
func show_icon(key: String) -> void:
	if key != icon_key:
		icon_key = key
		icon_tex = null
		queue_redraw()
	if icon_tex == null and key != "" and UIKit.bridge != null:
		icon_tex = UIKit.bridge.get_texture(key)
		if icon_tex != null:
			queue_redraw()

## Place the button by its centre (in its parent's coordinates).
func set_center(c: Vector2) -> void:
	position = c - size * 0.5

## Set the remaining cooldown from a snapshot (whole seconds). Re-anchors the
## local countdown only when the server value disagrees with it by a second or
## more, so the sweep runs smoothly between the once-a-second updates.
func set_cooldown(remaining_s: int, total_s: int) -> void:
	var now := Time.get_ticks_msec()
	if remaining_s <= 0:
		if cd_end_ms != 0:
			cd_end_ms = 0
			queue_redraw()
		return
	cd_total_ms = float(maxi(total_s, remaining_s)) * 1000.0
	var want_end := now + remaining_s * 1000
	if cd_end_ms == 0 or absi(cd_end_ms - want_end) >= 1000:
		cd_end_ms = want_end
	queue_redraw()

func cooldown_fraction() -> float:
	if cd_end_ms == 0 or cd_total_ms <= 0.0:
		return 0.0
	return clampf(float(cd_end_ms - Time.get_ticks_msec()) / cd_total_ms, 0.0, 1.0)

func _process(_delta: float) -> void:
	if icon_tex == null and icon_key != "":
		show_icon(icon_key)
	if waits_for_picture and not _is_coming():
		waits_for_picture = false
		queue_redraw()
	if cd_end_ms != 0:
		if Time.get_ticks_msec() >= cd_end_ms:
			cd_end_ms = 0
		queue_redraw()

func _has_point(point: Vector2) -> bool:
	return point.distance_to(size * 0.5) <= minf(size.x, size.y) * 0.5

func _picture() -> String:
	return picture if picture != "" else glyph

func _ring() -> String:
	return KeyPicture.RING_GOLD if gold else KeyPicture.RING

func _is_coming() -> bool:
	return [_picture(), _ring(), KeyPicture.SHADE].any(KeyPicture.is_coming)

## Its picture fills the round face, so its words stand on the shade below.
func _is_filled() -> bool:
	if KeyPicture.find(_ring()) == null:
		return false
	return icon_tex != null if glyph == "" else icon_tex == null and KeyPicture.find(_picture()) != null

func _draw() -> void:
	var painted := [_picture(), _ring(), KeyPicture.SHADE].map(func(part: String) -> bool: return KeyPicture.find(part) != null)
	waits_for_picture = _is_coming()
	# Held, waiting, or with the sweep between face and rim, the key is drawn itself.
	if cooldown_fraction() <= 0.0 and not (button_pressed or is_pressed() or waits_for_picture):
		# A drawn icon's caption stays the same; other texts count and change,
		# also while the picture of their item is not there.
		var still := glyph != "" and icon_key == ""
		var look := "%s|%s|%s|%s|%d|%s" % [text if still else "", glyph + "/" + picture, gold, accent_jade, font_px,
				icon_key if icon_tex != null else ""]
		var captioned := glyph != "" and text != ""
		look += "|c" if captioned else ""
		look += "|%s" % [painted]
		var baked := _face.draw(self, look, size, func(ci: CanvasItem) -> void:
			_paint_face(ci)
			_paint_rim(ci)
			if still:
				_paint_text(ci))
		if baked:
			if not still:
				_paint_text(self)
			return
	_paint_face(self)
	_paint_sweep()
	_paint_rim(self)
	_paint_text(self)

func _radius() -> float:
	return minf(size.x, size.y) * 0.5 - 1.5

func _paint_face(ci: CanvasItem) -> void:
	var c := size * 0.5
	var r := _radius()
	var face := COL_FACE_GOLD if gold else COL_FACE
	if button_pressed or is_pressed():
		face = COL_FACE_PRESSED
	ci.draw_circle(c, r, face)
	var captioned := glyph != "" and text != ""
	var art := KeyPicture.find(_picture())
	var held := Color(0.72, 0.72, 0.72) if button_pressed or is_pressed() else Color.WHITE
	if _is_filled():
		# A skill's picture has a border of its own, which the circle cuts off.
		KeyPicture.draw_round(ci, art if glyph != "" else icon_tex, c, r, 1.0 if glyph != "" else 0.94, held)
		var shade := KeyPicture.find(KeyPicture.SHADE)
		if text != "" and shade != null:
			ci.draw_texture_rect(shade, Rect2(c - Vector2(r, r), Vector2(r, r) * 2.0), false)
	elif icon_tex != null:
		var s := r * 1.25
		ci.draw_texture_rect(icon_tex, Rect2(c - Vector2(s, s) * 0.5, Vector2(s, s)), false, Color(1, 1, 1, 0.95 if captioned else 0.55))
	elif glyph != "" and not waits_for_picture:
		Glyph.draw(ci, glyph, c - Vector2(0, r * 0.2 if captioned else 0.0), r * (0.42 if captioned else 0.5), UIKit.COL_GOLD if not gold else UIKit.COL_TEXT)

func _paint_sweep() -> void:
	var frac := cooldown_fraction()
	if frac <= 0.0:
		return
	var c := size * 0.5
	var r := _radius()
	var pts := PackedVector2Array([c])
	var steps := maxi(2, int(ceil(SWEEP_STEPS * frac)))
	var start := -PI * 0.5
	for k in range(steps + 1):
		# Clockwise from 12 o'clock; the uncovered part grows as it recovers.
		var ang := start + TAU * (1.0 - frac) + TAU * frac * float(k) / float(steps)
		pts.append(c + Vector2(cos(ang), sin(ang)) * r)
	draw_colored_polygon(pts, COL_SWEEP)

func _paint_rim(ci: CanvasItem) -> void:
	var ring := KeyPicture.find(_ring())
	if ring != null:
		ci.draw_texture_rect(ring, Rect2(Vector2.ZERO, size).grow(1.0), false)
	else:
		ci.draw_arc(size * 0.5, _radius(), 0.0, TAU, 48, UIKit.COL_GOLD if gold else COL_RIM, 2.4 if gold else 1.8, true)
	if accent_jade:
		ci.draw_arc(size * 0.5, _radius() + 1.5, 0.0, TAU, 48, UIKit.COL_JADE, 3.0, true)

func _paint_text(ci: CanvasItem) -> void:
	var font := get_theme_font("font")
	if font == null or text == "":
		return
	var c := size * 0.5
	var lines := text.split("\n")
	var line_h := font.get_height(font_px)
	var y0 := c.y - line_h * float(lines.size()) * 0.5 + font.get_ascent(font_px)
	if glyph != "":
		# The caption sits on the lower rim.
		y0 = c.y + _radius() * 0.92
	elif _is_filled():
		y0 = c.y + _radius() * 0.88 - line_h * float(lines.size() - 1)
	for li in range(lines.size()):
		var w := font.get_string_size(lines[li], HORIZONTAL_ALIGNMENT_LEFT, -1, font_px).x
		var p := Vector2(c.x - w * 0.5, y0 + line_h * li)
		ci.draw_string_outline(font, p, lines[li], HORIZONTAL_ALIGNMENT_LEFT, -1, font_px, 3, Color(0, 0, 0, 0.75))
		ci.draw_string(font, p, lines[li], HORIZONTAL_ALIGNMENT_LEFT, -1, font_px, UIKit.COL_TEXT)
