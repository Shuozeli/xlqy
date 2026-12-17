class_name OuterHud
extends Control

signal request_sheet(sheet_name: Variant)
signal toggle_more_requested()

class MinimapCanvas extends Control:
	var bridge: Node = null
	var mm_data: Dictionary = {}
	## 小地图NPC显示: off leaves teammates alone, as on the desktop.
	var show_entities: bool = true

	func _init() -> void:
		mouse_filter = Control.MOUSE_FILTER_IGNORE

	func _draw() -> void:
		var w := size.x
		var h := size.y
		draw_rect(Rect2(0, 0, w, h), Color(0.045, 0.065, 0.09, 0.96))
		if mm_data.is_empty():
			draw_rect(Rect2(0, 0, w, h), UIKit.COL_GOLD_DIM, false, 1.5)
			return

		var ww := maxf(1.0, UIKit.f(mm_data, "worldW", 1000.0))
		var wh := maxf(1.0, UIKit.f(mm_data, "worldH", 1000.0))
		var hx_w := UIKit.f(mm_data, "heroX", 0.0)
		var hy_w := UIKit.f(mm_data, "heroY", 0.0)
		var view_world := 960.0
		# One scale for both directions: the frame is wider than high.
		var view_w := view_world * w / maxf(1.0, h)
		var min_x := clampf(hx_w - view_w * 0.5, 0.0, maxf(0.0, ww - view_w))
		var min_y := clampf(hy_w - view_world * 0.5, 0.0, maxf(0.0, wh - view_world))
		var span_x := minf(ww, view_w)
		var span_y := minf(wh, view_world)

		var img_uri := UIKit.s(mm_data, "imgUri", "")
		if img_uri != "" and bridge != null:
			var tex: Texture2D = bridge.get_texture(img_uri)
			if tex != null:
				var tw := float(tex.get_width())
				var th := float(tex.get_height())
				if tw > 0.0 and th > 0.0:
					var src := Rect2(
						(min_x / ww) * tw,
						(min_y / wh) * th,
						(span_x / ww) * tw,
						(span_y / wh) * th
					)
					draw_texture_rect_region(tex, Rect2(0, 0, w, h), src)

		var dest_v: Variant = mm_data.get("dest", null)
		if typeof(dest_v) == TYPE_ARRAY and (dest_v as Array).size() >= 2:
			var d_arr: Array = dest_v
			var p_hero := Vector2(((hx_w - min_x) / span_x) * w, ((hy_w - min_y) / span_y) * h)
			var p_dest := Vector2(((float(d_arr[0]) - min_x) / span_x) * w, ((float(d_arr[1]) - min_y) / span_y) * h)
			draw_line(p_hero, p_dest, UIKit.COL_GOLD, 2.0)

		for p in UIKit.arr(mm_data, "portals"):
			var px := ((UIKit.f(p, "x") - min_x) / span_x) * w
			var py := ((UIKit.f(p, "y") - min_y) / span_y) * h
			if px >= 0 and py >= 0 and px <= w and py <= h:
				draw_circle(Vector2(px, py), 4.0, Color(0.29, 0.89, 0.96, 0.9))

		# NPCs with a task to take or finish are named, as on the desktop.
		var font := get_theme_default_font()
		for n in UIKit.arr(mm_data, "npcs"):
			if not show_entities or not UIKit.b(n, "hasTask"):
				continue
			var nx := ((UIKit.f(n, "x") - min_x) / span_x) * w
			var ny := ((UIKit.f(n, "y") - min_y) / span_y) * h
			if nx < 0 or ny < 0 or nx > w or ny > h:
				continue
			var text := UIKit.s(n, "name")
			var text_w := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, 11).x
			var at := Vector2(clampf(nx - text_w * 0.5, 1.0, maxf(1.0, w - text_w - 1.0)), maxf(12.0, ny - 5.0))
			draw_string_outline(font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, 3, Color.BLACK)
			draw_string(font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color(1.0, 0.95, 0.3))

		for d in UIKit.arr(mm_data, "dots"):
			var dx := ((UIKit.f(d, "x") - min_x) / span_x) * w
			var dy := ((UIKit.f(d, "y") - min_y) / span_y) * h
			if dx < -2 or dy < -2 or dx > w + 2 or dy > h + 2:
				continue
			var kind := UIKit.s(d, "kind")
			if not show_entities and kind != "teammate":
				continue
			var col := Color(1.0, 0.89, 0.37)
			if kind == "npc":
				col = Color(0.24, 0.94, 0.49)
			elif kind == "boss":
				col = Color(1.0, 0.36, 0.96)
			elif kind == "monster":
				col = Color(1.0, 0.30, 0.26)
			elif kind == "passive":
				col = Color(0.36, 0.66, 1.0)
			elif kind == "teammate":
				col = Color(0.78, 0.40, 1.0)
			draw_circle(Vector2(dx, dy), 3.5 if kind == "boss" else 2.5, col)

		var hpx := ((hx_w - min_x) / span_x) * w
		var hpy := ((hy_w - min_y) / span_y) * h
		draw_circle(Vector2(hpx, hpy), 4.5, UIKit.COL_GOLD)
		draw_circle(Vector2(hpx, hpy), 3.0, Color.WHITE)
		draw_rect(Rect2(0, 0, w, h), UIKit.COL_GOLD_DIM, false, 1.5)

