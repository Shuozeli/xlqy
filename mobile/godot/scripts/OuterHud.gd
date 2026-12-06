class_name OuterHud
extends Control

signal request_sheet(sheet_name: Variant)
signal toggle_more_requested()

class MinimapCanvas extends Control:
	var bridge: Node = null
	var mm_data: Dictionary = {}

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
		var half := view_world * 0.5
		var min_x := clampf(hx_w - half, 0.0, maxf(0.0, ww - view_world))
		var min_y := clampf(hy_w - half, 0.0, maxf(0.0, wh - view_world))
		var span_x := minf(ww, view_world)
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

		for d in UIKit.arr(mm_data, "dots"):
			var dx := ((UIKit.f(d, "x") - min_x) / span_x) * w
			var dy := ((UIKit.f(d, "y") - min_y) / span_y) * h
			if dx < -2 or dy < -2 or dx > w + 2 or dy > h + 2:
				continue
			var kind := UIKit.s(d, "kind")
			var col := Color(1.0, 0.89, 0.37)
			if kind == "npc":
				col = Color(0.24, 0.94, 0.49)
			elif kind == "boss":
				col = Color(1.0, 0.36, 0.96)
			elif kind == "monster":
				col = Color(1.0, 0.30, 0.26)
			elif kind == "passive":
				col = Color(0.36, 0.66, 1.0)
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
		draw_circle(c, r, Color(0.055, 0.085, 0.125, 0.68))
		draw_arc(c, r, 0.0, TAU, 48, UIKit.COL_GOLD_DIM, 2.2)
		draw_arc(c, 26.0, 0.0, TAU, 32, Color(1, 1, 1, 0.14), 1.2)
		# Draw 8-directional guide spokes + perimeter direction markers
		for s in range(8):
			var ang := float(s) * (PI * 0.25)
			var dir_v := Vector2(cos(ang), sin(ang))
			var boundary_ang := ang + PI * 0.125
			var b_v := Vector2(cos(boundary_ang), sin(boundary_ang))
			draw_line(c + b_v * 26.0, c + b_v * (r - 4.0), Color(1, 1, 1, 0.08), 1.0)
			var is_act := (s == active_sector)
			var marker_col := UIKit.COL_GOLD if is_act else (Color(0.92, 0.84, 0.62, 0.55) if (s % 2 == 0) else Color(0.75, 0.80, 0.86, 0.34))
			var marker_r := 5.5 if is_act else (4.0 if (s % 2 == 0) else 2.8)
			draw_circle(c + dir_v * (r - 13.0), marker_r, marker_col)
		draw_circle(c + knob_offset, 30.0, Color(0.92, 0.78, 0.45, 0.88))
		draw_circle(c + knob_offset, 22.0, Color(1.0, 0.94, 0.76, 0.96))

var bridge: Node = null
var skill_page: int = 0
var talk_idx: int = 0
var more_open: bool = false
var active_sheet_name: String = ""
var last_snap: Dictionary = {}

# Persistent HUD widgets updated in-place every snapshot delta (zero node churn!)
var hero_name_lbl: Label = null
var hero_lv_lbl: Label = null
var hero_pk_lbl: Label = null
var hp_bar: ProgressBar = null
var mp_bar: ProgressBar = null
var exp_bar: ProgressBar = null
var map_pill_btn: Button = null
var reconnect_lbl: Label = null
var target_panel: PanelContainer = null
var target_lbl: Label = null
var target_hp_bar: ProgressBar = null
var minimap_canvas: MinimapCanvas = null
var more_btn: Button = null
var more_popover: PanelContainer = null
var mount_btn: Button = null
var autoplay_btn: Button = null
var revive_btn: Button = null
var cast_panel: PanelContainer = null
var cast_lbl: Label = null
var cast_bar: ProgressBar = null
var chat_pill_btn: Button = null
var pickup_btn: Button = null
var talk_btn: Button = null
var talk_cycle_btn: Button = null
var pot_btns: Array[Button] = []
var skill_page_btn: Button = null
var skill_btns: Array[Button] = []
var active_pickup_id: String = ""
var active_talk_id: String = ""
var active_pot_slots: Array[int] = [0, 1, 2]

const SKILL_ARC_POSITIONS := [
	Vector2(184, 222),
	Vector2(204, 146),
	Vector2(260, 90),
	Vector2(336, 70),
]

