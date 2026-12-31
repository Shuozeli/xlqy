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

	var scroll_parts := PageKit.list("", 10)
	_scroll = scroll_parts[0]
	var page: VBoxContainer = scroll_parts[1]
	var area := MarginContainer.new()
	area.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	area.size_flags_vertical = Control.SIZE_EXPAND_FILL
	right.add_child(area)
	area.add_child(_scroll)
	if _wait("veil") != "" and not tab in ["items", "tasks", "stats"]:
		area.add_child(LoadingRing.veil(_wait("veil"), "assistant.veil"))
	_scroll_tab = tab
	match tab:
		"basic": AssistantCombatPages.page_basic(self, page)
		"med": AssistantCombatPages.page_medicine(self, page)
		"guard": AssistantCombatPages.page_guard(self, page)
		"skills": AssistantCombatPages.page_skills(self, page)
		"filters": AssistantCombatPages.page_filters(self, page)
		"chat": AssistantUtilPages.page_chat(self, page)
		"exchange": AssistantUtilPages.page_exchange(self, page)
		"items": AssistantUtilPages.page_items(self, page)
		"tasks": AssistantUtilPages.page_tasks(self, page)
		"stats": AssistantUtilPages.page_stats(self, page)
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
		shown["quick"] = AssistantCombatPages.quick_names(_snap)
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
		var st := AssistantUtilPages.stats_text(_asst)
		if _stats_lbl.text != st:
			_stats_lbl.text = st

func _build_rail() -> Control:
	var parts := PageKit.list("", 5, 126.0)
	var rail_sc: ScrollContainer = parts[0]
	var rail: VBoxContainer = parts[1]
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

func _flow() -> HFlowContainer:
	var f := HFlowContainer.new()
	f.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	f.add_theme_constant_override("h_separation", 8)
	f.add_theme_constant_override("v_separation", 8)
	return f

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
	var sc := PageKit.scroll()
	sc.size_flags_vertical = Control.SIZE_FILL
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
