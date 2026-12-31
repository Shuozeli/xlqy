class_name AssistantSheet
extends RefCounted

## 仙侣助手 for touch: categories on the left, one page of large controls on the
## right. Every setting of the source window is here. Each control writes one
## absolute value (`assistant_set <path>`) into a draft. As in the desktop
## window nothing counts before 应用设置: a run uses the settings applied last,
## and 放弃改动 goes back to them.
##
## Statistics arrive twice a second. They are written into the live labels; the
## page is rebuilt only when something it shows has changed, and never while a
## text field is being typed into.

const TABS := [
	["basic", "挂机"],
	["med", "吃药"],
	["guard", "打坐防护"],
	["skills", "技能"],
	["filters", "过滤"],
	["chat", "喊话"],
	["exchange", "兑换学艺"],
	["items", "物品"],
	["tasks", "任务"],
	["stats", "统计"],
]
const PERCENTS := [10, 20, 30, 40, 50, 60, 70, 80, 90]
const MED_SECONDS := [2, 3, 4, 5, 6, 7, 8, 9, 10]
const ATTACK_SECONDS := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
const SUPPORT_SECONDS := [30, 60, 100, 200, 300, 400, 500, 600]
const IDLE_SECONDS := [10, 20, 30, 60, 90, 120, 180, 300]
const CHAT_SECONDS := [10, 20, 30, 40, 50, 60, 100, 200, 300, 500]
const CHANNELS := ["公聊", "区域", "附近", "组队", "帮派"]
const CONTAINERS := [[1, "包裹"], [0, "装备"], [2, "仓库"], [3, "摆摊"], [4, "合成"], [5, "交易"]]
const FILTERS := [
	["combat", "打怪", "只打名单里的怪", "现在什么怪都不会打"],
	["pickup", "拾取", "只捡名单里的东西", "现在什么都不会捡"],
	["gather", "采集", "只采名单里的药材", "现在什么都不会采"],
	["mine", "挖矿", "只挖名单里的矿", "现在什么都不会挖"],
]
const LEGACY_KEYS := ["pickup", "skin", "gather", "mine", "combat"]
## Changes twice a second while running; shown through live labels instead.
const LIVE_KEYS := [
	"kills", "targetName", "statsKills", "statsExp", "statsNumen", "statsDeaths",
	"statsPickups", "statsGathers", "statsMines", "statsSkins", "statsRunningSec",
	"statsCombatSec", "statsHourly", "namedItems", "namedKills", "namedUses",
]

var tab: String = "basic"
var filter_key: String = "combat"
var chat_edit_index: int = -1
var drafts: Dictionary = {}
var picker: Dictionary = {}
## Leaving with changes that are not applied asks what to do with them.
var leaving: bool = false
var file := AssistantFile.new()
## Opens another window (`Main.set_active_sheet`).
var open_sheet: Callable

var _host: Control
var _snap: Dictionary = {}
var _asst: Dictionary = {}
var _on_close: Callable
var _scroll: ScrollContainer
var _scroll_tab: String = ""
var _offsets: Dictionary = {}
var _built_sig: String = ""
var _focused: Control
var _stale: bool = false
var _status_lbl: Label
var _stats_lbl: Label

func open() -> void:
	tab = "basic"
	picker = {}
	leaving = false
	file.message = ""
	file.done = _file_said
	drafts = {}
	chat_edit_index = -1
	_offsets = {}
	UIKit.act("assistant_open")

## True when the shown panel took `snap` without a rebuild.
func sync_live(snap: Dictionary) -> bool:
	if _scroll == null or not is_instance_valid(_scroll) or not _scroll.is_inside_tree():
		return false
	_snap = snap
	_asst = UIKit.dict(snap, "assistant")
	_sync_labels()
	if _signature() == _built_sig:
		_stale = false
		return true
	if _is_typing():
		_stale = true
		return true
	return false

func build(host: Control, snap: Dictionary, on_close: Callable) -> void:
	if _scroll != null and is_instance_valid(_scroll) and _scroll.is_inside_tree():
		_offsets[_scroll_tab] = _scroll.scroll_vertical
	UIKit.clear_children(host)
	_host = host
	_snap = snap
	_asst = UIKit.dict(snap, "assistant")
	_on_close = on_close
	_focused = null
	_stale = false
	_status_lbl = null
	_stats_lbl = null
	_built_sig = _signature()

	var sh := UIKit.make_sheet("sheet.assistant", "仙侣助手", [], "", Callable(), _close)
	host.add_child(sh["root"])
	_build_header(sh["header_right"])

	var body: VBoxContainer = sh["body"]
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)
	split.add_child(_build_rail())

	var right := VBoxContainer.new()
	right.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right.add_theme_constant_override("separation", 8)
	split.add_child(right)
	_build_banners(right)

	_scroll = ScrollContainer.new()
	_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var area := MarginContainer.new()
	area.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	area.size_flags_vertical = Control.SIZE_EXPAND_FILL
	right.add_child(area)
	area.add_child(_scroll)
	if _wait("veil") != "" and not tab in ["items", "tasks", "stats"]:
		area.add_child(LoadingRing.veil(_wait("veil"), "assistant.veil"))
	_scroll_tab = tab
	var page := VBoxContainer.new()
	page.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	page.add_theme_constant_override("separation", 10)
	_scroll.add_child(page)
	match tab:
		"basic": _page_basic(page)
		"med": _page_medicine(page)
		"guard": _page_guard(page)
		"skills": _page_skills(page)
		"filters": _page_filters(page)
		"chat": _page_chat(page)
		"exchange": _page_exchange(page)
		"items": _page_items(page)
		"tasks": _page_tasks(page)
		"stats": _page_stats(page)
	_sync_labels()
	if not picker.is_empty():
		_build_picker(sh["root"])
	elif leaving and _has_changes():
		_build_leaving(sh["root"])
	if int(_offsets.get(tab, 0)) > 0:
		UIKit.hold_scroll(_scroll, int(_offsets[tab]))

## Back leaves an open choice list or question first.
func handle_back() -> bool:
	if not picker.is_empty():
		_close_picker()
		return true
	if leaving:
		leaving = false
		_rerender()
		return true
	return _ask_before_leaving()

# ── Frame ───────────────────────────────────────────────────────────────────

func _signature() -> String:
	var shown := _asst.duplicate()
	for k in LIVE_KEYS:
		shown.erase(k)
	if tab != "filters":
		shown.erase("nearby")
	if tab != "items":
		shown.erase("items")
	if tab != "tasks":
		shown.erase("tasks")
	if tab == "stats":
		for k in ["namedItems", "namedKills", "namedUses"]:
			shown[k] = _asst.get(k)
	if tab == "skills":
		shown["quick"] = _quick_names()
	return JSON.stringify(shown)

func _is_typing() -> bool:
	return _focused != null and is_instance_valid(_focused) and _focused.has_focus()

func _rerender() -> void:
	if _host != null and is_instance_valid(_host):
		build(_host, _snap, _on_close)
		UIKit.mark_dirty()

## The file page answers late: the sheet may be gone by then.
func _file_said() -> void:
	if _scroll != null and is_instance_valid(_scroll) and _scroll.is_inside_tree():
		_rerender()