func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_build_static_hud()

func _build_static_hud() -> void:
	# 1. Top-Left Hero Capsule
	var hero_card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 10, 10, 7, "hud.hero")
	hero_card.position = Vector2(14, 12)
	hero_card.custom_minimum_size = Vector2(196, 66)
	hero_card.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			request_sheet.emit("character")
			hero_card.accept_event()
	)
	add_child(hero_card)

	var h_row := HBoxContainer.new()
	h_row.add_theme_constant_override("separation", 8)
	h_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	hero_card.add_child(h_row)

	hero_lv_lbl = UIKit.label("Lv.1", 14, UIKit.COL_GOLD)
	hero_lv_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	h_row.add_child(hero_lv_lbl)

	var bars_v := VBoxContainer.new()
	bars_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bars_v.add_theme_constant_override("separation", 3)
	bars_v.mouse_filter = Control.MOUSE_FILTER_IGNORE
	h_row.add_child(bars_v)

	var name_r := HBoxContainer.new()
	name_r.mouse_filter = Control.MOUSE_FILTER_IGNORE
	hero_name_lbl = UIKit.label("侠客", 13, UIKit.COL_TEXT)
	hero_name_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	hero_name_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	hero_pk_lbl = UIKit.label("和", 11, UIKit.COL_GOLD)
	hero_pk_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	name_r.add_child(hero_name_lbl)
	name_r.add_child(hero_pk_lbl)
	bars_v.add_child(name_r)

	hp_bar = UIKit.progress_bar(100, Color(0.88, 0.24, 0.22), 7.0)
	mp_bar = UIKit.progress_bar(100, Color(0.22, 0.54, 0.94), 6.0)
	exp_bar = UIKit.progress_bar(0, UIKit.COL_GOLD, 4.0)
	bars_v.add_child(hp_bar)
	bars_v.add_child(mp_bar)
	bars_v.add_child(exp_bar)

	# 2. Top-Center Map Pill + Target HP Bar
	var top_center := VBoxContainer.new()
	top_center.anchor_left = 0.5
	top_center.anchor_right = 0.5
	top_center.offset_left = -132
	top_center.offset_right = 132
	top_center.offset_top = 10
	top_center.add_theme_constant_override("separation", 5)
	top_center.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(top_center)

	map_pill_btn = UIKit.btn("◈ 杭州城", "hud.map_pill", "default", 15, 44.0)
	map_pill_btn.pressed.connect(func() -> void: request_sheet.emit("map"))
	top_center.add_child(map_pill_btn)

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

	# 3. Top-Right Core Nav Bar + Minimap + More Popover
	var top_right := VBoxContainer.new()
	top_right.anchor_left = 1.0
	top_right.anchor_right = 1.0
	top_right.offset_left = -470
	top_right.offset_right = -12
	top_right.offset_top = 10
	top_right.offset_bottom = 210
	top_right.add_theme_constant_override("separation", 6)
	top_right.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(top_right)

	var nav_bar := HBoxContainer.new()
	nav_bar.alignment = BoxContainer.ALIGNMENT_END
	nav_bar.add_theme_constant_override("separation", 7)
	nav_bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	top_right.add_child(nav_bar)

	var nav_defs := [
		["bag", "背包", "menu.inventory"],
		["character", "角色", "menu.character"],
		["skills", "武学", "menu.skill"],
		["tasks", "任务", "menu.task"],
	]
	for nd in nav_defs:
		var s_key: String = nd[0]
		var nb := UIKit.btn(nd[1], nd[2], "default", 16, 48.0)
		nb.custom_minimum_size = Vector2(80, 48)
		nb.pressed.connect(func() -> void:
			request_sheet.emit(null if active_sheet_name == s_key else s_key)
		)
		nav_bar.add_child(nb)

	more_btn = UIKit.btn("≡ 菜单", "menu.more", "default", 16, 48.0)
	more_btn.custom_minimum_size = Vector2(92, 48)
	more_btn.pressed.connect(func() -> void: toggle_more_requested.emit())
	nav_bar.add_child(more_btn)

	var mm_wrap := HBoxContainer.new()
	mm_wrap.alignment = BoxContainer.ALIGNMENT_END
	mm_wrap.mouse_filter = Control.MOUSE_FILTER_IGNORE
	top_right.add_child(mm_wrap)

	var mm_btn := UIKit.btn("", "hud.minimap", "default", 12, 132.0)
	mm_btn.custom_minimum_size = Vector2(132, 132)
	mm_btn.pressed.connect(func() -> void: request_sheet.emit("map"))
	mm_wrap.add_child(mm_btn)

	minimap_canvas = MinimapCanvas.new()
	minimap_canvas.bridge = bridge
	minimap_canvas.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mm_btn.add_child(minimap_canvas)

	more_popover = UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 12, 12, "hud.more_popover")
	more_popover.anchor_left = 1.0
	more_popover.anchor_right = 1.0
	more_popover.offset_left = -516
	more_popover.offset_right = -152
	more_popover.offset_top = 64
	more_popover.visible = false
	add_child(more_popover)

	var more_grid := GridContainer.new()
	more_grid.columns = 3
	more_grid.add_theme_constant_override("h_separation", 8)
	more_grid.add_theme_constant_override("v_separation", 8)
	more_popover.add_child(more_grid)

	var more_items := [
		["craft", "神兵工坊"],
		["social", "社交组队"],
		["guild", "帮派宗门"],
		["vending", "摆摊市集"],
		["activity", "日常福利"],
		["mail", "飞鸽传书"],
		["shop_cash", "藏珍商城"],
		["assistant", "仙侣助手"],
		["ranking", "风云排行"],
		["log", "江湖日志"],
		["settings", "系统设置"],
	]
	for mi in more_items:
		var mid: String = mi[0]
		var mb := UIKit.btn(mi[1], "more.%s" % mid, "default", 15, 48.0)
		mb.custom_minimum_size = Vector2(108, 48)
		mb.pressed.connect(func() -> void:
			set_more_open(false)
			if mid == "shop_cash":
				UIKit.act("open_cash_shop")
			elif mid == "vending":
				UIKit.act("vending_open_seller")
				request_sheet.emit("vending")
			elif mid == "log":
				UIKit.act("log_open")
				request_sheet.emit("log")
			elif mid == "mail":
				UIKit.act("mail_open")
				request_sheet.emit("mail")
			elif mid == "ranking":
				UIKit.act("ranking_open", "", 0)
				request_sheet.emit("ranking")
			elif mid == "activity":
				UIKit.act("activity_open")
				request_sheet.emit("activity")
			else:
				request_sheet.emit(mid)
		)
		more_grid.add_child(mb)

	# 4. Bottom-Left Large 8-Way Directional Pad + Mount & Autoplay
	var joy := JoystickPad.new()
	joy.anchor_top = 1.0
	joy.anchor_bottom = 1.0
	joy.offset_left = 18
	joy.offset_right = 202
	joy.offset_top = -198
	joy.offset_bottom = -14
	UIKit.tag_hud(joy, "hud.joystick")
	add_child(joy)

	var left_utils := VBoxContainer.new()
	left_utils.anchor_top = 1.0
	left_utils.anchor_bottom = 1.0
	left_utils.offset_left = 214
	left_utils.offset_right = 300
	left_utils.offset_top = -134
	left_utils.offset_bottom = -18
	left_utils.add_theme_constant_override("separation", 10)
	add_child(left_utils)

	mount_btn = UIKit.btn("骑乘", "hud.mount", "default", 16, 52.0)
	mount_btn.custom_minimum_size = Vector2(86, 52)
	mount_btn.pressed.connect(func() -> void: UIKit.act("mount"))
	left_utils.add_child(mount_btn)

	autoplay_btn = UIKit.btn("挂机", "hud.autoplay", "default", 16, 52.0)
	autoplay_btn.custom_minimum_size = Vector2(86, 52)
	autoplay_btn.pressed.connect(func() -> void: UIKit.act("autoplay"))
	left_utils.add_child(autoplay_btn)

	# 5. Bottom-Center Revive + Cast Bar + Compact Chat Pill
	var bot_center := VBoxContainer.new()
	bot_center.anchor_left = 0.5
	bot_center.anchor_right = 0.5
	bot_center.anchor_top = 1.0
	bot_center.anchor_bottom = 1.0
	bot_center.offset_left = -155
	bot_center.offset_right = 155
	bot_center.offset_top = -134
	bot_center.offset_bottom = -12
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

	chat_pill_btn = UIKit.btn("💬 点击发言 · 畅聊江湖", "hud.chat_pill", "default", 14, 44.0)
	chat_pill_btn.clip_text = true
	chat_pill_btn.pressed.connect(func() -> void: request_sheet.emit("chat"))
	bot_center.add_child(chat_pill_btn)

	# 6. Bottom-Right Enlarged Radial Combat Cluster + Quick Pots + Contextual Talk/Pickup
	var cluster := Control.new()
	cluster.anchor_left = 1.0
	cluster.anchor_right = 1.0
	cluster.anchor_top = 1.0
	cluster.anchor_bottom = 1.0
	cluster.offset_left = -420
	cluster.offset_right = -14
	cluster.offset_top = -310
	cluster.offset_bottom = -12
	cluster.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(cluster)

	# Quick Potions + Target Cycle + Skill Page (top row of cluster, y=10..58)
	var pots_row := HBoxContainer.new()
	pots_row.position = Vector2(6, 10)
	pots_row.add_theme_constant_override("separation", 6)
	pots_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	cluster.add_child(pots_row)

	pot_btns.clear()
	for pi in range(3):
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

	var cyc_t := UIKit.btn("⇄", "hud.cycle_target", "default", 18, 48.0)
	cyc_t.custom_minimum_size = Vector2(56, 48)
	cyc_t.pressed.connect(func() -> void: UIKit.act("cycle_target"))
	pots_row.add_child(cyc_t)

	skill_page_btn = UIKit.btn("1/2", "hud.skill_page", "default", 14, 48.0)
	skill_page_btn.custom_minimum_size = Vector2(58, 48)
	skill_page_btn.pressed.connect(func() -> void:
		skill_page = (skill_page + 1) % 2
		if not last_snap.is_empty():
			sync_hud(last_snap, active_sheet_name)
		else:
			skill_page_btn.text = "1/2" if (skill_page % 2) == 0 else "2/2"
		UIKit.mark_dirty()
	)
	pots_row.add_child(skill_page_btn)

	# Contextual Pickup & Talk (stacked on left of cluster at x=-36..158 so zero overlap with 4-skill arc)
	var ctx_col := VBoxContainer.new()
	ctx_col.position = Vector2(-36, 72)
	ctx_col.add_theme_constant_override("separation", 6)
	ctx_col.mouse_filter = Control.MOUSE_FILTER_IGNORE
	cluster.add_child(ctx_col)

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

	# 4-Slot Enlarged Skill Arc (68x68 each, spaciously spaced around 110x110 Attack)
	skill_btns.clear()
	for ai in range(4):
		var sb := UIKit.btn("＋\nF%d" % (ai + 1), "hud.skill.%d" % ai, "default", 14, 68.0)
		sb.size = Vector2(68, 68)
		sb.position = SKILL_ARC_POSITIONS[ai]
		var str_ic := TextureRect.new()
		str_ic.name = "SlotIcon"
		str_ic.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		str_ic.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		str_ic.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		str_ic.mouse_filter = Control.MOUSE_FILTER_IGNORE
		str_ic.modulate = Color(1.0, 1.0, 1.0, 0.42)
		sb.add_child(str_ic)
		var cap_ai := ai
		sb.pressed.connect(func() -> void:
			var slot_idx := (skill_page % 2) * 4 + cap_ai
			var has_sk: bool = sb.get_meta("has_skill", false)
			if has_sk:
				UIKit.act("quick_skill", "", slot_idx)
			else:
				request_sheet.emit("skills")
		)
		cluster.add_child(sb)
		skill_btns.append(sb)

	# Enlarged Primary Attack Circle (110x110)
	var atk := UIKit.btn("攻击", "hud.attack", "gold", 22, 110.0)
	atk.size = Vector2(110, 110)
	atk.position = Vector2(296, 188)
	atk.pressed.connect(func() -> void: UIKit.act("attack"))
	cluster.add_child(atk)