class JoystickPad extends Control:
	var dragging: bool = false
	var touch_idx: int = -1
	var knob_offset := Vector2.ZERO
	var active_sector: int = -1
	var last_nx: int = 0
	var last_ny: int = 0
	var hold_timer: float = 0.0
	const MAX_TRAVEL := 56.0
	const DEADZONE_PX := 14.0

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
		var plate := BakedFace.find(self, "joystick", size, _paint_plate)
		if plate != null:
			BakedFace.draw(self, plate)
		else:
			_paint_plate(self)
		if active_sector >= 0:
			var dir_v := Vector2.from_angle(float(active_sector) * (PI * 0.25))
			draw_circle(c + dir_v * (r - 13.0), 5.5, UIKit.COL_GOLD)
		draw_circle(c + knob_offset, 30.0, Color(0.92, 0.78, 0.45, 0.88))
		draw_circle(c + knob_offset, 22.0, Color(1.0, 0.94, 0.76, 0.96))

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

var bridge: Node = null
var talk_idx: int = 0
var more_open: bool = false
var active_sheet_name: String = ""
var last_snap: Dictionary = {}

# Persistent HUD widgets updated in-place every snapshot delta (zero node churn!)
var status: HudStatus = null
var msg_log: HudLog = null
var net_lbl: Label = null
var tip_panel: Button = null
var tip_timer: float = 0.0
## Red counts: 邮件, 日常, and the arrow while it hides them.
var badges: Dictionary = {}
var map_pill_btn: Button = null
var reconnect_lbl: Label = null
var target_panel: PanelContainer = null
var target_lbl: Label = null
var target_hp_bar: ProgressBar = null
var minimap_canvas: MinimapCanvas = null
var minimap_btn: Button = null
## 小地图坐标显示: off leaves the name of the map on the key.
var show_position := true
var more_btn: RoundButton = null
var more_popover: Control = null
var fold_btn: RoundButton = null
var top_row: HBoxContainer = null
var item_btn: RoundButton = null
var has_quick_item := false
var mount_btn: RoundButton = null
var autoplay_btn: RoundButton = null
var auto_notice: Label = null
var revive_btn: Button = null
var cast_panel: PanelContainer = null
var cast_lbl: Label = null
var cast_bar: ProgressBar = null
var chat_pill_btn: Button = null
var pickup_btn: Button = null
var talk_btn: Button = null
var talk_cycle_btn: Button = null
var pot_btns: Array[Button] = []
var wheel: SkillWheel = null
var active_pickup_id: String = ""
var active_talk_id: String = ""
var active_pot_slots: Array[int] = [0, 1, 2, 3, 4]
const QUICK_ITEMS := 5
const TOP_D := 52.0
const KEY_D := 62.0
const MINIMAP_SIZE := Vector2(182, 112)

## 自定义按键布局: key -> movable Control, key -> its built-in offsets, and the
## offsets in force (saved in `user://hud_layout.cfg`, see HudLayoutEditor).
var layout_targets: Dictionary = {}
var layout_defaults: Dictionary = {}
var layout_offsets: Dictionary = {}
var layout_editor: HudLayoutEditor = null

func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_to_group("outer_hud")
	_build_static_hud()
	# Defaults are read after the first layout pass, when containers have sizes.
	_init_layout.call_deferred()

func _register_movable(key: String, ctrl: Control) -> void:
	layout_targets[key] = ctrl

func _init_layout() -> void:
	for k in layout_targets.keys():
		layout_defaults[k] = HudLayoutEditor.defaults_of(layout_targets[k])
	layout_offsets = HudLayoutEditor.load_saved()
	_apply_layout()

func _apply_layout() -> void:
	var bounds := get_viewport_rect()
	for k in layout_targets.keys():
		var off: Vector2 = layout_offsets.get(k, Vector2.ZERO)
		HudLayoutEditor.apply_offset(layout_targets[k], layout_defaults[k], off, bounds)
	UIKit.mark_dirty()

var layout_editing: bool:
	get:
		return layout_editor != null and is_instance_valid(layout_editor)