## What still waits for the server: `run`, `save`, `stats` for the buttons,
## `veil` over the settings, `line` when it takes long. Empty when nothing does.
func _wait(what: String) -> String:
	return UIKit.s(UIKit.dict(_asst, "waits"), what)

func _has_changes() -> bool:
	return UIKit.b(_asst, "dirty") and not UIKit.b(_asst, "saving")

func _ask_before_leaving() -> bool:
	if not _has_changes():
		return false
	leaving = true
	_rerender()
	return true

func _close() -> void:
	picker = {}
	if not _ask_before_leaving():
		_on_close.call()

func _apply() -> void:
	UIKit.act("assistant_apply")

func _discard() -> void:
	drafts = {}
	chat_edit_index = -1
	UIKit.act("assistant_file", "reload")

func _build_leaving(root: Control) -> void:
	var shade := ColorRect.new()
	shade.color = Color(0, 0, 0, 0.60)
	shade.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shade.mouse_filter = Control.MOUSE_FILTER_STOP
	root.add_child(shade)
	var center := CenterContainer.new()
	center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shade.add_child(center)
	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 18, 14, "assistant.leaving")
	FrameArt.dress(card, "window")
	card.custom_minimum_size = Vector2(560, 0)
	center.add_child(card)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 12)
	card.add_child(v)
	v.add_child(UIKit.label("改动还没有应用", 16, UIKit.COL_GOLD))
	v.add_child(UIKit.wrap_label("没有应用的改动不起作用。先留着的话，下次打开助手还能接着改。", 13, UIKit.COL_TEXT))
	var row := _row(10)
	v.add_child(row)
	for spec in [
		["应用设置", "assistant.leaving.apply", "gold", _apply],
		["放弃改动", "assistant.leaving.discard", "danger", _discard],
		["先留着", "assistant.leaving.keep", "default", Callable()],
	]:
		var todo: Callable = spec[3]
		var b := UIKit.btn(spec[0], spec[1], spec[2], 14, 46.0)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.pressed.connect(func() -> void:
			leaving = false
			if todo.is_valid():
				todo.call()
			_on_close.call()
		)
		row.add_child(b)

func _write(path: String, value: int) -> void:
	UIKit.act("assistant_set", path, value)

func _write_text(path: String, text: String) -> void:
	UIKit.act("assistant_set", "%s=%s" % [path, text])

func _build_header(right: HBoxContainer) -> void:
	_status_lbl = UIKit.label("", 12, UIKit.COL_JADE, "assistant.status")
	_status_lbl.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	_status_lbl.clip_text = true
	_status_lbl.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	_status_lbl.custom_minimum_size = Vector2(250, 40)
	_status_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	right.add_child(_status_lbl)

	var changed := _has_changes()
	var save_txt := "设置已应用"
	var save_col := UIKit.COL_MUTED
	if UIKit.b(_asst, "saving"):
		save_txt = ""
	elif changed:
		save_txt = "有改动没应用" if UIKit.s(_asst, "feedback") == "" else "没存上"
		save_col = UIKit.COL_DANGER
	var save_l := UIKit.label(save_txt, 11, save_col, "assistant.save_state")
	save_l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	right.add_child(save_l)
	var undo := UIKit.btn("放弃改动", "assistant.discard", "default", 13, 44.0)
	undo.disabled = not changed
	undo.pressed.connect(_discard)
	right.add_child(undo)
	var apply := UIKit.btn("应用设置", "assistant.apply", "gold", 14, 44.0)
	apply.disabled = not changed
	apply.pressed.connect(_apply)
	# Wide enough for the ring and what it says.
	apply.custom_minimum_size = Vector2(104, 44)
	right.add_child(apply)
	if _wait("save") != "":
		LoadingRing.on_button(apply, _wait("save"))

	var running := UIKit.b(_asst, "running")
	var run := UIKit.btn("■ 停止挂机" if running else "▶ 开始挂机", "assistant.toggle_run", "danger" if running else "jade", 15, 44.0)
	run.custom_minimum_size = Vector2(132, 44)
	run.disabled = not UIKit.b(_asst, "canRun")
	run.pressed.connect(func() -> void: UIKit.act("assistant_run", "", 0 if running else 1))
	right.add_child(run)
	if _wait("run") != "":
		LoadingRing.on_button(run, _wait("run"), 13)

func _sync_labels() -> void:
	if _status_lbl != null and is_instance_valid(_status_lbl):
		var txt := "没在挂机"
		var ended := UIKit.s(_asst, "stopReason")
		if ended != "":
			txt += " · %s" % ended
		if UIKit.b(_asst, "exchanging"):
			txt = "正在自动兑换"
		elif UIKit.b(_asst, "running"):
			txt = "挂机中 · %s" % UIKit.s(_asst, "phase")
			var target := UIKit.s(_asst, "targetName")
			if target != "":
				txt += " · %s" % target
			txt += " · 击败 %d" % UIKit.i(_asst, "statsKills")
		if _status_lbl.text != txt:
			_status_lbl.text = txt
	if _stats_lbl != null and is_instance_valid(_stats_lbl):
		var st := _stats_text()
		if _stats_lbl.text != st:
			_stats_lbl.text = st

func _build_rail() -> Control:
	var rail_sc := ScrollContainer.new()
	rail_sc.custom_minimum_size = Vector2(126, 0)
	rail_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var rail := VBoxContainer.new()
	rail.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rail.add_theme_constant_override("separation", 5)
	rail_sc.add_child(rail)
	for t in TABS:
		var tid: String = t[0]
		var tb := UIKit.btn(t[1], "sheet.assistant.tab.%s" % tid, "active" if tab == tid else "subtle", 13, 38.0)
		tb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		tb.pressed.connect(func() -> void:
			if tab == tid:
				return
			if _scroll != null and is_instance_valid(_scroll):
				_offsets[_scroll_tab] = _scroll.scroll_vertical
			tab = tid
			picker = {}
			_rerender()
		)
		rail.add_child(tb)
	return rail_sc

func _build_banners(right: VBoxContainer) -> void:
	if _wait("line") != "":
		right.add_child(LoadingRing.line(_wait("line"), 13, "assistant.wait"))
		return
	if not UIKit.b(_asst, "synchronized"):
		right.add_child(_banner("正在读取助手设置，稍等一下再改。", "", "", Callable()))
		return
	if UIKit.b(_asst, "conflict"):
		right.add_child(_banner(
			"别的设备改过助手设置，要先重新载入才能改。",
			"重新载入",
			"assistant.reload",
			func() -> void: UIKit.act("assistant_file", "reload")
		))
		return
	if not UIKit.arr(_asst, "legacyFilters").is_empty() and tab != "filters":
		right.add_child(_banner(
			"有旧版过滤规则用不了了，清掉以后设置才能保存。",
			"去清理",
			"assistant.legacy_go",
			func() -> void:
				tab = "filters"
				_rerender()
		))
		return
	var why := UIKit.s(_asst, "feedback")
	if why != "" and _has_changes():
		right.add_child(_banner("设置没存上：%s" % why, "再试一次", "assistant.header_apply", _apply))
	var blocked := UIKit.s(_asst, "runReason")
	if blocked != "":
		var line := "现在不能开始挂机：%s" if not UIKit.b(_asst, "canRun") else "刚才没能开始：%s"
		right.add_child(UIKit.wrap_label(line % blocked, 13, UIKit.COL_DANGER, "assistant.run_reason"))

