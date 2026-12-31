class_name JoystickPad
extends Control

## 8-way touch/mouse directional stick for the bottom-left HUD.

var dragging: bool = false
var touch_idx: int = -1
var knob_offset := Vector2.ZERO
var active_sector: int = -1
var last_nx: int = 0
var last_ny: int = 0
var hold_timer: float = 0.0
const MAX_TRAVEL := 56.0
const DEADZONE_PX := 14.0
const PLATE_ALPHA := 0.80
const KNOB_R := 30.0
var _plate := BakedFace.new()

func _ready() -> void:
	for part: String in ["stick", "stick-knob", "stick-arrow"]:
		FrameArt.when_ready(part, func(_picture: Texture2D) -> void: queue_redraw())

func _gui_input(event: InputEvent) -> void:
	if event is InputEventScreenTouch:
		var st := event as InputEventScreenTouch
		if st.pressed:
			dragging = true
			touch_idx = st.index
			hold_timer = 0.0
			_update_pos(st.position, true)
			accept_event()
	elif event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_LEFT and mb.pressed and not dragging:
			dragging = true
			touch_idx = -2
			hold_timer = 0.0
			_update_pos(mb.position, true)
			accept_event()

func _input(event: InputEvent) -> void:
	if not dragging:
		return
	if not is_visible_in_tree():
		_reset()
		return
	var origin := get_global_rect().position
	if event is InputEventScreenDrag:
		var sd := event as InputEventScreenDrag
		if touch_idx < 0 or sd.index == touch_idx:
			_update_pos(sd.position - origin, false)
	elif event is InputEventMouseMotion:
		var mm := event as InputEventMouseMotion
		_update_pos(mm.position - origin, false)
	elif event is InputEventScreenTouch:
		var st := event as InputEventScreenTouch
		if not st.pressed and (touch_idx < 0 or st.index == touch_idx):
			_reset()
	elif event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_LEFT and not mb.pressed:
			_reset()

func _process(delta: float) -> void:
	if not dragging:
		return
	if last_nx == 0 and last_ny == 0:
		return
	hold_timer += delta
	if hold_timer >= 0.14:
		hold_timer = 0.0
		UIKit.act("stick", "", last_nx, last_ny)

func _update_pos(local_pos: Vector2, force_send: bool) -> void:
	var center := size * 0.5
	var d := local_pos - center
	var length := d.length()
	if length < DEADZONE_PX:
		knob_offset = d
		if active_sector != -1:
			active_sector = -1
			last_nx = 0
			last_ny = 0
			UIKit.act("stick_stop")
		queue_redraw()
		return
	# Snap cleanly onto the 8 compass sectors (E, SE, S, SW, W, NW, N, NE)
	var raw_sector := int(round(atan2(d.y, d.x) / (PI * 0.25)))
	var sec := ((raw_sector % 8) + 8) % 8
	var snap_angle := float(sec) * (PI * 0.25)
	var snap_dir := Vector2(cos(snap_angle), sin(snap_angle))
	var travel := minf(length, MAX_TRAVEL)
	knob_offset = snap_dir * travel
	queue_redraw()
	var nx := int(round(snap_dir.x * 1000.0))
	var ny := int(round(snap_dir.y * 1000.0))
	if force_send or sec != active_sector:
		active_sector = sec
		last_nx = nx
		last_ny = ny
		hold_timer = 0.0
		UIKit.act("stick", "", nx, ny)

func _reset() -> void:
	dragging = false
	touch_idx = -1
	active_sector = -1
	knob_offset = Vector2.ZERO
	last_nx = 0
	last_ny = 0
	hold_timer = 0.0
	queue_redraw()
	UIKit.act("stick_stop")

func _draw() -> void:
	var c := size * 0.5
	var r := minf(c.x, c.y) - 3.0
	if _draw_painted(c, r):
		return
	if not _plate.draw(self, "joystick", size, _paint_plate):
		_paint_plate(self)
	if active_sector >= 0:
		var dir_v := Vector2.from_angle(float(active_sector) * (PI * 0.25))
		draw_circle(c + dir_v * (r - 13.0), 5.5, UIKit.COL_GOLD)
	draw_circle(c + knob_offset, KNOB_R, Color(0.92, 0.78, 0.45, 0.88))
	draw_circle(c + knob_offset, 22.0, Color(1.0, 0.94, 0.76, 0.96))

## The pictures of the stick, or false while there are none.
func _draw_painted(c: Vector2, r: float) -> bool:
	var parts: Array = ["stick", "stick-knob", "stick-arrow"].map(FrameArt.find)
	if parts.has(null):
		return false
	draw_texture_rect(parts[0], Rect2(c - Vector2(r, r), Vector2(r, r) * 2.0), false, Color(1, 1, 1, PLATE_ALPHA))
	draw_texture_rect(parts[1], Rect2(c + knob_offset - Vector2(KNOB_R, KNOB_R), Vector2(KNOB_R, KNOB_R) * 2.0), false)
	# Over the knob, which lies on the edge while it is held.
	if active_sector >= 0:
		var half: Vector2 = parts[2].get_size() * 0.5
		draw_set_transform(c, float(active_sector) * (PI * 0.25) + PI * 0.5)
		draw_texture_rect(parts[2], Rect2(Vector2(-half.x, -r - 4.0), half * 2.0), false)
		draw_set_transform(Vector2.ZERO)
	return true

## The ring, its spokes and the eight direction marks.
func _paint_plate(ci: CanvasItem) -> void:
	var c := size * 0.5
	var r := minf(c.x, c.y) - 3.0
	ci.draw_circle(c, r, Color(0.055, 0.085, 0.125, 0.68))
	ci.draw_arc(c, r, 0.0, TAU, 48, UIKit.COL_GOLD_DIM, 2.2)
	ci.draw_arc(c, 26.0, 0.0, TAU, 32, Color(1, 1, 1, 0.14), 1.2)
	for s in range(8):
		var ang := float(s) * (PI * 0.25)
		var b_v := Vector2.from_angle(ang + PI * 0.125)
		ci.draw_line(c + b_v * 26.0, c + b_v * (r - 4.0), Color(1, 1, 1, 0.08), 1.0)
		var main_dir := s % 2 == 0
		ci.draw_circle(c + Vector2.from_angle(ang) * (r - 13.0), 4.0 if main_dir else 2.8,
				Color(0.92, 0.84, 0.62, 0.55) if main_dir else Color(0.75, 0.80, 0.86, 0.34))