func set_more_open(v: bool) -> void:
	if more_open != v:
		more_open = v
		if more_popover != null:
			more_popover.visible = v
		UIKit.mark_dirty()

func sync_hud(snap: Dictionary, cur_sheet: String) -> void:
	last_snap = snap
	active_sheet_name = cur_sheet
	if minimap_canvas != null:
		minimap_canvas.bridge = bridge

	var hero := UIKit.dict(snap, "hero")
	if not hero.is_empty():
		hero_lv_lbl.text = "Lv.%d" % UIKit.i(hero, "level", 1)
		hero_name_lbl.text = UIKit.s(hero, "name", "侠客")
		var pkm := UIKit.i(hero, "pkMode", 0)
		hero_pk_lbl.text = "切" if pkm == 1 else ("仇" if pkm == 2 else "和")

		var hp_arr := UIKit.arr(hero, "hp")
		if hp_arr.size() >= 2 and float(hp_arr[1]) > 0.0:
			hp_bar.value = clampf((float(hp_arr[0]) / float(hp_arr[1])) * 100.0, 0.0, 100.0)
		var mp_arr := UIKit.arr(hero, "mp")
		if mp_arr.size() >= 2 and float(mp_arr[1]) > 0.0:
			mp_bar.value = clampf((float(mp_arr[0]) / float(mp_arr[1])) * 100.0, 0.0, 100.0)
		exp_bar.value = clampf(UIKit.f(hero, "expPct", 0.0), 0.0, 100.0)

		var pos_lbl := UIKit.s(hero, "posLabel", UIKit.s(hero, "map", "杭州城"))
		map_pill_btn.text = "◈ %s" % pos_lbl

		var mounted := UIKit.b(hero, "mount", false)
		mount_btn.text = "下马" if mounted else "骑乘"
		var ap := UIKit.b(hero, "autoplay", false)
		autoplay_btn.text = "挂中" if ap else "挂机"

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

	if minimap_canvas != null:
		minimap_canvas.mm_data = UIKit.dict(snap, "minimap")
		minimap_canvas.queue_redraw()

	var cast_d := UIKit.dict(snap, "cast")
	cast_panel.visible = not cast_d.is_empty()
	if not cast_d.is_empty():
		cast_lbl.text = UIKit.s(cast_d, "name")
		cast_bar.value = clampf(UIKit.f(cast_d, "pct", 0.0), 0.0, 100.0)

	var chat_d := UIKit.dict(snap, "chat")
	var latest := UIKit.dict(chat_d, "latest")
	if not latest.is_empty():
		var from_s := UIKit.s(latest, "from")
		var tag_s := UIKit.s(latest, "chTag").substr(0, 1)
		chat_pill_btn.text = "💬[%s] %s%s" % [
			tag_s,
			("%s: " % from_s) if from_s != "" else "",
			UIKit.s(latest, "text"),
		]
	else:
		chat_pill_btn.text = "💬 点击发言 · 畅聊江湖"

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

	# Quick Items (`hud.item.<slot>`)
	var q_items := UIKit.arr(snap, "quickItems")
	var occ: Array = []
	for idx in range(q_items.size()):
		if typeof(q_items[idx]) == TYPE_DICTIONARY:
			occ.append({"slot": idx, "it": q_items[idx]})
	for pi in range(3):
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

	# Quick Skills (`hud.skill.0..3`)
	var page_off := (skill_page % 2) * 4
	skill_page_btn.text = "1/2" if page_off == 0 else "2/2"
	var q_skills := UIKit.arr(snap, "quickSkills")
	for ai in range(4):
		var s_idx := page_off + ai
		var sb := skill_btns[ai]
		var str_ic := sb.get_node_or_null("SlotIcon") as TextureRect
		var sk_v: Variant = q_skills[s_idx] if s_idx < q_skills.size() else null
		if typeof(sk_v) == TYPE_DICTIONARY:
			var sk: Dictionary = sk_v
			sb.set_meta("has_skill", true)
			var cd := UIKit.i(sk, "cd", 0)
			var nm := UIKit.s(sk, "name").substr(0, 2)
			sb.text = ("%s\n%ds" % [nm, cd]) if cd > 0 else ("%s\nF%d" % [nm, s_idx + 1])
			if str_ic != null and bridge != null:
				var sk_ic := UIKit.s(sk, "icon", UIKit.s(sk, "id"))
				str_ic.texture = bridge.get_texture(sk_ic) if sk_ic != "" else null
		else:
			sb.set_meta("has_skill", false)
			sb.text = "＋\nF%d" % (s_idx + 1)
			if str_ic != null:
				str_ic.texture = null
