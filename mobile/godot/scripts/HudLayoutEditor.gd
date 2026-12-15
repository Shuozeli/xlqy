class_name HudLayoutEditor
extends Control
## 自定义按键布局: a full-screen overlay over the in-game HUD. The player drags
## any movable key (joystick, 骑乘, 背包, 切换, 手动/自动, quick items, 拾取/对话, 攻击,
## the four skill keys, 换目标 and the page key) to a new place; 保存 writes the offsets to
## `user://hud_layout.cfg` on this device, 恢复默认 puts every key back, 取消
## drops this session's changes. Offsets are stored relative to each key's
## built-in place, so a later HUD change still starts from its own default.

signal finished()

const SAVE_PATH := "user://hud_layout.cfg"
const SECTION := "offsets"
## Keys with nothing to show (no potion bound, no NPC nearby) still get a
## grab box this large.
const MIN_GRAB := Vector2(96, 48)
const EMPTY := 32.0

## key -> Control, key -> Vector4(offset_left, top, right, bottom) defaults.
var targets: Dictionary = {}
var defaults: Dictionary = {}
## The offsets being edited (key -> Vector2) and the saved ones at entry.
var offsets: Dictionary = {}
var entry_offsets: Dictionary = {}
var drag_key: String = ""
var drag_last := Vector2.ZERO

# ── Persistence (static so the HUD can apply the saved layout at start) ──────
static func load_saved() -> Dictionary:
	var cfg := ConfigFile.new()
	var out := {}
	if cfg.load(SAVE_PATH) != OK or not cfg.has_section(SECTION):
		return out
	for k in cfg.get_section_keys(SECTION):
		var v: Variant = cfg.get_value(SECTION, k, Vector2.ZERO)
		if typeof(v) == TYPE_VECTOR2:
			out[k] = v
	return out

static func save_offsets(values: Dictionary) -> void:
	var cfg := ConfigFile.new()
	for k in values.keys():
		var v: Vector2 = values[k]
		if not v.is_zero_approx():
			cfg.set_value(SECTION, k, v)
	cfg.save(SAVE_PATH)

static func clear_saved() -> void:
	if FileAccess.file_exists(SAVE_PATH):
		DirAccess.remove_absolute(ProjectSettings.globalize_path(SAVE_PATH))

## Move `ctrl` to its default offsets plus `off`, kept inside `bounds`.
static func apply_offset(ctrl: Control, def: Vector4, off: Vector2, bounds: Rect2) -> Vector2:
	ctrl.offset_left = def.x + off.x
	ctrl.offset_top = def.y + off.y
	ctrl.offset_right = def.z + off.x
	ctrl.offset_bottom = def.w + off.y
	var r := grab_rect(ctrl)
	var fix := Vector2.ZERO
	if r.position.x < bounds.position.x:
		fix.x = bounds.position.x - r.position.x
	elif r.end.x > bounds.end.x:
		fix.x = bounds.end.x - r.end.x
	if r.position.y < bounds.position.y:
		fix.y = bounds.position.y - r.position.y
	elif r.end.y > bounds.end.y:
		fix.y = bounds.end.y - r.end.y
	if not fix.is_zero_approx():
		off += fix
		ctrl.offset_left += fix.x
		ctrl.offset_right += fix.x
		ctrl.offset_top += fix.y
		ctrl.offset_bottom += fix.y
	return off

static func grab_rect(ctrl: Control) -> Rect2:
	var r := ctrl.get_global_rect()
	if minf(r.size.x, r.size.y) < EMPTY:
		r.size = Vector2(maxf(r.size.x, MIN_GRAB.x), maxf(r.size.y, MIN_GRAB.y))
	return r

static func defaults_of(ctrl: Control) -> Vector4:
	return Vector4(ctrl.offset_left, ctrl.offset_top, ctrl.offset_right, ctrl.offset_bottom)

# ── Editing ──────────────────────────────────────────────────────────────────
func _init() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_STOP
	UIKit.tag_hud(self, "hud.layout_editor")

func begin(p_targets: Dictionary, p_defaults: Dictionary, current: Dictionary) -> void:
	targets = p_targets
	defaults = p_defaults
	offsets = current.duplicate()
	entry_offsets = current.duplicate()
	_build_toolbar()
	queue_redraw()

func _build_toolbar() -> void:
	var bar := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 10, 12, 8, "hud.layout.toolbar")
	bar.anchor_left = 0.5
	bar.anchor_right = 0.5
	bar.offset_left = -250
	bar.offset_right = 250
	bar.offset_top = 92
	add_child(bar)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	bar.add_child(row)
	var tip := UIKit.label("拖动按键到顺手的位置", 14, UIKit.COL_GOLD)
	tip.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(tip)
	var reset_b := UIKit.btn("恢复默认", "hud.layout.reset", "default", 14, 44.0)
	reset_b.pressed.connect(reset_to_default)
	row.add_child(reset_b)
	var cancel_b := UIKit.btn("取消", "hud.layout.cancel", "default", 14, 44.0)
	cancel_b.pressed.connect(cancel)
	row.add_child(cancel_b)
	var save_b := UIKit.btn("保存", "hud.layout.save", "gold", 14, 44.0)
	save_b.pressed.connect(save_and_close)
	row.add_child(save_b)

func _bounds() -> Rect2:
	return get_viewport_rect()

func reset_to_default() -> void:
	offsets.clear()
	for k in targets.keys():
		apply_offset(targets[k], defaults[k], Vector2.ZERO, _bounds())
	queue_redraw()
	UIKit.mark_dirty()

func cancel() -> void:
	for k in targets.keys():
		apply_offset(targets[k], defaults[k], entry_offsets.get(k, Vector2.ZERO), _bounds())
	_close()

func save_and_close() -> void:
	if offsets.is_empty():
		clear_saved()
	else:
		save_offsets(offsets)
	_close()

func _close() -> void:
	UIKit.mark_dirty()
	finished.emit()
	queue_free()

func _key_at(p: Vector2) -> String:
	var best := ""
	var best_area := INF
	for k in targets.keys():
		var ctrl: Control = targets[k]
		if not is_instance_valid(ctrl):
			continue
		var r := grab_rect(ctrl)
		if r.has_point(p) and r.get_area() < best_area:
			best = k
			best_area = r.get_area()
	return best

func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index != MOUSE_BUTTON_LEFT:
			return
		if mb.pressed:
			drag_key = _key_at(get_global_transform() * mb.position)
			drag_last = mb.position
		else:
			drag_key = ""
		queue_redraw()
		accept_event()
	elif event is InputEventMouseMotion and drag_key != "":
		var mm := event as InputEventMouseMotion
		var d := mm.position - drag_last
		drag_last = mm.position
		var off: Vector2 = offsets.get(drag_key, Vector2.ZERO) + d
		off = apply_offset(targets[drag_key], defaults[drag_key], off, _bounds())
		offsets[drag_key] = off
		queue_redraw()
		UIKit.mark_dirty()
		accept_event()

func _draw() -> void:
	draw_rect(Rect2(Vector2.ZERO, size), Color(0.0, 0.0, 0.0, 0.28))
	var inv := get_global_transform().affine_inverse()
	for k in targets.keys():
		var ctrl: Control = targets[k]
		if not is_instance_valid(ctrl):
			continue
		var gr := grab_rect(ctrl)
		var r := Rect2(inv * gr.position, gr.size)
		var on: bool = (k == drag_key)
		draw_rect(r, Color(0.925, 0.776, 0.455, 0.22 if on else 0.08))
		draw_rect(r, UIKit.COL_GOLD if on else UIKit.COL_GOLD_DIM, false, 2.0)