## Called through the "outer_hud" group from 系统设置.
func enter_layout_edit() -> void:
	if layout_editing or layout_defaults.is_empty():
		return
	set_more_open(false)
	layout_editor = HudLayoutEditor.new()
	add_child(layout_editor)
	layout_editor.begin(layout_targets, layout_defaults, layout_offsets)
	layout_editor.finished.connect(func() -> void:
		layout_offsets = HudLayoutEditor.load_saved()
		layout_editor = null
	)
	UIKit.mark_dirty()

func cancel_layout_edit() -> void:
	if layout_editing:
		layout_editor.cancel()

## 恢复默认布局 from 系统设置: forget the saved layout and move every key back.
func reset_layout() -> void:
	HudLayoutEditor.clear_saved()
	layout_offsets = {}
	_apply_layout()

func _build_static_hud() -> void:
	# 1. Top-left column: hero card, effects, pet, team
	status = HudStatus.new()
	status.bridge = bridge
	status.position = Vector2(14, 12)
	add_child(status)
	status.build()
	status.request_sheet.connect(func(v: Variant) -> void: request_sheet.emit(v))

	# The experience bar lies along the bottom edge.
	var exp_bar := status.build_exp_bar()
	exp_bar.anchor_top = 1.0
	exp_bar.anchor_right = 1.0
	exp_bar.anchor_bottom = 1.0
	exp_bar.offset_top = -HudStatus.BAR_H
	add_child(exp_bar)

	# 2. Top-Center Target HP Bar, tips and the 自动战斗中 notice
	var top_center := VBoxContainer.new()
	top_center.anchor_left = 0.5
	top_center.anchor_right = 0.5
	top_center.offset_left = -106
	top_center.offset_right = 106
	top_center.offset_top = 10
	top_center.add_theme_constant_override("separation", 5)
	top_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(top_center)

	reconnect_lbl = UIKit.label("", 12, Color(1.0, 0.72, 0.55))
	reconnect_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	reconnect_lbl.visible = false
	top_center.add_child(reconnect_lbl)

	target_panel = UIKit.card_panel(UIKit.COL_BG_CARD, Color(0.92, 0.34, 0.30, 0.6), 8, 8, 5, "hud.target")
	target_panel.visible = false
	target_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var tv := VBoxContainer.new()
	tv.add_theme_constant_override("separation", 3)
	target_lbl = UIKit.label("", 13, UIKit.COL_TEXT)
	target_hp_bar = UIKit.progress_bar(100, Color(0.92, 0.26, 0.22), 7.0)
	tv.add_child(target_lbl)
	tv.add_child(target_hp_bar)
	target_panel.add_child(tv)
	top_center.add_child(target_panel)

	tip_panel = UIKit.btn("", "hud.level_tip", "gold", 14, 44.0)
	tip_panel.visible = false
	tip_panel.pressed.connect(_close_tip)
	top_center.add_child(tip_panel)

	auto_notice = UIKit.label("", 17, UIKit.COL_GOLD, "hud.auto_notice")
	auto_notice.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	auto_notice.add_theme_color_override("font_outline_color", Color.BLACK)
	auto_notice.add_theme_constant_override("outline_size", 6)
	auto_notice.mouse_filter = Control.MOUSE_FILTER_IGNORE
	auto_notice.visible = false
	top_center.add_child(auto_notice)

	# 3. Top-Right: clock, place and minimap in the corner; left of them a row
	# of icons that the arrow folds away
	var mm_col := VBoxContainer.new()
	mm_col.anchor_left = 1.0
	mm_col.anchor_right = 1.0
	mm_col.offset_left = -12 - MINIMAP_SIZE.x
	mm_col.offset_right = -12
	mm_col.offset_top = 4
	mm_col.add_theme_constant_override("separation", 2)
	mm_col.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(mm_col)

	net_lbl = UIKit.label("", 10, UIKit.COL_TEXT, "hud.net")
	net_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	net_lbl.add_theme_color_override("font_outline_color", Color.BLACK)
	net_lbl.add_theme_constant_override("outline_size", 4)
	net_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	mm_col.add_child(net_lbl)

	map_pill_btn = UIKit.btn("杭州城", "hud.map_pill", "subtle", 13, 34.0)
	map_pill_btn.clip_text = true
	map_pill_btn.add_theme_color_override("font_color", UIKit.COL_GOLD)
	map_pill_btn.pressed.connect(func() -> void: request_sheet.emit("map"))
	mm_col.add_child(map_pill_btn)

	var mm_btn := UIKit.btn("", "hud.minimap", "default", 12, MINIMAP_SIZE.y)
	mm_btn.custom_minimum_size = MINIMAP_SIZE
	mm_btn.pressed.connect(func() -> void: request_sheet.emit("map"))
	mm_col.add_child(mm_btn)
	minimap_btn = mm_btn

	minimap_canvas = MinimapCanvas.new()
	minimap_canvas.bridge = bridge
	minimap_canvas.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mm_btn.add_child(minimap_canvas)

	fold_btn = RoundButton.new().setup(42.0, "", "hud.top_fold", false, 14).with_glyph("right")
	fold_btn.anchor_left = 1.0
	fold_btn.anchor_right = 1.0
	fold_btn.offset_left = -60 - MINIMAP_SIZE.x
	fold_btn.offset_right = -18 - MINIMAP_SIZE.x
	fold_btn.offset_top = 14
	fold_btn.offset_bottom = 56
	fold_btn.pressed.connect(_toggle_top_row)
	add_child(fold_btn)
	_add_badge("more", fold_btn)

	top_row = HBoxContainer.new()
	top_row.anchor_left = 1.0
	top_row.anchor_right = 1.0
	top_row.offset_left = -360 - MINIMAP_SIZE.x
	top_row.offset_right = -66 - MINIMAP_SIZE.x
	top_row.offset_top = 8
	top_row.alignment = BoxContainer.ALIGNMENT_END
	top_row.add_theme_constant_override("separation", 5)
	top_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(top_row)
	for e in [
		["ranking", "排行", "podium"],
		["mail", "邮件", "letter"],
		["vending", "市集", "stall"],
		["shop_cash", "商城", "ingot"],
		["activity", "日常", "gift"],
	]:
		var tb := _window_key(e[0], e[1], "more.%s" % e[0], e[2], TOP_D)
		top_row.add_child(tb)
		if e[0] in ["mail", "activity"]:
			_add_badge(e[0], tb)

	# 4. Bottom-Left Large 8-Way Directional Pad; 骑乘 left of the wheel
	var joy := JoystickPad.new()
	joy.anchor_top = 1.0
	joy.anchor_bottom = 1.0
	joy.offset_left = 18
	joy.offset_right = 202
	joy.offset_top = -204
	joy.offset_bottom = -20
	UIKit.tag_hud(joy, "hud.joystick")
	add_child(joy)
	_register_movable("joystick", joy)

	mount_btn = RoundButton.new().setup(60.0, "骑乘", "hud.mount", false, 14).with_glyph("horseshoe")
	mount_btn.anchor_left = 1.0
	mount_btn.anchor_right = 1.0
	mount_btn.anchor_top = 1.0
	mount_btn.anchor_bottom = 1.0
	mount_btn.offset_left = -365
	mount_btn.offset_right = -305
	mount_btn.offset_top = -78
	mount_btn.offset_bottom = -18
	mount_btn.pressed.connect(func() -> void: UIKit.act("mount"))
	add_child(mount_btn)
	_register_movable("left_utils", mount_btn)

	# 5. Bottom middle: messages above the chat key on the left; revive and the
	# cast bar between them and the wheel
	var bot_center := VBoxContainer.new()
	bot_center.anchor_left = 1.0
	bot_center.anchor_right = 1.0
	bot_center.anchor_top = 1.0
	bot_center.anchor_bottom = 1.0
	bot_center.offset_left = -612
	bot_center.offset_right = -372
	bot_center.offset_top = -142
	bot_center.offset_bottom = -20
	bot_center.alignment = BoxContainer.ALIGNMENT_END
	bot_center.add_theme_constant_override("separation", 6)
	bot_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(bot_center)

	revive_btn = UIKit.btn("✦ 回城复活", "hud.revive", "danger", 17, 52.0)
	revive_btn.visible = false
	revive_btn.pressed.connect(func() -> void: UIKit.act("revive"))
	bot_center.add_child(revive_btn)

	cast_panel = UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 8, 10, 5)
	cast_panel.visible = false
	cast_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var cv := VBoxContainer.new()
	cv.add_theme_constant_override("separation", 3)
	cast_lbl = UIKit.label("", 13, UIKit.COL_GOLD)
	cast_bar = UIKit.progress_bar(0, UIKit.COL_GOLD, 6.0)
	cv.add_child(cast_lbl)
	cv.add_child(cast_bar)
	cast_panel.add_child(cv)
	bot_center.add_child(cast_panel)

	chat_pill_btn = UIKit.btn("💬 点击发言", "hud.chat_pill", "subtle", 13, 40.0)
	chat_pill_btn.clip_text = true
	chat_pill_btn.pressed.connect(func() -> void: request_sheet.emit("chat"))
	var chat_col := VBoxContainer.new()
	chat_col.anchor_top = 1.0
	chat_col.anchor_bottom = 1.0
	chat_col.offset_left = 296
	chat_col.offset_right = 664
	chat_col.offset_top = -224
	chat_col.offset_bottom = -20
	chat_col.alignment = BoxContainer.ALIGNMENT_END
	chat_col.add_theme_constant_override("separation", 4)
	chat_col.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(chat_col)
	msg_log = HudLog.new()
	chat_col.add_child(msg_log)
	chat_col.add_child(chat_pill_btn)

	# 6. Bottom-Right Round Skill Wheel (SkillWheel) + Quick Items + Contextual Talk/Pickup
	wheel = SkillWheel.new()
	wheel.bridge = bridge
	wheel.anchor_left = 1.0
	wheel.anchor_right = 1.0
	wheel.anchor_top = 1.0
	wheel.anchor_bottom = 1.0
	wheel.offset_left = -14 - SkillWheel.WHEEL_SIZE.x
	wheel.offset_right = -14
	wheel.offset_top = -20 - SkillWheel.WHEEL_SIZE.y
	wheel.offset_bottom = -20
	add_child(wheel)
	wheel.build()
	wheel.open_skills_requested.connect(func() -> void: request_sheet.emit("skills"))
	var wheel_keys := wheel.movables()
	for k in wheel_keys.keys():
		_register_movable(k, wheel_keys[k])

	# Four keys above the wheel: 背包 | 切换, 手动/自动 | the first quick item
	var bag_btn := _window_key("bag", "背包", "menu.inventory", "bag", KEY_D)
	bag_btn.set_center(Vector2(319, 17))
	wheel.add_child(bag_btn)
	_register_movable("bag", bag_btn)
	more_btn = RoundButton.new().setup(KEY_D, "", "menu.more", false, 14).with_glyph("clover")
	more_btn.set_center(Vector2(394, 17))
	more_btn.pressed.connect(func() -> void: toggle_more_requested.emit())
	wheel.add_child(more_btn)
	_register_movable("switch", more_btn)
	autoplay_btn = RoundButton.new().setup(KEY_D, "手动", "hud.autoplay", false, 14).with_glyph("hand")
	autoplay_btn.set_center(Vector2(319, 90))
	autoplay_btn.pressed.connect(func() -> void: UIKit.act("autoplay"))
	wheel.add_child(autoplay_btn)
	_register_movable("autoplay", autoplay_btn)

	# 切换 puts these in the place of 攻击 and the skills
	more_popover = Control.new()
	more_popover.position = Vector2(220, 132)
	more_popover.size = Vector2(208, 202)
	more_popover.mouse_filter = Control.MOUSE_FILTER_IGNORE
	more_popover.visible = false
	UIKit.tag_hud(more_popover, "hud.more_popover")
	wheel.add_child(more_popover)
	var entries := [
		["character", "角色", "menu.character", "person"],
		["skills", "武学", "menu.skill", "book"],
		["tasks", "任务", "menu.task", "scroll"],
		["assistant", "助手", "more.assistant", "gourd"],
		["guild", "帮派", "more.guild", "flag"],
		["social", "社交", "more.social", "people"],
		["craft", "工坊", "more.craft", "hammer"],
		["log", "日志", "more.log", "list"],
		["settings", "设置", "more.settings", "gear"],
	]
	for k in range(entries.size()):
		var e: Array = entries[k]
		var ek := _window_key(e[0], e[1], e[2], e[3], KEY_D)
		ek.set_center(Vector2(34 + 70 * (k % 3), 33 + 68 * (k / 3)))
		more_popover.add_child(ek)

	# Quick items after the first (top-left of the wheel box)
	var pots_row := GridContainer.new()
	pots_row.columns = 3
	pots_row.position = Vector2(6, 10)
	pots_row.add_theme_constant_override("h_separation", 6)
	pots_row.add_theme_constant_override("v_separation", 6)
	pots_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	wheel.add_child(pots_row)
	_register_movable("items", pots_row)

	pot_btns.clear()
	for pi in range(QUICK_ITEMS):
		if pi == 0:
			item_btn = RoundButton.new().setup(KEY_D, "", "hud.item.0", false, 13).with_glyph("potion")
			item_btn.set_center(Vector2(394, 90))
			item_btn.pressed.connect(func() -> void:
				if has_quick_item:
					UIKit.act("quick_item", "", active_pot_slots[0])
				else:
					request_sheet.emit("bag")
			)
			wheel.add_child(item_btn)
			_register_movable("item", item_btn)
			pot_btns.append(item_btn)
			continue
		var pb := UIKit.btn("", "hud.item.%d" % pi, "default", 13, 48.0)
		pb.custom_minimum_size = Vector2(58, 48)
		pb.visible = false
		var ptr := TextureRect.new()
		ptr.name = "SlotIcon"
		ptr.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		ptr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		ptr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		ptr.mouse_filter = Control.MOUSE_FILTER_IGNORE
		ptr.modulate = Color(1.0, 1.0, 1.0, 0.42)
		pb.add_child(ptr)
		var cap_pi := pi
		pb.pressed.connect(func() -> void:
			UIKit.act("quick_item", "", active_pot_slots[cap_pi])
		)
		pots_row.add_child(pb)
		pot_btns.append(pb)

	# Contextual Pickup & Talk (left of the wheel, clear of the arcs)
	var ctx_col := VBoxContainer.new()
	ctx_col.position = Vector2(-176, 74)
	ctx_col.add_theme_constant_override("separation", 6)
	ctx_col.mouse_filter = Control.MOUSE_FILTER_IGNORE
	wheel.add_child(ctx_col)
	_register_movable("context", ctx_col)

	pickup_btn = UIKit.btn("✨ 拾取", "hud.pickup", "gold", 15, 48.0)
	pickup_btn.visible = false
	pickup_btn.pressed.connect(func() -> void:
		if active_pickup_id != "":
			UIKit.act("interact", active_pickup_id)
	)
	ctx_col.add_child(pickup_btn)

	var talk_row := HBoxContainer.new()
	talk_row.add_theme_constant_override("separation", 6)
	talk_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	ctx_col.add_child(talk_row)

	talk_btn = UIKit.btn("💬 对话", "hud.talk", "jade", 15, 48.0)
	talk_btn.visible = false
	talk_btn.pressed.connect(func() -> void:
		if active_talk_id != "":
			UIKit.act("interact", active_talk_id)
	)
	talk_row.add_child(talk_btn)

	talk_cycle_btn = UIKit.btn("换", "hud.talk_cycle", "default", 14, 48.0)
	talk_cycle_btn.custom_minimum_size = Vector2(48, 48)
	talk_cycle_btn.visible = false
	talk_cycle_btn.pressed.connect(func() -> void:
		talk_idx += 1
		if not last_snap.is_empty():
			sync_hud(last_snap, active_sheet_name)
		UIKit.mark_dirty()
	)
	talk_row.add_child(talk_cycle_btn)