func _banner(text: String, action: String, hud_id: String, cb: Callable) -> Control:
	var card := UIKit.card_panel(Color(0.30, 0.13, 0.11, 0.96), UIKit.COL_DANGER, 10, 12, 6)
	var row := _row()
	card.add_child(row)
	var l := UIKit.wrap_label(text, 13, Color(1.0, 0.90, 0.86), "assistant.banner")
	l.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	row.add_child(l)
	if action != "":
		var b := UIKit.btn(action, hud_id, "gold", 13, 40.0)
		b.pressed.connect(cb)
		row.add_child(b)
	return card

# ── Controls ────────────────────────────────────────────────────────────────

func _row(sep: int = 8) -> HBoxContainer:
	var r := HBoxContainer.new()
	r.add_theme_constant_override("separation", sep)
	return r

func _card(title: String = "", note: String = "") -> VBoxContainer:
	var card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 10, 12, 10)
	card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	card.add_child(v)
	if title != "":
		v.add_child(UIKit.label(title, 13, UIKit.COL_GOLD))
	if note != "":
		v.add_child(UIKit.wrap_label(note, 11, UIKit.COL_MUTED))
	return v

func _grid(columns: int) -> GridContainer:
	var g := GridContainer.new()
	g.columns = columns
	g.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	g.add_theme_constant_override("h_separation", 8)
	g.add_theme_constant_override("v_separation", 8)
	return g

## A whole-row switch: label left, sliding pill right.
func _switch(text: String, on: bool, hud_id: String, cb: Callable, h: float = 46.0) -> Button:
	var b := Button.new()
	b.focus_mode = Control.FOCUS_NONE
	b.custom_minimum_size = Vector2(150, h)
	b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	if on:
		UIKit.apply_btn_style(b, Color(0.09, 0.22, 0.19, 0.96), Color(0.32, 0.88, 0.65, 0.55), UIKit.COL_TEXT, 10, 12, 5)
	else:
		UIKit.apply_btn_style(b, Color(0.11, 0.14, 0.19, 0.94), Color(0.64, 0.68, 0.73, 0.26), UIKit.COL_MUTED, 10, 12, 5)
	UIKit.tag_hud(b, hud_id)
	b.text = text
	b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	b.clip_text = true
	b.add_theme_font_size_override("font_size", UIKit.fs(13))

	var track := Panel.new()
	track.mouse_filter = Control.MOUSE_FILTER_IGNORE
	track.add_theme_stylebox_override("panel", UIKit.style_box(
		Color(0.20, 0.62, 0.45) if on else Color(0.22, 0.25, 0.30),
		UIKit.COL_JADE if on else Color(0.5, 0.54, 0.6, 0.6), 13, 1, 0, 0))
	track.anchor_left = 1.0
	track.anchor_right = 1.0
	track.anchor_top = 0.5
	track.anchor_bottom = 0.5
	track.offset_left = -58.0
	track.offset_right = -12.0
	track.offset_top = -13.0
	track.offset_bottom = 13.0
	b.add_child(track)
	var knob := Panel.new()
	knob.mouse_filter = Control.MOUSE_FILTER_IGNORE
	knob.add_theme_stylebox_override("panel", UIKit.style_box(
		Color(0.97, 0.97, 0.94) if on else Color(0.66, 0.69, 0.74), Color(0, 0, 0, 0), 10, 0, 0, 0))
	knob.position = Vector2(23 if on else 3, 3)
	knob.size = Vector2(20, 20)
	track.add_child(knob)

	b.pressed.connect(func() -> void:
		UIKit.play_ui_click()
		cb.call(not on)
	)
	return b

func _set_switch(text: String, on: bool, hud_id: String, path: String, h: float = 46.0) -> Button:
	return _switch(text, on, hud_id, func(v: bool) -> void: _write(path, 1 if v else 0), h)

## − value + over the source window's choices; the value opens the full list.
func _stepper(value: int, unit: String, choices: Array, hud_id: String, path: String, title: String, lo: int, hi: int) -> HBoxContainer:
	var r := _row(4)
	var down := UIKit.btn("−", "%s.down" % hud_id, "default", 15, 40.0)
	down.custom_minimum_size = Vector2(42, 40)
	down.disabled = value <= lo
	down.pressed.connect(func() -> void: _write(path, _next_choice(choices, value, -1, lo, hi)))
	var mid := UIKit.btn("%d%s" % [value, unit], "%s.value" % hud_id, "subtle", 14, 40.0)
	mid.custom_minimum_size = Vector2(82, 40)
	mid.add_theme_color_override("font_color", UIKit.COL_TEXT)
	mid.pressed.connect(func() -> void:
		var opts: Array = []
		for c in choices:
			opts.append({"label": "%d%s" % [int(c), unit], "value": int(c)})
		_open_picker({
			"title": title, "choices": opts, "current": value, "path": path,
			"mode": "number", "unit": unit, "lo": lo, "hi": hi, "hud": hud_id,
		})
	)
	var up := UIKit.btn("+", "%s.up" % hud_id, "default", 15, 40.0)
	up.custom_minimum_size = Vector2(42, 40)
	up.disabled = value >= hi
	up.pressed.connect(func() -> void: _write(path, _next_choice(choices, value, 1, lo, hi)))
	r.add_child(down)
	r.add_child(mid)
	r.add_child(up)
	return r

func _next_choice(choices: Array, value: int, dir: int, lo: int, hi: int) -> int:
	if dir > 0:
		for c in choices:
			if int(c) > value:
				return int(c)
	else:
		for k in range(choices.size() - 1, -1, -1):
			if int(choices[k]) < value:
				return int(choices[k])
	return clampi(value + dir, lo, hi)

func _small(text: String) -> Label:
	var l := UIKit.label(text, 12, UIKit.COL_MUTED)
	l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	l.size_flags_vertical = Control.SIZE_FILL
	return l

## Text fields keep their text and the keyboard through statistics updates.
func _input(key: String, placeholder: String, hud_id: String, on_submit: Callable, fallback: String = "") -> LineEdit:
	var le := UIKit.line_edit(str(drafts.get(key, fallback)), placeholder, hud_id, false, 42.0)
	le.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	le.text_changed.connect(func(v: String) -> void: drafts[key] = v)
	le.text_submitted.connect(func(_v: String) -> void: on_submit.call())
	le.focus_entered.connect(func() -> void: _focused = le)
	le.focus_exited.connect(func() -> void:
		if _focused == le:
			_focused = null
		if _stale:
			# After the tap that took the focus has been handled.
			_rerender.call_deferred()
	)
	return le

func _seg(options: Array, current: int, hud_prefix: String, cb: Callable) -> HBoxContainer:
	var r := _row(6)
	for o in options:
		var v := int(o[0])
		var b := UIKit.btn(str(o[1]), "%s.%d" % [hud_prefix, v], "gold" if v == current else "default", 13, 40.0)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.pressed.connect(func() -> void: cb.call(v))
		r.add_child(b)
	return r

# ── Choice list ─────────────────────────────────────────────────────────────

