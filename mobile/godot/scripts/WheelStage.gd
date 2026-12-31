class_name WheelStage
extends Control

## The ring of 万兽仙坛: sixteen prizes, the turning altar in their middle and
## the cards of what was won. When anything moves is worked out in
## `v3_pages/wheel.rs`, with the desktop's rules; here it is only drawn.

const GAP := 6.0
const GOLD := Color8(255, 230, 150)
const DIM := Color8(4, 10, 12, 228)
## 补 珍 传
const EDGES: Array[Color] = [Color8(92, 184, 180), Color8(192, 132, 252), Color8(255, 230, 150)]
const NAMES: Array[Color] = [Color8(232, 236, 238), Color8(236, 206, 255), Color8(255, 230, 150)]
const CARDS: Array[Color] = [Color8(14, 33, 38), Color8(36, 20, 58), Color8(52, 38, 14)]
const RAYS := 10

var _wheel: Dictionary
var _frame: Dictionary = {}
var _font: Font
var _box := StyleBoxFlat.new()
var _pictures: Dictionary = {}
## A prize that was tapped is explained in the middle.
var _looked := -1
var _sparks := Control.new()

func _init(wheel: Dictionary) -> void:
	_wheel = wheel
	clip_contents = true
	size_flags_horizontal = SIZE_EXPAND_FILL
	size_flags_vertical = SIZE_EXPAND_FILL
	size_flags_stretch_ratio = 3.0
	_box.anti_aliasing = true
	_sparks.mouse_filter = MOUSE_FILTER_IGNORE
	_sparks.draw.connect(func() -> void: UIKit.bridge.draw_gacha_sparks(_sparks))
	add_child(_sparks)

func _ready() -> void:
	_font = get_theme_font("font", "Label")

func _process(_delta: float) -> void:
	if is_visible_in_tree():
		_frame = UIKit.bridge.gacha_frame()
		queue_redraw()
		_sparks.position = size * 0.5
		_sparks.queue_redraw()

func _gui_input(event: InputEvent) -> void:
	if not (event is InputEventMouseButton) or event.button_index != MOUSE_BUTTON_LEFT or event.pressed:
		return
	accept_event()
	match UIKit.s(_frame, "phase"):
		"idle":
			for k in UIKit.arr(_wheel, "slots").size():
				if _slot(k).has_point(event.position):
					_looked = k
		"ten" when not UIKit.b(_wheel, "allOpen"):
			for k in UIKit.arr(_wheel, "won").size():
				if _card(k).has_point(event.position):
					UIKit.act("gacha_card", "", k)

func _cell_size() -> Vector2:
	return (size - Vector2(GAP, GAP) * 6.0) / 5.0

func _tier_index(tier: int) -> int:
	return clampi(tier, 0, EDGES.size() - 1)

func _slot(k: int) -> Rect2:
	var slots := UIKit.arr(_wheel, "slots")
	if k < 0 or k >= slots.size():
		return Rect2()
	var cell := _cell_size()
	var slot: Dictionary = slots[k]
	var at := Vector2(UIKit.i(slot, "column"), UIKit.i(slot, "row"))
	return Rect2(Vector2(GAP, GAP) + at * (cell + Vector2(GAP, GAP)), cell)

func _card(k: int) -> Rect2:
	var room := Rect2(Vector2.ZERO, size).grow(-14.0)
	var cell := (room.size - Vector2(4.0, 1.0) * 8.0) / Vector2(5.0, 2.0)
	return Rect2(room.position + Vector2(k % 5, k / 5) * (cell + Vector2(8, 8)), cell)

func _draw() -> void:
	if _frame.is_empty():
		return
	draw_set_transform(_frame["shake"])
	for k in UIKit.arr(_wheel, "slots").size():
		_draw_slot(k)
	_draw_altar()
	match UIKit.s(_frame, "phase"):
		"one":
			var won := UIKit.arr(_wheel, "won")
			if not won.is_empty():
				draw_rect(Rect2(Vector2.ZERO, size), DIM)
				_draw_prize(won[0])
		"ten":
			draw_rect(Rect2(Vector2.ZERO, size), DIM)
			for k in UIKit.arr(_wheel, "won").size():
				_draw_card(k)