## A round icon key that opens a window, and closes it again.
func _window_key(sheet: String, text: String, hud_id: String, icon: String, diameter: float) -> RoundButton:
	var key := RoundButton.new().setup(diameter, text, hud_id, false, 13).with_glyph(icon)
	key.pressed.connect(func() -> void:
		set_more_open(false)
		_open_window(sheet)
	)
	return key

func _open_window(sheet: String) -> void:
	if active_sheet_name == sheet:
		request_sheet.emit(null)
		return
	match sheet:
		"shop_cash":
			UIKit.act("open_cash_shop")
			return
		"vending":
			UIKit.act("vending_open_seller")
		"log":
			UIKit.act("log_open")
		"mail":
			UIKit.act("mail_open")
		"ranking":
			UIKit.act("ranking_open", "", 0)
		"activity":
			UIKit.act("activity_open")
	request_sheet.emit(sheet)

func _toggle_top_row() -> void:
	top_row.visible = not top_row.visible
	fold_btn.with_glyph("right" if top_row.visible else "left")
	_sync_badges(last_snap)
	UIKit.mark_dirty()

func _add_badge(key: String, host: Button) -> void:
	var lbl := UIKit.label("", 10, Color.WHITE)
	lbl.add_theme_stylebox_override("normal", UIKit.style_box(Color(0.86, 0.12, 0.12), Color.WHITE, 9, 1, 5, 0))
	lbl.anchor_left = 1.0
	lbl.anchor_right = 1.0
	lbl.grow_horizontal = Control.GROW_DIRECTION_BEGIN
	lbl.offset_right = 4
	lbl.offset_top = -7
	lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	lbl.visible = false
	UIKit.tag_hud(lbl, "hud.badge.%s" % key)
	host.add_child(lbl)
	badges[key] = lbl