func _open_picker(p: Dictionary) -> void:
	picker = p
	drafts.erase("picker")
	_rerender()

func _close_picker() -> void:
	picker = {}
	drafts.erase("picker")
	_rerender()

func _pick(value: Variant) -> void:
	var p := picker
	picker = {}
	drafts.erase("picker")
	if p.has("cb"):
		(p["cb"] as Callable).call(value)
	elif str(p.get("mode", "")) == "text":
		_write_text(str(p["path"]), str(value))
	else:
		_write(str(p["path"]), int(value))
	_rerender()

func _build_picker(root: Control) -> void:
	var hud := str(picker.get("hud", "assistant.picker"))
	var shade := ColorRect.new()
	shade.color = Color(0, 0, 0, 0.60)
	shade.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shade.mouse_filter = Control.MOUSE_FILTER_STOP
	shade.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			shade.accept_event()
			_close_picker()
	)
	root.add_child(shade)
	# Near the top: the on-screen keyboard takes the lower half.
	var hold := MarginContainer.new()
	hold.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	hold.mouse_filter = Control.MOUSE_FILTER_IGNORE
	hold.add_theme_constant_override("margin_top", 36)
	shade.add_child(hold)
	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 18, 14, "assistant.picker")
	FrameArt.dress(card, "window")
	card.custom_minimum_size = Vector2(640, 0)
	card.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	card.size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	card.mouse_filter = Control.MOUSE_FILTER_STOP
	hold.add_child(card)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	card.add_child(v)

	var head := _row()
	var tl := UIKit.label(str(picker["title"]), 15, UIKit.COL_GOLD)
	tl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(tl)
	var x := UIKit.btn("取消", "assistant.picker.cancel", "subtle", 13, 38.0)
	x.pressed.connect(_close_picker)
	head.add_child(x)
	v.add_child(head)

	var mode := str(picker.get("mode", ""))
	if mode != "":
		var own := _row()
		var confirm := func() -> void:
			var raw := str(drafts.get("picker", "")).strip_edges()
			if mode == "number":
				if raw.is_valid_int():
					_pick(clampi(raw.to_int(), int(picker["lo"]), int(picker["hi"])))
			elif raw != "":
				_pick(raw)
		var hint := "自己填：%d–%d" % [int(picker["lo"]), int(picker["hi"])] if mode == "number" else "自己填名字"
		var le := _input("picker", hint, "assistant.picker.input", confirm)
		if mode == "number":
			le.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
		own.add_child(le)
		var ok := UIKit.btn("确定", "assistant.picker.ok", "jade", 14, 42.0)
		ok.pressed.connect(confirm)
		own.add_child(ok)
		v.add_child(own)

	var choices: Array = picker["choices"]
	if choices.is_empty():
		v.add_child(UIKit.wrap_label(str(picker.get("empty", "没有可选的")), 12, UIKit.COL_MUTED))
		return
	var sc := ScrollContainer.new()
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var cols := int(picker.get("columns", 5))
	var rows := ceili(float(choices.size()) / cols)
	sc.custom_minimum_size = Vector2(0, minf(rows * 54.0, 330.0))
	v.add_child(sc)
	var g := _grid(cols)
	sc.add_child(g)
	for ci in range(choices.size()):
		var c: Dictionary = choices[ci]
		var value: Variant = c["value"]
		var sel := str(value) == str(picker.get("current", ""))
		var cb := UIKit.btn(str(c["label"]), "%s.choice.%d" % [hud, ci], "gold" if sel else "default", 13, 46.0)
		cb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cb.clip_text = true
		var icon := str(c.get("icon", ""))
		if icon != "":
			UIKit.attach_btn_icon(cb, icon)
		cb.pressed.connect(func() -> void: _pick(value))
		g.add_child(cb)

# ── 挂机 ────────────────────────────────────────────────────────────────────

func _page_basic(page: VBoxContainer) -> void:
	_switch_group(page, "挂机时做什么", [
		["打怪", "autoAttack", "assistant.opt.attack", "activity.combat"],
		["捡东西", "autoPickup", "assistant.opt.pickup", "activity.pickup"],
		["采药", "autoGather", "assistant.opt.gather", "activity.gather"],
		["挖矿", "autoDig", "assistant.opt.dig", "activity.mine"],
		["剥取", "autoPeel", "assistant.opt.peel", "activity.skin"],
		["捕捉宠物", "autoCapture", "assistant.basic.capture", "basic.capture"],
	])
	_grade_row(page)
	_switch_group(page, "保护自己（细节在左边各页里调）", [
		["自动吃药", "autoEat", "assistant.opt.eat", "medicine.enabled"],
		["自动打坐", "autoSit", "assistant.opt.sit", "meditation.enabled"],
		["自动逃跑", "autoEscape", "assistant.opt.escape", "escape.enabled"],
	], ["效率保护", UIKit.b(UIKit.dict(_asst, "efficiency"), "enabled"), "assistant.opt.efficiency", "efficiency.enabled"])
	_switch_group(page, "顺手帮忙", [
		["自动组队", "autoTeam", "assistant.basic.team", "basic.team"],
		["自动修理", "autoRepair", "assistant.basic.repair", "basic.repair"],
		["自动开包", "autoOpenPackage", "assistant.basic.package", "basic.package"],
		["自动骑坐骑", "autoMount", "assistant.prot_mount", "mount"],
		["自动喊话", "autoChat", "assistant.opt.chat", "chat.enabled"],
		["显示血量数字", "showLife", "assistant.opt.show_life", "show_life"],
	])
	_file_card(page)

func _file_card(page: VBoxContainer) -> void:
	var card := _card("设置文件", "和电脑版用同一种文件，换手机或换电脑都能接着用。读取后马上生效。")
	var works := AssistantFile.available()
	# Above the keys: this card ends the page, and what comes below them is out of sight.
	var said := file.message if works else AssistantFile.NO_FILE_PAGE
	if said != "":
		card.add_child(UIKit.wrap_label(said, 12, UIKit.COL_GOLD, "assistant.file.message"))
	var row := _row()
	for spec in [["保存到文件", "assistant.file.save", file.save], ["从文件读取", "assistant.file.load", file.load_file]]:
		var b := UIKit.btn(spec[0], spec[1], "default", 13, 44.0)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.disabled = not works
		b.pressed.connect(spec[2])
		row.add_child(b)
	card.add_child(row)
	page.add_child(card.get_parent())

## Which monster colours 自动打怪 attacks, together with the name list.
func _grade_row(page: Control) -> void:
	page.add_child(UIKit.label("打哪些怪", 12, UIKit.COL_GOLD))
	var g := _grid(5)
	var none := true
	for c_v in UIKit.arr(_asst, "attackGrades"):
		var c: Dictionary = c_v
		var grade := UIKit.i(c, "grade")
		var on := UIKit.b(c, "on")
		none = none and not on
		g.add_child(_set_switch(UIKit.s(c, "label"), on, "assistant.grade.%d" % grade, "filter.grade.%d" % grade, 42.0))
	page.add_child(g)
	if none:
		page.add_child(UIKit.wrap_label("一种都没选，现在什么怪都不会打。", 12, UIKit.COL_DANGER))

