class_name OuterHud
extends Control

signal request_sheet(sheet_name: Variant)
signal toggle_more_requested()

## Kept as a nested alias so `OuterHud.JoystickPad` (e.g. `hud_watch.gd`) still resolves.
const JoystickPad := preload("res://scripts/JoystickPad.gd")

const TOP_D := 52.0
const MINIMAP_SIZE := MinimapCanvas.SMALL

var bridge: Node = null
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
var target_sub_lbl: Label = null
var minimap_canvas: MinimapCanvas = null
var minimap_btn: Button = null
var timed_realm_btn: Button = null
var timed_realm_map: String = ""
var timed_realm_base_secs: int = 0
var timed_realm_sync_ms: int = 0
var timed_realm_seq: int = -1
## 小地图坐标显示: off leaves the name of the map on the key.
var show_position := true
var fold_btn: RoundButton = null
var top_row: HBoxContainer = null
var mount_btn: RoundButton = null
var auto_notice: Label = null
var revive_btn: Button = null
var cast_panel: PanelContainer = null
var cast_lbl: Label = null
var cast_bar: ProgressBar = null
var chat_pill_btn: Button = null
var aim: AimPad = null
var size_btn: Button = null
var cluster := HudQuickCluster.new()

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
	FrameArt.find("window")  # read before the first window opens
	# Behind every key: where a held key is pointed at the world
	aim = AimPad.new()
	add_child(aim)

	# 1. Top-left column: hero card, effects, pet, team
	status = HudStatus.new()
	status.bridge = bridge
	status.position = Vector2(14, 12)
	add_child(status)
	status.build()
	PowerChange.over(self, status.power_btn)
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
	FrameArt.dress(target_panel, "panel-red")
	target_panel.visible = false
	target_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var tv := VBoxContainer.new()
	tv.add_theme_constant_override("separation", 3)
	target_lbl = UIKit.label("", 13, UIKit.COL_TEXT)
	target_hp_bar = UIKit.progress_bar(100, Color(0.92, 0.26, 0.22), 7.0)
	FrameArt.fill_bar(target_hp_bar, "red")
	target_sub_lbl = UIKit.label("", 11, Color(0.93, 0.78, 1.0), "hud.target.subline")
	target_sub_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	target_sub_lbl.clip_text = true
	target_sub_lbl.visible = false
	tv.add_child(target_lbl)
	tv.add_child(target_hp_bar)
	tv.add_child(target_sub_lbl)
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
	mm_col.grow_horizontal = Control.GROW_DIRECTION_BEGIN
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

	var mm_row := HBoxContainer.new()
	mm_row.custom_minimum_size = Vector2(MINIMAP_SIZE.x, 0)
	mm_row.size_flags_horizontal = Control.SIZE_SHRINK_END
	mm_row.add_theme_constant_override("separation", 4)
	mm_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	mm_col.add_child(mm_row)
	map_pill_btn = UIKit.btn("杭州城", "hud.map_pill", "subtle", 13, 38.0)
	map_pill_btn.clip_text = true
	map_pill_btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	map_pill_btn.add_theme_color_override("font_color", UIKit.COL_GOLD)
	map_pill_btn.pressed.connect(func() -> void: request_sheet.emit("map"))
	mm_row.add_child(map_pill_btn)
	size_btn = UIKit.btn("缩放", "hud.minimap_size", "subtle", 13, 38.0)
	size_btn.custom_minimum_size = Vector2(44, 38)
	size_btn.pressed.connect(func() -> void: UIKit.act("minimap_size"))
	mm_row.add_child(size_btn)

	var mm_btn := UIKit.btn("", "hud.minimap", "default", 12, MINIMAP_SIZE.y)
	mm_btn.custom_minimum_size = MINIMAP_SIZE
	mm_btn.size_flags_horizontal = Control.SIZE_SHRINK_END
	mm_btn.pressed.connect(func() -> void: request_sheet.emit("map"))
	mm_col.add_child(mm_btn)
	minimap_btn = mm_btn

	minimap_canvas = MinimapCanvas.new()
	minimap_canvas.bridge = bridge
	minimap_canvas.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mm_btn.add_child(minimap_canvas)
	FrameArt.lay_over(mm_btn, "minimap")

	timed_realm_btn = UIKit.btn("", "hud.timed_realm", "subtle", 11, 28.0)
	timed_realm_btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	timed_realm_btn.visible = false
	timed_realm_btn.pressed.connect(func() -> void:
		UIKit.act("v3_open", "realm")
		request_sheet.emit("v3_farm")
	)
	mm_col.add_child(timed_realm_btn)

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

	mount_btn = RoundButton.new().setup(60.0, "上坐骑", "hud.mount", false, 14).with_glyph("horseshoe", "bird")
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

	cast_panel = UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 8, 10, 5, "hud.cast")
	FrameArt.dress(cast_panel, "panel")
	cast_panel.visible = false
	cast_panel.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var cv := VBoxContainer.new()
	cv.add_theme_constant_override("separation", 3)
	cast_lbl = UIKit.label("", 13, UIKit.COL_GOLD)
	cast_bar = UIKit.progress_bar(0, UIKit.COL_GOLD, 6.0)
	FrameArt.fill_bar(cast_bar, "gold")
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
	_add_badge("chat", chat_pill_btn)

	# 6. Bottom-Right Round Skill Wheel + Quick Items + Contextual Talk/Pickup
	cluster.build(self, aim)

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
	_set_badge("chat", UIKit.i(UIKit.dict(UIKit.dict(snap, "hud"), "log"), "unread"))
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
	if timed_realm_btn != null and timed_realm_btn.visible:
		_refresh_timed_realm_label()