func _set_badge(key: String, count: int) -> void:
	var lbl: Label = badges[key]
	lbl.text = str(count) if count < 100 else "99+"
	if lbl.visible != (count > 0):
		lbl.visible = count > 0
		UIKit.mark_dirty()

func _sync_badges(snap: Dictionary) -> void:
	var mail := UIKit.i(UIKit.dict(snap, "mailbox"), "badge")
	var daily := UIKit.i(snap, "activityBadge")
	_set_badge("mail", mail)
	_set_badge("activity", daily)
	# The arrow shows the count only while it hides the icons.
	_set_badge("more", 0 if top_row.visible else mail + daily)

func _sync_net(hud: Dictionary) -> void:
	var now := Time.get_time_dict_from_system()
	var text := "%02d:%02d" % [int(now["hour"]), int(now["minute"])]
	var ping := UIKit.i(hud, "pingMs", -1)
	if ping >= 0:
		text += "  %dms" % ping
	net_lbl.text = text
	UIKit.tint(net_lbl, "font_color", UIKit.COL_DANGER if ping >= 300 else UIKit.COL_TEXT)

## 自动 has to be plain to see: nobody should wonder why the character walks off.
func _sync_auto_notice(fighting: bool, guide: Dictionary) -> void:
	var text := ""
	if UIKit.b(guide, "auto"):
		text = "等你来做这一步" if UIKit.b(guide, "waiting") else "自动任务中"
	elif UIKit.b(guide, "active"):
		text = "自动寻路中"
	elif fighting:
		text = "自动战斗中"
	if auto_notice.text != text:
		auto_notice.text = text
		auto_notice.visible = text != ""
		UIKit.mark_dirty()