func _switch_group(page: VBoxContainer, title: String, specs: Array, extra: Array = []) -> void:
	page.add_child(UIKit.label(title, 12, UIKit.COL_GOLD))
	var g := _grid(4)
	for sp in specs:
		g.add_child(_set_switch(sp[0], UIKit.b(_asst, sp[1]), sp[2], sp[3]))
	if not extra.is_empty():
		g.add_child(_set_switch(extra[0], extra[1], extra[2], extra[3]))
	page.add_child(g)

# ── 吃药 ────────────────────────────────────────────────────────────────────

func _page_medicine(page: VBoxContainer) -> void:
	var master := UIKit.b(_asst, "autoEat")
	page.add_child(_set_switch("自动吃药", master, "assistant.med.master", "medicine.enabled"))
	for m_v in UIKit.arr(_asst, "medicine"):
		var m: Dictionary = m_v
		var key := UIKit.s(m, "key")
		var name_txt := UIKit.s(m, "label")
		var on := UIKit.b(m, "enabled")
		var card := _card()
		var r := _row()
		card.add_child(r)
		var sw := _set_switch(name_txt, on, "assistant.med.%s.toggle" % key, "medicine.%s.enabled" % key)
		sw.size_flags_horizontal = Control.SIZE_FILL
		sw.custom_minimum_size.x = 138
		r.add_child(sw)
		var detail := _row(6)
		detail.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		r.add_child(detail)
		detail.add_child(_small("低于"))
		detail.add_child(_stepper(UIKit.i(m, "threshold"), "%", PERCENTS, "assistant.med.%s.threshold" % key,
			"medicine.%s.threshold" % key, "%s低于多少就吃药" % name_txt, 1, 100))
		detail.add_child(_small("吃"))
		var item := UIKit.s(m, "itemName")
		var ib := UIKit.btn(item if item != "" else "选药", "assistant.med.%s.item" % key, "default" if item != "" else "gold", 13, 40.0)
		ib.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ib.clip_text = true
		ib.pressed.connect(func() -> void:
			var opts: Array = []
			for c in UIKit.arr(m, "choices"):
				opts.append({"label": str(c), "value": str(c)})
			_open_picker({
				"title": "%s吃什么药" % name_txt, "choices": opts, "current": item,
				"path": "medicine.%s.item" % key, "mode": "text", "columns": 3,
				"hud": "assistant.med.%s.item" % key,
				"empty": "包裹和快捷栏里没有能用的药，也可以自己填名字。",
			})
		)
		detail.add_child(ib)
		detail.add_child(_small("每"))
		detail.add_child(_stepper(UIKit.i(m, "intervalSec"), "秒", MED_SECONDS, "assistant.med.%s.interval" % key,
			"medicine.%s.interval" % key, "最快几秒吃一次", 1, 3600))
		if not (master and on):
			detail.modulate.a = 0.6
		page.add_child(card.get_parent())

# ── 打坐防护 ────────────────────────────────────────────────────────────────

func _page_guard(page: VBoxContainer) -> void:
	var master := UIKit.b(_asst, "autoSit")
	var sit := _card()
	sit.add_child(_set_switch("自动打坐", master, "assistant.sit.master", "meditation.enabled"))
	var g := _grid(2)
	for m_v in UIKit.arr(_asst, "meditation"):
		var m: Dictionary = m_v
		var key := UIKit.s(m, "key")
		var name_txt := UIKit.s(m, "label")
		var on := UIKit.b(m, "enabled")
		var r := _row(6)
		r.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var sw := _set_switch(name_txt, on, "assistant.sit.%s.toggle" % key, "meditation.%s.enabled" % key, 42.0)
		sw.custom_minimum_size.x = 130
		r.add_child(sw)
		var st := _stepper(UIKit.i(m, "threshold"), "%", PERCENTS, "assistant.sit.%s.threshold" % key,
			"meditation.%s.threshold" % key, "%s低于多少就打坐" % name_txt, 1, 100)
		r.add_child(_small("低于"))
		r.add_child(st)
		if not (master and on):
			st.modulate.a = 0.6
		g.add_child(r)
	sit.add_child(g)
	sit.add_child(UIKit.wrap_label("坐下后要等全部回满才起来。想马上起来，点上面的「停止挂机」。", 11, UIKit.COL_MUTED))
	page.add_child(sit.get_parent())

	var esc := _card()
	var esc_on := UIKit.b(_asst, "autoEscape")
	esc.add_child(_set_switch("自动逃跑：碰到这些怪就跑", esc_on, "assistant.prot_escape", "escape.enabled"))
	var eg := _grid(4)
	for e in [["绿怪", "escapeGreen", "green"], ["蓝怪", "escapeBlue", "blue"], ["紫怪", "escapePurple", "purple"], ["金怪", "escapeGold", "gold"]]:
		eg.add_child(_set_switch(e[0], UIKit.b(_asst, e[1]), "assistant.escape.%s" % e[2], "escape.%s" % e[2], 42.0))
	if not esc_on:
		eg.modulate.a = 0.6
	esc.add_child(eg)
	page.add_child(esc.get_parent())

	var eff := UIKit.dict(_asst, "efficiency")
	var eff_on := UIKit.b(eff, "enabled")
	var ec := _card()
	var er := _row()
	er.add_child(_set_switch("效率保护", eff_on, "assistant.efficiency.toggle", "efficiency.enabled"))
	var es := _stepper(UIKit.i(eff, "interval", 60), "秒", IDLE_SECONDS, "assistant.efficiency.interval",
		"efficiency.interval", "多久没动就传送", 5, 3600)
	if not eff_on:
		es.modulate.a = 0.6
	er.add_child(es)
	ec.add_child(er)
	ec.add_child(UIKit.wrap_label("这么久没有移动也没打到东西，就自动随机传送。先用随机传送卷轴，用不了时用一张随机传送符。", 11, UIKit.COL_MUTED))
	page.add_child(ec.get_parent())

# ── 技能 ────────────────────────────────────────────────────────────────────

func _quick_names() -> Array:
	var out: Array = []
	for q in UIKit.arr(_snap, "quickSkills"):
		out.append(UIKit.s(q, "name") if typeof(q) == TYPE_DICTIONARY else "")
	return out

func _page_skills(page: VBoxContainer) -> void:
	page.add_child(UIKit.wrap_label("助手按快捷栏的 F1–F10 放技能。先把技能放到快捷栏，再在这里选用哪个键。", 12, UIKit.COL_MUTED))
	_skill_group(page, "攻击技能", "attack", UIKit.arr(_asst, "attackSkills"), ATTACK_SECONDS)
	_skill_group(page, "辅助技能", "support", UIKit.arr(_asst, "supportSkills"), SUPPORT_SECONDS)

