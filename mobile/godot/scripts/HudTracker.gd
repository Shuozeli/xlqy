class_name HudTracker
extends PanelContainer
## The one current goal, under the hero card: its row opens 任务, 自动 starts
## 自动任务. A newcomer without a quest is led to the first one by either.
## 日常 below it is folded: today's chosen tasks with progress, 活跃度 and
## claimable chests; a row opens 日常福利.

signal request_sheet(sheet_name: Variant)

const WIDTH := 250.0
const ROWS := 3

var head: Button = null
var rows: Array[Button] = []
var quest_row: Button = null
var auto_btn: Button = null
var status_row: Label = null
var quest_idx := -1
## Whom a newcomer without a quest asks first; empty for everybody else.
var tip_npc := ""
var guiding := false
var folded := true
## What the last sync showed: a tap on the heading draws it again at once.
var shown: Array[Dictionary] = [{}, {}]

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	custom_minimum_size = Vector2(WIDTH, 0)
	size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	add_theme_stylebox_override("panel", UIKit.style_box(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 8, 1, 4, 3))
	FrameArt.dress(self, "panel")
	visible = false
	UIKit.tag_hud(self, "hud.tracker")
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 0)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(box)
	var quest_box := HBoxContainer.new()
	quest_box.add_theme_constant_override("separation", 3)
	quest_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	box.add_child(quest_box)
	quest_row = _flat("hud.quest", UIKit.COL_GOLD)
	quest_row.custom_minimum_size = Vector2(0, 44)
	quest_row.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	quest_row.pressed.connect(func() -> void:
		if tip_npc != "":
			UIKit.act("guide_find", tip_npc)
		else:
			request_sheet.emit("tasks")
	)
	quest_box.add_child(quest_row)
	auto_btn = UIKit.btn("自动", "hud.quest.auto", "gold", 14, 44.0)
	auto_btn.custom_minimum_size = Vector2(62, 44)
	auto_btn.pressed.connect(func() -> void:
		if guiding:
			UIKit.act("guide_stop")
		elif tip_npc != "":
			UIKit.act("guide_find", tip_npc)
		elif quest_idx >= 0:
			UIKit.act("guide_quest", "", quest_idx)
	)
	quest_box.add_child(auto_btn)
	status_row = UIKit.wrap_label("", 13, UIKit.COL_JADE)
	status_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	status_row.visible = false
	UIKit.tag_hud(status_row, "hud.quest.status")
	box.add_child(status_row)
	head = _flat("hud.tracker.head", UIKit.COL_GOLD)
	head.pressed.connect(func() -> void:
		folded = not folded
		UIKit.mark_dirty()
		sync(shown[0], shown[1])
	)
	box.add_child(head)
	for i in range(ROWS + 1):
		var row := _flat("hud.tracker.row.%d" % i, UIKit.COL_TEXT)
		row.pressed.connect(func() -> void:
			UIKit.act("activity_open")
			request_sheet.emit("activity")
		)
		box.add_child(row)
		rows.append(row)

func _flat(id: String, col: Color) -> Button:
	var b := Button.new()
	b.focus_mode = Control.FOCUS_NONE
	b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	b.clip_text = true
	b.custom_minimum_size = Vector2(0, 27)
	b.add_theme_font_size_override("font_size", 14)
	b.add_theme_color_override("font_color", col)
	for st in ["normal", "hover", "pressed", "focus"]:
		b.add_theme_stylebox_override(st, UIKit.style_box(Color(0, 0, 0, 0), Color(0, 0, 0, 0), 4, 0, 5, 0))
	UIKit.tag_hud(b, id)
	return b

## The quest rows. Returns whether they are shown.
func _sync_guide(guide: Dictionary) -> bool:
	guiding = UIKit.b(guide, "active")
	var tip := UIKit.dict(guide, "tip")
	tip_npc = UIKit.s(tip, "npc") if not guiding else ""
	var quest := tip if not tip.is_empty() else UIKit.dict(guide, "quest")
	quest_idx = UIKit.i(quest, "idx", -1) if not quest.is_empty() else -1
	var title := UIKit.s(quest, "title") if not quest.is_empty() else "自动寻路"
	var goal := UIKit.s(quest, "goal")
	_set_text(quest_row, "当前目标：%s" % title if goal == "" else "当前目标：%s\n%s" % [title, goal])
	_set_text(auto_btn, "停止" if guiding else ("前往" if tip_npc != "" else "自动"))
	var status := UIKit.s(guide, "status") if guiding else ""
	var route := UIKit.arr(guide, "route")
	if route.size() > 1:
		status += "（还要过 %d 张图）" % route.size()
	if status_row.text != status:
		status_row.text = status
		UIKit.mark_dirty()
	status_row.add_theme_color_override(
		"font_color", UIKit.COL_GOLD if UIKit.b(guide, "waiting") else UIKit.COL_JADE
	)
	_show(status_row, status != "")
	var on := guiding or not quest.is_empty()
	_show(quest_row, on)
	_show(auto_btn, on)
	return on

func daily_open() -> bool:
	return visible and head.visible and not folded

func _set_text(b: Button, text: String) -> void:
	if b.text != text:
		b.text = text
		UIKit.mark_dirty()

func _show(node: Control, want: bool) -> void:
	if node.visible != want:
		node.visible = want
		UIKit.mark_dirty()

func sync(tracker: Dictionary, guide: Dictionary) -> void:
	shown = [tracker, guide]
	var quest_on := _sync_guide(guide)
	var list := UIKit.arr(tracker, "rows")
	var chests := UIKit.i(tracker, "chests")
	var daily := not list.is_empty() or chests > 0
	var show := daily or quest_on
	if visible != show:
		visible = show
		UIKit.mark_dirty()
	if not show:
		return
	_show(head, daily)
	var points := UIKit.arr(tracker, "points")
	head.text = "%s 日常  活跃 %d/%d" % [
		"＋" if folded else "－",
		int(points[0]) if points.size() > 0 else 0,
		int(points[1]) if points.size() > 1 else 100,
	]
	for i in range(ROWS + 1):
		var row := rows[i]
		var want := not folded and (i < mini(list.size(), ROWS) or (i == ROWS and chests > 0))
		if row.visible != want:
			row.visible = want
			UIKit.mark_dirty()
		if not want:
			continue
		if i == ROWS:
			row.text = "领宝箱（%d）" % chests
			UIKit.tint(row, "font_color", UIKit.COL_GOLD)
			continue
		var task: Dictionary = list[i]
		var progress := UIKit.arr(task, "progress")
		var done := UIKit.b(task, "done")
		row.text = "%s %s %s" % [
			UIKit.s(task, "tag"),
			UIKit.s(task, "title"),
			"完成" if done else "%d/%d" % [int(progress[0]), int(progress[1])],
		]
		UIKit.tint(row, "font_color", UIKit.COL_JADE if done else UIKit.COL_TEXT)