func _sync_tip(text: String) -> void:
	if text != "" and tip_panel.text != text:
		tip_timer = 10.0
	tip_panel.text = text
	if tip_panel.visible != (text != ""):
		tip_panel.visible = text != ""
		UIKit.mark_dirty()

func _close_tip() -> void:
	tip_timer = 0.0
	UIKit.act("level_tip_close")

func _process(delta: float) -> void:
	if tip_timer > 0.0:
		tip_timer -= delta
		if tip_timer <= 0.0:
			_close_tip()

func set_more_open(v: bool) -> void:
	if more_open != v:
		more_open = v
		if more_popover != null:
			more_popover.visible = v
			wheel.set_menu_open(v)
			more_btn.gold = v
			more_btn.queue_redraw()
		UIKit.mark_dirty()

func _relabel(key: Button, text: String) -> void:
	if key.text != text:
		key.text = text
		key.queue_redraw()

## The switches of 系统设置 that change the HUD (`settings.look`).
func apply_look(look: Dictionary) -> void:
	if minimap_btn == null:
		return
	minimap_btn.visible = UIKit.b(look, "minimap", true)
	minimap_canvas.show_entities = UIKit.b(look, "minimapNpcs", true)
	show_position = UIKit.b(look, "minimapCoords", true)
	msg_log.show_background(UIKit.b(look, "chatBackground", true))
	synced_at_ms = -FULL_SYNC_MS
	UIKit.mark_dirty()