func _skill_group(page: VBoxContainer, title: String, group: String, rows: Array, seconds: Array) -> void:
	var quick: Array = UIKit.arr(_snap, "quickSkills")
	var names := _quick_names()
	var card := _card(title)
	for row_v in rows:
		var row: Dictionary = row_v
		var idx := UIKit.i(row, "idx")
		var slot := UIKit.i(row, "quickSlot")
		var skill: String = names[slot] if slot >= 0 and slot < names.size() else ""
		var on := UIKit.b(row, "enabled")
		var id := "assistant.skill.%s.%d" % [group, idx]
		var path := "skill.%s.%d" % [group, idx]
		var r := _row()
		var sw := _set_switch("第 %d 招" % (idx + 1), on, "%s.toggle" % id, "%s.enabled" % path, 42.0)
		sw.size_flags_horizontal = Control.SIZE_FILL
		sw.custom_minimum_size.x = 160
		r.add_child(sw)
		var kb := UIKit.btn("%s  %s" % [UIKit.s(row, "label"), skill if skill != "" else "（空的）"], "%s.key" % id, "default", 13, 42.0)
		kb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		kb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		kb.clip_text = true
		if skill != "" and slot >= 0 and slot < quick.size() and typeof(quick[slot]) == TYPE_DICTIONARY:
			UIKit.attach_btn_icon(kb, UIKit.s(quick[slot], "icon"))
		kb.pressed.connect(func() -> void:
			var opts: Array = []
			for k in range(10):
				var nm: String = names[k] if k < names.size() else ""
				opts.append({
					"label": "F%d  %s" % [k + 1, nm if nm != "" else "（空的）"],
					"value": k,
					"icon": UIKit.s(quick[k], "icon") if nm != "" and k < quick.size() and typeof(quick[k]) == TYPE_DICTIONARY else "",
				})
			_open_picker({
				"title": "%s第 %d 招用哪个键" % [title, idx + 1], "choices": opts, "current": slot,
				"path": "%s.key" % path, "columns": 2, "hud": "%s.key" % id,
			})
		)
		r.add_child(kb)
		r.add_child(_small("每"))
		r.add_child(_stepper(UIKit.i(row, "intervalSec", 3), "秒", seconds, "%s.interval" % id,
			"%s.interval" % path, "隔几秒放一次", 1, 3600))
		if not on:
			kb.modulate.a = 0.6
		card.add_child(r)
	page.add_child(card.get_parent())

# ── 过滤 ────────────────────────────────────────────────────────────────────

func _split_names(text: String) -> Array:
	var out: Array = []
	for part in text.replace("，", "\n").replace(",", "\n").replace("、", "\n").replace("；", "\n").replace(";", "\n").split("\n"):
		var n := part.strip_edges()
		if n != "" and not out.has(n):
			out.append(n)
	return out

func _page_filters(page: VBoxContainer) -> void:
	var legacy := UIKit.arr(_asst, "legacyFilters")
	if not legacy.is_empty():
		_legacy_filters(page, legacy)
		return
	var filters_d := UIKit.dict(_asst, "filters")
	var spec: Array = FILTERS[0]
	var seg := _row(6)
	for f in FILTERS:
		var key: String = f[0]
		if key == filter_key:
			spec = f
		var is_on := UIKit.b(UIKit.dict(filters_d, key), "enabled")
		var b := UIKit.btn("%s%s" % [f[1], " · 开" if is_on else ""], "assistant.filter.tab.%s" % key, "gold" if key == filter_key else "default", 14, 42.0)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.pressed.connect(func() -> void:
			filter_key = key
			_rerender()
		)
		seg.add_child(b)
	page.add_child(seg)

	var cur := UIKit.dict(filters_d, filter_key)
	var on := UIKit.b(cur, "enabled")
	var names := _split_lines(UIKit.s(cur, "text"))
	var fk := filter_key
	var draft_key := "filter.%s" % fk
	var save := func(next: Array, enable: bool) -> void:
		_write_text("filter.%s.lines" % fk, "\n".join(PackedStringArray(next)))
		if enable and not on:
			_write("filter.%s.enabled" % fk, 1)
	var add := func(extra: Array) -> void:
		var next := names.duplicate()
		for n in extra:
			if not next.has(n):
				next.append(n)
		if next.size() != names.size():
			save.call(next, true)

	var card := _card()
	if fk == "combat":
		_grade_row(card)
	card.add_child(_set_switch(str(spec[2]), on, "assistant.filter.%s.toggle" % fk, "filter.%s.enabled" % fk))
	if on and names.is_empty():
		card.add_child(UIKit.wrap_label("名单是空的，%s。" % spec[3], 12, UIKit.COL_DANGER, "assistant.filter.empty"))
	var ir := _row()
	var submit := func() -> void:
		var typed := _split_names(str(drafts.get(draft_key, "")))
		drafts.erase(draft_key)
		add.call(typed)
		_rerender()
	ir.add_child(_input(draft_key, "名字要写全，几个名字用逗号隔开", "assistant.filter.%s.input" % fk, submit))
	var ab := UIKit.btn("加进名单", "assistant.filter.%s.apply" % fk, "jade", 13, 42.0)
	ab.pressed.connect(submit)
	ir.add_child(ab)
	card.add_child(ir)

	var near: Array = []
	for n in UIKit.arr(UIKit.dict(_asst, "nearby"), fk):
		if not names.has(str(n)):
			near.append(str(n))
	if not near.is_empty():
		card.add_child(UIKit.label("附近有，点一下就加", 12, UIKit.COL_MUTED))
		var nf := _flow()
		for ni in range(near.size()):
			var nm: String = near[ni]
			var nb := UIKit.btn("+ %s" % nm, "assistant.filter.near.%d" % ni, "default", 13, 40.0)
			nb.pressed.connect(func() -> void: add.call([nm]))
			nf.add_child(nb)
		card.add_child(nf)
	page.add_child(card.get_parent())

	if names.is_empty():
		return
	var lc := _card("名单（%d 个），点一下去掉" % names.size())
	var lf := _flow()
	for li in range(names.size()):
		var nm: String = names[li]
		var xb := UIKit.btn("%s  ✕" % nm, "assistant.filter.name.%d" % li, "active", 13, 40.0)
		xb.pressed.connect(func() -> void:
			var next := names.duplicate()
			next.erase(nm)
			save.call(next, false)
		)
		lf.add_child(xb)
	lc.add_child(lf)
	page.add_child(lc.get_parent())

func _split_lines(text: String) -> Array:
	var out: Array = []
	for part in text.split("\n"):
		if part.strip_edges() != "":
			out.append(part)
	return out

func _flow() -> HFlowContainer:
	var f := HFlowContainer.new()
	f.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	f.add_theme_constant_override("h_separation", 8)
	f.add_theme_constant_override("v_separation", 8)
	return f

func _legacy_filters(page: VBoxContainer, legacy: Array) -> void:
	page.add_child(UIKit.wrap_label("下面是旧版留下的过滤规则，新版用不了。先看一眼内容，再清掉；清完就能正常设置了。", 12, UIKit.COL_TEXT))
	for g_v in legacy:
		var g: Dictionary = g_v
		var kind := UIKit.i(g, "activity")
		if kind < 0 or kind >= LEGACY_KEYS.size():
			continue
		var card := _card(UIKit.s(g, "title"))
		for d in UIKit.arr(g, "details"):
			card.add_child(UIKit.wrap_label(str(d), 11, UIKit.COL_MUTED))
		var key: String = LEGACY_KEYS[kind]
		var b := UIKit.btn("清掉「%s」的旧规则" % UIKit.s(g, "title"), "assistant.filter.legacy.%s" % key, "danger", 13, 42.0)
		b.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		b.pressed.connect(func() -> void: _write("filter.legacy.%s" % key, 1))
		card.add_child(b)
		page.add_child(card.get_parent())