func _draw_slot(k: int) -> void:
	var slots := UIKit.arr(_wheel, "slots")
	if k < 0 or k >= slots.size():
		return
	var slot: Dictionary = slots[k]
	var grows = _frame.get("grows", PackedFloat32Array())
	var halos = _frame.get("halos", PackedColorArray())
	var fills = _frame.get("fills", PackedColorArray())
	var edges = _frame.get("edges", PackedColorArray())
	var widths = _frame.get("widths", PackedFloat32Array())
	var grow: float = grows[k] if k < grows.size() else 0.0
	var place := _slot(k).grow(grow)
	var halo: Color = halos[k] if k < halos.size() else Color.TRANSPARENT
	if halo.a > 0.0:
		_plate(place.grow(2.8), halo, Color.TRANSPARENT, 0.0)
	var fill: Color = fills[k] if k < fills.size() else CARDS[0]
	var edge: Color = edges[k] if k < edges.size() else EDGES[0]
	var width: float = widths[k] if k < widths.size() else 1.0
	_plate(place, fill, edge, width)
	var tier := _tier_index(UIKit.i(slot, "tier"))
	var words := minf(15.0, place.size.y * 0.26)
	var picture := place.size.y - words * 1.3 - 8.0
	_picture(slot, Vector2(place.get_center().x, place.position.y + 4.0 + picture * 0.5), picture)
	_text(UIKit.s(slot, "badge"), Rect2(place.position + Vector2(5, 3), Vector2(30, 16)), 11.0, EDGES[tier])
	var line := Rect2(place.position.x + 4.0, place.end.y - words * 1.3 - 2.0, place.size.x - 8.0, words * 1.3)
	_text(UIKit.s(slot, "label"), line, words, NAMES[tier])

func _draw_altar() -> void:
	var cell := _cell_size() + Vector2(GAP, GAP)
	var place := Rect2(cell + Vector2(GAP, GAP), cell * 3.0 - Vector2(GAP, GAP))
	_plate(place, Color8(9, 19, 23, 232), Color8(212, 174, 96, 98), 1.2)
	var slots := UIKit.arr(_wheel, "slots")
	if slots.is_empty():
		return
	var now: float = _frame["now"]
	var spins := UIKit.s(_frame, "phase") == "spin"
	var locked := UIKit.b(_frame, "locked")
	var raw_k := UIKit.i(_frame, "cursor") if spins or _looked < 0 else _looked
	var k := clampi(raw_k, 0, slots.size() - 1)
	var slot: Dictionary = slots[k]
	var tier := _tier_index(UIKit.i(slot, "tier"))
	var middle := Vector2(place.get_center().x, place.position.y + place.size.y * 0.40)
	var reach := minf(place.size.y * 0.38, place.size.x * 0.4)
	_draw_bagua(middle, reach, now * (2.8 if spins and not locked else 0.24), locked and tier == 1)
	middle.y += sin(now * 2.4) * 3.5
	draw_circle(middle, reach * 0.47, Color(EDGES[tier], 0.18), true, -1.0, true)
	_picture(slot, middle, reach * 0.95)
	var line := Rect2(place.position.x + 10.0, place.end.y - 46.0, place.size.x - 20.0, 22.0)
	var head := "%s · %s" % [UIKit.s(slot, "kind"), UIKit.s(slot, "label")]
	_text(head, line, 16.0, EDGES[tier])
	line.position.y += 22.0
	_text(UIKit.s(slot, "text"), line, 12.0, UIKit.COL_MUTED)

## Two rings and two eight-cornered lines that turn against each other.
func _draw_bagua(middle: Vector2, reach: float, turn: float, violet: bool) -> void:
	var outer := Color8(198, 144, 248, 86) if violet else Color8(246, 213, 138, 62)
	var inner := Color8(233, 168, 255, 64) if violet else Color8(104, 206, 196, 48)
	draw_arc(middle, reach, 0.0, TAU, 64, outer, 1.5, true)
	draw_arc(middle, reach * 0.72, 0.0, TAU, 48, inner, 1.3, true)
	draw_arc(middle, reach * 0.92, turn, turn + TAU, 9, outer, 1.4, true)
	draw_arc(middle, reach * 0.62, TAU / 16.0 - turn * 1.4, TAU * 17.0 / 16.0 - turn * 1.4, 9, inner, 1.3, true)

## The card of a single pull comes up with a spring.
func _draw_prize(prize: Dictionary) -> void:
	var tier := _tier_index(UIKit.i(prize, "tier"))
	var pop: float = _frame["pop"]
	var full := Vector2(minf(size.x * 0.62, 400.0), minf(size.y * 0.88, 300.0))
	var card := Rect2(size * 0.5 - full * 0.5, full).grow((pop - 1.0) * 14.0)
	_plate(card, CARDS[tier], EDGES[tier], 2.5)
	var now: float = _frame["now"]
	var middle := Vector2(card.get_center().x, card.position.y + card.size.y * 0.42)
	if tier > 0:
		_draw_rays(middle, card, -now * 0.35, Color(EDGES[tier], 0.12))
	middle.y += sin(now * 3.0) * 3.0
	var reach := card.size.y * 0.34
	draw_circle(middle, reach * 0.64, Color(EDGES[tier], 0.17), true, -1.0, true)
	_picture(prize, middle, reach)
	var line := Rect2(card.position.x + 12.0, card.position.y + 10.0, card.size.x - 24.0, 24.0)
	_text("%s · %s" % [UIKit.s(prize, "kind"), UIKit.s(prize, "badge")], line, 15.0, EDGES[tier])
	line.position.y = card.end.y - 72.0
	_text(UIKit.s(prize, "label"), line, 22.0, NAMES[tier])
	line.position.y += 32.0
	_text(UIKit.s(prize, "text"), line, 13.0, UIKit.COL_TEXT)