## What the HUD shows outside the minimap.
const HUD_KEYS: Array[String] = [
	"hero", "hud", "guide", "target", "cast", "interact", "quickSkills", "quickItems",
	"mailbox", "activityBadge", "convo",
]
## A picture still loading at one sync is there at a later one.
const FULL_SYNC_MS := 1000
var synced_at_ms: int = 0

func _hud_changed(snap: Dictionary, delta: Dictionary) -> bool:
	if delta.is_empty():
		return true
	if UIKit.s(snap, "reconnectMsg") != reconnect_lbl.text:
		return true
	return HUD_KEYS.any(func(key: String) -> bool: return delta.has(key))

## `delta`: the sections that changed; empty for all of them.
func sync_hud(snap: Dictionary, cur_sheet: String, delta: Dictionary = {}) -> void:
	last_snap = snap
	active_sheet_name = cur_sheet
	if minimap_canvas != null:
		minimap_canvas.bridge = bridge
		minimap_canvas.mm_data = UIKit.dict(snap, "minimap")
		minimap_canvas.queue_redraw()
	var now := Time.get_ticks_msec()
	if now - synced_at_ms >= FULL_SYNC_MS:
		delta = {}
	if delta.is_empty():
		synced_at_ms = now
	if not _hud_changed(snap, delta):
		return

	var hero := UIKit.dict(snap, "hero")
	var hud := UIKit.dict(snap, "hud")
	status.bridge = bridge
	status.sync(hero, hud)
	if delta.is_empty() or delta.has("hud") or delta.has("guide"):
		msg_log.sync(UIKit.dict(hud, "log"))
		status.tracker.sync(UIKit.dict(hud, "tracker"), UIKit.dict(snap, "guide"))
	_sync_net(hud)
	_sync_tip(UIKit.s(hud, "levelTip"))
	_sync_badges(snap)
	if not hero.is_empty():
		var place := UIKit.s(hero, "map", "杭州城")
		map_pill_btn.text = UIKit.s(hero, "posLabel", place) if show_position else place

		var mounted := UIKit.b(hero, "mount", false)
		_relabel(mount_btn, "下马" if mounted else "骑乘")
		var ap := UIKit.b(hero, "autoplay", false)
		if autoplay_btn.gold != ap:
			autoplay_btn.gold = ap
			UIKit.mark_dirty()
		autoplay_btn.glyph = "auto" if ap else "hand"
		_relabel(autoplay_btn, "自动" if ap else "手动")
		_sync_auto_notice(ap, UIKit.dict(snap, "guide"))

		var dead := UIKit.b(hero, "dead", false) and not UIKit.has_dict(snap, "convo")
		if revive_btn.visible != dead:
			revive_btn.visible = dead
			UIKit.mark_dirty()

	var rmsg := UIKit.s(snap, "reconnectMsg", "")
	reconnect_lbl.visible = (rmsg != "")
	reconnect_lbl.text = rmsg

	var tgt := UIKit.dict(snap, "target")
	var show_tgt := not tgt.is_empty() and UIKit.i(tgt, "level", 0) > 0
	target_panel.visible = show_tgt
	if show_tgt:
		target_lbl.text = "%s%s  Lv.%d" % [
			"★ " if UIKit.b(tgt, "boss") else "",
			UIKit.s(tgt, "name"),
			UIKit.i(tgt, "level"),
		]
		target_hp_bar.value = clampf(UIKit.f(tgt, "hpPct", 100.0), 0.0, 100.0)

	var cast_d := UIKit.dict(snap, "cast")
	cast_panel.visible = not cast_d.is_empty()
	if not cast_d.is_empty():
		cast_lbl.text = UIKit.s(cast_d, "name")
		cast_bar.value = clampf(UIKit.f(cast_d, "pct", 0.0), 0.0, 100.0)

	# Contextual Pickup & Talk
	var inter := UIKit.dict(snap, "interact")
	var pick_d := UIKit.dict(inter, "pickup")
	var has_pick := not pick_d.is_empty()
	if pickup_btn.visible != has_pick:
		pickup_btn.visible = has_pick
		UIKit.mark_dirty()
	if has_pick:
		active_pickup_id = UIKit.s(pick_d, "id")
		pickup_btn.text = "✨ 拾取 %s" % UIKit.s(pick_d, "name").substr(0, 4)
	else:
		active_pickup_id = ""

	var talks := UIKit.arr(inter, "talk")
	var has_talk := not talks.is_empty()
	if talk_btn.visible != has_talk:
		talk_btn.visible = has_talk
		UIKit.mark_dirty()
	talk_cycle_btn.visible = talks.size() > 1
	if has_talk:
		var t_entry: Dictionary = talks[talk_idx % talks.size()]
		active_talk_id = UIKit.s(t_entry, "id")
		talk_btn.text = "💬 %s·%s" % [UIKit.s(t_entry, "label", "对话"), UIKit.s(t_entry, "name").substr(0, 4)]
	else:
		active_talk_id = ""

	if delta.is_empty() or delta.has("quickItems") or delta.has("quickSkills"):
		_sync_quick_keys(snap)