# ── 喊话 ────────────────────────────────────────────────────────────────────

func _page_chat(page: VBoxContainer) -> void:
	var on := UIKit.b(_asst, "autoChat")
	var lines := _split_lines(UIKit.s(_asst, "chatLines"))
	if chat_edit_index >= lines.size():
		chat_edit_index = -1
	var card := _card()
	var top := _row()
	top.add_child(_set_switch("自动喊话", on, "assistant.chat_toggle", "chat.enabled"))
	top.add_child(_small("每"))
	top.add_child(_stepper(UIKit.i(_asst, "chatInterval", 60), "秒", CHAT_SECONDS, "assistant.chat.interval",
		"chat.interval", "隔几秒喊一句", 1, 3600))
	card.add_child(top)
	var opts: Array = []
	for ci in range(CHANNELS.size()):
		opts.append([ci, CHANNELS[ci]])
	card.add_child(_seg(opts, UIKit.i(_asst, "chatChannel"), "assistant.chat.channel", func(v: int) -> void: _write("chat.channel", v)))
	if on and lines.is_empty():
		card.add_child(UIKit.wrap_label("还没写喊话内容，现在什么都不会喊。", 12, UIKit.COL_DANGER))
	page.add_child(card.get_parent())

	var lc := _card("喊话内容，一句一句轮着喊")
	var editing := chat_edit_index
	var submit := func() -> void:
		var text := str(drafts.get("chat", "")).strip_edges()
		if text == "":
			return
		var next := lines.duplicate()
		if editing >= 0:
			next[editing] = text
		else:
			next.append(text)
		drafts.erase("chat")
		chat_edit_index = -1
		_write_text("chat.lines", "\n".join(PackedStringArray(next)))
		_rerender()
	var ir := _row()
	ir.add_child(_input("chat", "想喊什么，写在这里", "assistant.chat_input", submit))
	var ab := UIKit.btn("改好了" if editing >= 0 else "加一句", "assistant.chat_add", "jade", 13, 42.0)
	ab.pressed.connect(submit)
	ir.add_child(ab)
	lc.add_child(ir)
	for li in range(lines.size()):
		var r := _row()
		var line: String = lines[li]
		var eb := UIKit.btn("%d. %s" % [li + 1, line], "assistant.chat.line.%d" % li, "active" if editing == li else "subtle", 13, 42.0)
		eb.add_theme_color_override("font_color", UIKit.COL_TEXT)
		eb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		eb.clip_text = true
		eb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		eb.pressed.connect(func() -> void:
			chat_edit_index = li
			drafts["chat"] = line
			_rerender()
		)
		r.add_child(eb)
		var db := UIKit.btn("删掉", "assistant.chat.line.%d.delete" % li, "danger", 12, 42.0)
		db.pressed.connect(func() -> void:
			var next := lines.duplicate()
			next.remove_at(li)
			chat_edit_index = -1
			drafts.erase("chat")
			_write_text("chat.lines", "\n".join(PackedStringArray(next)))
		)
		r.add_child(db)
		lc.add_child(r)
	page.add_child(lc.get_parent())

# ── 兑换学艺 ────────────────────────────────────────────────────────────────

func _page_exchange(page: VBoxContainer) -> void:
	var kind := UIKit.i(_asst, "exchangeKind")
	var busy := UIKit.b(_asst, "exchanging")
	var ex := _card("自动兑换", "在杭州城用。自动跑到藏仙或试炼仙子那里，把包裹里的东西换完。")
	ex.add_child(_seg([[0, "谪仙露"], [1, "魔魄"], [2, "试炼石"]], kind, "assistant.exchange.kind",
		func(v: int) -> void: UIKit.act("assistant_exchange_select", "", v)))
	var r := _row()
	var start := UIKit.btn("▶ 开始兑换", "assistant.exchange.start", "jade", 14, 44.0)
	start.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	start.disabled = busy
	start.pressed.connect(func() -> void: UIKit.act("assistant_exchange", "", kind))
	r.add_child(start)
	var stop := UIKit.btn("■ 停止兑换", "assistant.exchange.stop", "danger", 14, 44.0)
	stop.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	stop.disabled = not busy
	stop.pressed.connect(func() -> void: UIKit.act("assistant_exchange", "", -1))
	r.add_child(stop)
	ex.add_child(r)
	page.add_child(ex.get_parent())

	var lc := _card("学习助手", "点一下就打开学技能的对话，不用跑去找师父。")
	lc.add_child(_seg([[0, "释家"], [1, "儒家"], [2, "道家"], [3, "生活"]], -1,
		"assistant.learn", func(v: int) -> void:
			UIKit.act("assistant_learn", "", v)
			_on_close.call()
	))
	page.add_child(lc.get_parent())

# ── 物品 ────────────────────────────────────────────────────────────────────

func _page_items(page: VBoxContainer) -> void:
	var items_d := UIKit.dict(_asst, "items")
	page.add_child(_seg(CONTAINERS, UIKit.i(items_d, "container", 1), "assistant.items.container",
		func(v: int) -> void: UIKit.act("assistant_items_op", "container", v)))
	var bar := _row()
	var shop_b := UIKit.btn("打开商店", "assistant.items.shop", "default", 13, 42.0)
	shop_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	shop_b.pressed.connect(func() -> void:
		var opts: Array = []
		var shops := UIKit.arr(items_d, "shops")
		for si in range(shops.size()):
			opts.append({"label": str(shops[si]), "value": si})
		_open_picker({
			"title": "打开哪家商店", "choices": opts, "current": UIKit.i(items_d, "shop"),
			"hud": "assistant.items.shop",
			"cb": func(v: Variant) -> void: UIKit.act("assistant_items_op", "shop", int(v)),
		})
	)
	bar.add_child(shop_b)
	var st_b := UIKit.btn("打开仓库", "assistant.items.storage", "default", 13, 42.0)
	st_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	st_b.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "storage"))
	bar.add_child(st_b)
	var rk_b := UIKit.btn("查看排行", "assistant.items.ranking", "default", 13, 42.0)
	rk_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rk_b.pressed.connect(func() -> void:
		UIKit.act("ranking_open")
		open_sheet.call("ranking")
	)
	bar.add_child(rk_b)
	page.add_child(bar)
	var fb := UIKit.s(items_d, "feedback")
	if fb != "":
		page.add_child(UIKit.wrap_label(fb, 12, UIKit.COL_GOLD))
	var can_use := UIKit.b(items_d, "canActivate")
	if not can_use:
		page.add_child(UIKit.label("只有包裹里的东西能在这里使用和卖掉", 12, UIKit.COL_MUTED))
	var rows := UIKit.arr(items_d, "rows")
	if rows.is_empty():
		page.add_child(UIKit.label("这一栏是空的", 13, UIKit.COL_MUTED))
	for r_v in rows:
		var it: Dictionary = r_v
		var idx := UIKit.i(it, "idx")
		var sel := UIKit.b(it, "selected")
		var r := _row()
		var rb := HintCard.item_button(it, _item_text(UIKit.arr(it, "columns"), sel), "assistant.items.row.%d" % idx, "active" if sel else "subtle", 13, 56.0)
		rb.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "select", idx))
		r.add_child(rb)
		if sel and can_use:
			var ub := UIKit.btn("使用", "assistant.items.use", "jade", 13, 42.0)
			ub.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "use", -1))
			r.add_child(ub)
			var sb := UIKit.btn("卖掉", "assistant.items.sell", "danger", 13, 42.0)
			sb.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "sell", -1))
			r.add_child(sb)
		page.add_child(r)