func _sync_timed_realm(hero: Dictionary, v3_hud: Dictionary) -> void:
	if timed_realm_btn == null:
		return
	var cur_map := UIKit.s(hero, "map", "")
	var tr_d := UIKit.dict(v3_hud, "timedRealm")
	var tmap := UIKit.s(tr_d, "map", "")
	if tmap == "" or tmap != cur_map:
		timed_realm_map = ""
		if timed_realm_btn.visible:
			timed_realm_btn.visible = false
			UIKit.mark_dirty()
		return
	var seq := UIKit.i(tr_d, "seq", 0)
	if seq != timed_realm_seq or timed_realm_map != tmap:
		timed_realm_seq = seq
		timed_realm_map = tmap
		timed_realm_base_secs = UIKit.i(tr_d, "remainingSecs", 0)
		timed_realm_sync_ms = Time.get_ticks_msec()
	if not timed_realm_btn.visible:
		timed_realm_btn.visible = true
		UIKit.mark_dirty()
	_refresh_timed_realm_label()

func _refresh_timed_realm_label() -> void:
	var elapsed: int = maxi(0, Time.get_ticks_msec() - timed_realm_sync_ms) / 1000
	var rem: int = maxi(0, timed_realm_base_secs - elapsed)
	var h: int = rem / 3600
	var m: int = (rem % 3600) / 60
	var s: int = rem % 60
	var text := "%s 剩余 %02d:%02d:%02d [续时]" % [timed_realm_map, h, m, s]
	if timed_realm_btn.text != text:
		timed_realm_btn.text = text
		var col := Color(0.92, 0.30, 0.29) if rem < 60 else (Color(0.96, 0.65, 0.14) if rem < 300 else UIKit.COL_GOLD)
		UIKit.tint(timed_realm_btn, "font_color", col)
		UIKit.mark_dirty()

func set_more_open(v: bool) -> void:
	if more_open != v:
		more_open = v
		cluster.set_more_open(v)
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
	size_btn.visible = minimap_btn.visible
	minimap_canvas.show_entities = UIKit.b(look, "minimapNpcs", true)
	show_position = UIKit.b(look, "minimapCoords", true)
	msg_log.show_background(UIKit.b(look, "chatBackground", true))
	synced_at_ms = -FULL_SYNC_MS
	UIKit.mark_dirty()

## What the HUD shows outside the minimap.
const HUD_KEYS: Array[String] = [
	"hero", "hud", "guide", "target", "cast", "interact", "quickSkills", "quickItems",
	"mailbox", "activityBadge", "convo", "v3Hud",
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
		minimap_canvas.show_map(UIKit.dict(snap, "minimap"))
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
	var v3_hud := UIKit.dict(snap, "v3Hud")
	status.sync_power(v3_hud)
	_sync_timed_realm(hero, v3_hud)
	aim.bridge = bridge
	aim.sync(hud)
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
		_relabel(mount_btn, "下坐骑" if mounted else "上坐骑")
		var ap := UIKit.b(hero, "autoplay", false)
		if cluster.autoplay_btn.gold != ap:
			cluster.autoplay_btn.gold = ap
			UIKit.mark_dirty()
		cluster.autoplay_btn.glyph = "auto" if ap else "hand"
		_relabel(cluster.autoplay_btn, "自动" if ap else "手动")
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
		var subline := UIKit.s(tgt, "subline")
		target_sub_lbl.text = subline
		target_sub_lbl.visible = subline != ""

	var cast_d := UIKit.dict(snap, "cast")
	cast_panel.visible = not cast_d.is_empty()
	if not cast_d.is_empty():
		cast_lbl.text = UIKit.s(cast_d, "name")
		cast_bar.value = clampf(UIKit.f(cast_d, "pct", 0.0), 0.0, 100.0)

	cluster.sync_interact(snap)
	if delta.is_empty() or delta.has("quickItems") or delta.has("quickSkills"):
		cluster.sync_quick_keys(snap, bridge)