func _sync_quick_keys(snap: Dictionary) -> void:
	# Quick Items (`hud.item.<slot>`)
	var q_items := UIKit.arr(snap, "quickItems")
	var occ: Array = []
	for idx in range(q_items.size()):
		if typeof(q_items[idx]) == TYPE_DICTIONARY:
			occ.append({"slot": idx, "it": q_items[idx]})
	has_quick_item = not occ.is_empty()
	if has_quick_item:
		active_pot_slots[0] = occ[0]["slot"]
		var first: Dictionary = occ[0]["it"]
		UIKit.tag_hud(item_btn, "hud.item.%d" % active_pot_slots[0])
		item_btn.text = "×%d" % UIKit.i(first, "qty", 1)
		var first_icon := UIKit.s(first, "icon")
		item_btn.icon_tex = bridge.get_texture(first_icon) if bridge != null and first_icon != "" else null
	else:
		UIKit.tag_hud(item_btn, "hud.item.none")
		item_btn.text = ""
		item_btn.icon_tex = null
	item_btn.queue_redraw()
	for pi in range(1, QUICK_ITEMS):
		var pb := pot_btns[pi]
		var ptr := pb.get_node_or_null("SlotIcon") as TextureRect
		if pi < occ.size():
			var sl: int = occ[pi]["slot"]
			var it_d: Dictionary = occ[pi]["it"]
			active_pot_slots[pi] = sl
			UIKit.tag_hud(pb, "hud.item.%d" % sl)
			pb.text = "%s\n×%d" % [UIKit.s(it_d, "name").substr(0, 2), UIKit.i(it_d, "qty", 1)]
			if ptr != null and bridge != null:
				var ic_ref := UIKit.s(it_d, "icon")
				ptr.texture = bridge.get_texture(ic_ref) if ic_ref != "" else null
			if not pb.visible:
				pb.visible = true
				UIKit.mark_dirty()
		else:
			if ptr != null:
				ptr.texture = null
			if pb.visible:
				pb.visible = false
				UIKit.mark_dirty()

	# Quick Skills (`hud.skill.0..3`, round keys with cooldown sweeps)
	wheel.bridge = bridge
	wheel.sync_skills(UIKit.arr(snap, "quickSkills"))