## The desktop's nine columns as two lines: what the thing is, then its
## qualities; the long 说明 in full for the chosen row alone.
static func _item_text(columns: Array, full: bool) -> String:
	if columns.size() < 9:
		return ""
	var named := func(at: int) -> String: return "%s %s" % [columns[at][0], columns[at][1]]
	var first := "%s ×%s    %s" % [columns[0][1], columns[2][1], columns[1][1]]
	var more: PackedStringArray = []
	for at in [3, 4, 5, 6, 7]:
		if str(columns[at][1]) != "":
			more.append(named.call(at))
	var text := first + "\n" + " · ".join(more)
	if full and str(columns[8][1]) != "":
		text += "\n" + named.call(8)
	return text

# ── 任务 ────────────────────────────────────────────────────────────────────

func _page_tasks(page: VBoxContainer) -> void:
	var td := UIKit.dict(_asst, "tasks")
	var sel_npc := UIKit.s(td, "selectedNpc")
	var bar := _row()
	var map_l := UIKit.label("这张图的任务：%s" % UIKit.s(td, "listedMap", UIKit.s(UIKit.dict(_snap, "hero"), "map")), 13, UIKit.COL_GOLD)
	map_l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bar.add_child(map_l)
	var who := UIKit.btn(sel_npc if sel_npc != "" else "找人", "assistant.tasks.npc", "gold" if sel_npc != "" else "default", 13, 42.0)
	who.pressed.connect(func() -> void:
		var opts: Array = []
		for n in UIKit.arr(td, "npcs"):
			opts.append({"label": str(n), "value": str(n)})
		_open_picker({
			"title": "要找谁", "choices": opts, "current": sel_npc, "columns": 4,
			"hud": "assistant.tasks.npc", "empty": "先点「刷新」，才有这张图的人名。",
			"cb": func(v: Variant) -> void: UIKit.act("assistant_tasks_op", "select:%s" % str(v)),
		})
	)
	bar.add_child(who)
	var rf := UIKit.btn("刷新", "assistant.tasks.refresh", "default", 13, 42.0)
	rf.pressed.connect(func() -> void: UIKit.act("assistant_tasks_op", "refresh"))
	bar.add_child(rf)
	var nv := UIKit.btn("走过去", "assistant.tasks.navigate", "jade", 13, 42.0)
	nv.disabled = sel_npc == ""
	nv.pressed.connect(func() -> void:
		UIKit.act("assistant_tasks_op", "nav:%s" % sel_npc)
		_on_close.call()
	)
	bar.add_child(nv)
	page.add_child(bar)
	var fb := UIKit.s(td, "feedback")
	if fb != "":
		page.add_child(UIKit.wrap_label(fb, 12, UIKit.COL_GOLD))

	var rows := UIKit.arr(td, "rows")
	if rows.is_empty():
		page.add_child(UIKit.label("还没有列表，点「刷新」", 13, UIKit.COL_MUTED))
		return
	page.add_child(UIKit.label("点一个任务就选中发任务的人，再点「走过去」", 12, UIKit.COL_MUTED))
	for ti in range(rows.size()):
		var t: Dictionary = rows[ti]
		var npc := UIKit.s(t, "npc")
		# No number yet is not the same as never done.
		var done := "    待同步"
		if t.get("completed") != null:
			done = "    完成过 %d 次" % UIKit.i(t, "completed")
		var b := UIKit.btn(
			"%d 级  %s    %s%s" % [UIKit.i(t, "level"), UIKit.s(t, "name"), npc, done],
			"assistant.tasks.row.%d" % ti, "active" if npc == sel_npc else "subtle", 13, 40.0)
		b.add_theme_color_override("font_color", UIKit.COL_TEXT)
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.clip_text = true
		b.pressed.connect(func() -> void: UIKit.act("assistant_tasks_op", "select:%s" % npc))
		page.add_child(b)

# ── 统计 ────────────────────────────────────────────────────────────────────

func _duration(sec: int) -> String:
	if sec >= 3600:
		return "%d 小时 %d 分" % [sec / 3600, sec % 3600 / 60]
	if sec >= 60:
		return "%d 分 %d 秒" % [sec / 60, sec % 60]
	return "%d 秒" % sec

func _stats_text() -> String:
	var text := "挂机 %s，其中打怪 %s\n击败 %d · 死亡 %d · 经验 %d · 元神 %d\n捡 %d 次 · 采 %d 次 · 挖 %d 次 · 剥 %d 次" % [
		_duration(UIKit.i(_asst, "statsRunningSec")), _duration(UIKit.i(_asst, "statsCombatSec")),
		UIKit.i(_asst, "statsKills"), UIKit.i(_asst, "statsDeaths"),
		UIKit.i(_asst, "statsExp"), UIKit.i(_asst, "statsNumen"),
		UIKit.i(_asst, "statsPickups"), UIKit.i(_asst, "statsGathers"),
		UIKit.i(_asst, "statsMines"), UIKit.i(_asst, "statsSkins"),
	]
	var hourly := UIKit.arr(_asst, "statsHourly")
	return text if hourly.is_empty() else text + "\n" + " · ".join(PackedStringArray(hourly))

func _page_stats(page: VBoxContainer) -> void:
	var card := _card()
	var r := _row()
	card.add_child(r)
	_stats_lbl = UIKit.wrap_label(_stats_text(), 13, UIKit.COL_TEXT, "assistant.stats")
	r.add_child(_stats_lbl)
	var ref := UIKit.btn("刷新", "assistant.stats_refresh", "default", 13, 42.0)
	ref.pressed.connect(func() -> void: UIKit.act("assistant_stats", "refresh"))
	r.add_child(ref)
	var clr := UIKit.btn("重新算", "assistant.stats_clear", "danger", 13, 42.0)
	clr.pressed.connect(func() -> void: UIKit.act("assistant_stats", "clear"))
	clr.custom_minimum_size = Vector2(104, 42)
	if _wait("stats") != "":
		clr.disabled = true
		LoadingRing.on_button(clr, _wait("stats"))
	r.add_child(clr)
	page.add_child(card.get_parent())
	var cols := _row(10)
	for spec in [["打了哪些怪", "namedKills"], ["捡了什么", "namedItems"], ["用了什么", "namedUses"]]:
		var c := _card(spec[0])
		var list := UIKit.arr(_asst, spec[1])
		if list.is_empty():
			c.add_child(UIKit.label("还没有", 12, UIKit.COL_MUTED))
		for n_v in list:
			var n: Dictionary = n_v
			var lr := _row()
			var nl := UIKit.label(UIKit.s(n, "name"), 12, UIKit.COL_TEXT)
			nl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			nl.clip_text = true
			lr.add_child(nl)
			lr.add_child(UIKit.label("%d" % UIKit.i(n, "amount"), 12, UIKit.COL_GOLD))
			c.add_child(lr)
		cols.add_child(c.get_parent())
	page.add_child(cols)