## Beams that turn behind the prize, none longer than the card reaches.
func _draw_rays(middle: Vector2, card: Rect2, turn: float, color: Color) -> void:
	var reach := minf(middle.y - card.position.y, card.size.x * 0.5) - 3.0
	var wide := TAU / (RAYS * 4.2)
	for k in RAYS:
		var at := turn + k * TAU / RAYS
		draw_colored_polygon(PackedVector2Array([
			middle,
			middle + Vector2.from_angle(at - wide) * reach,
			middle + Vector2.from_angle(at + wide) * reach,
		]), color)

func _draw_card(k: int) -> void:
	var card := _card(k)
	if not (UIKit.i(_frame, "open") >> k) & 1:
		_plate(card, Color8(20, 34, 40), Color8(246, 213, 138, 128), 1.2)
		_plate(card.grow(-6.0), Color.TRANSPARENT, Color8(246, 213, 138, 72), 1.0)
		draw_arc(card.get_center(), 24.0, 0.0, TAU, 40, Color8(246, 213, 138, 128), 1.5, true)
		_text("灵符", card, 15.0, UIKit.COL_GOLD)
		return
	var won := UIKit.arr(_wheel, "won")
	if k < 0 or k >= won.size():
		return
	var prize: Dictionary = won[k]
	var tier := _tier_index(UIKit.i(prize, "tier"))
	if tier == 2:
		_plate(card.grow(3.0), Color8(255, 215, 96, 76), Color.TRANSPARENT, 0.0)
	_plate(card, CARDS[tier], EDGES[tier], [1.0, 1.8, 2.4][tier])
	var line := Rect2(card.position.x + 5.0, card.position.y + 6.0, card.size.x - 10.0, 18.0)
	_text(UIKit.s(prize, "badge"), line, 12.0, EDGES[tier])
	_picture(prize, card.get_center() - Vector2(0, 4), minf(card.size.y * 0.46, card.size.x * 0.6))
	line.position.y = card.end.y - 28.0
	line.size.y = 22.0
	_text(UIKit.s(prize, "label"), line, 14.0, NAMES[tier])

func _plate(place: Rect2, fill: Color, edge: Color, width: float) -> void:
	_box.bg_color = fill
	_box.border_color = edge
	_box.set_border_width_all(ceili(width))
	_box.set_corner_radius_all(9)
	draw_style_box(_box, place)

## The picture of a prize, or its sign as long as there is none.
func _picture(prize: Dictionary, middle: Vector2, height: float) -> void:
	var uri := UIKit.s(prize, "icon")
	var picture: Texture2D = _pictures.get(uri)
	if picture == null and uri != "":
		picture = UIKit.bridge.get_texture(uri)
		if picture != null:
			_pictures[uri] = picture
	if picture == null:
		var color := EDGES[_tier_index(UIKit.i(prize, "tier"))]
		draw_circle(middle, height * 0.42, Color(color, 0.22), true, -1.0, true)
		draw_arc(middle, height * 0.42, 0.0, TAU, 40, color, 1.4, true)
		var sign_place := Rect2(middle - Vector2.ONE * height * 0.5, Vector2.ONE * height)
		_text(UIKit.s(prize, "emblem"), sign_place, height * 0.42, color)
		return
	var full := picture.get_size()
	var shown := full * (height / maxf(full.x, full.y))
	draw_texture_rect(picture, Rect2(middle - shown * 0.5, shown), false)

## `words` in the middle of `place`, smaller when they would not fit.
func _text(words: String, place: Rect2, font_size: float, color: Color) -> void:
	var wide := _font.get_string_size(words, HORIZONTAL_ALIGNMENT_LEFT, -1, int(font_size)).x
	var fit := maxi(8, int(font_size * minf(1.0, place.size.x / maxf(wide, 1.0))))
	var base := place.get_center().y + (_font.get_ascent(fit) - _font.get_descent(fit)) * 0.5
	draw_string(_font, Vector2(place.position.x, base), words, HORIZONTAL_ALIGNMENT_CENTER, place.size.x, fit, color)
