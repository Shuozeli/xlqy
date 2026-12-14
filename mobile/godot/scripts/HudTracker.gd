class_name HudTracker
extends PanelContainer
## 日常追踪 beside the minimap: today's chosen tasks with progress, 活跃度 and
## claimable chests. The title folds the list, a row opens 日常福利.

signal request_sheet(sheet_name: Variant)

const WIDTH := 196.0
const ROWS := 3

var head: Button = null
var rows: Array[Button] = []
var folded := false

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	custom_minimum_size = Vector2(WIDTH, 0)
	size_flags_vertical = Control.SIZE_SHRINK_BEGIN
	add_theme_stylebox_override("panel", UIKit.style_box(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 8, 1, 4, 3))
	visible = false
	UIKit.tag_hud(self, "hud.tracker")
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 0)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(box)
	head = _flat("hud.tracker.head", UIKit.COL_GOLD)
	head.pressed.connect(func() -> void:
		folded = not folded
		UIKit.mark_dirty()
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

func sync(tracker: Dictionary) -> void:
	var list := UIKit.arr(tracker, "rows")
	var chests := UIKit.i(tracker, "chests")
	var show := not list.is_empty() or chests > 0
	if visible != show:
		visible = show
		UIKit.mark_dirty()
	if not show:
		return
	var points := UIKit.arr(tracker, "points")
	head.text = "%s 日常追踪  活跃 %d/%d" % [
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
			row.add_theme_color_override("font_color", UIKit.COL_GOLD)
			continue
		var task: Dictionary = list[i]
		var progress := UIKit.arr(task, "progress")
		var done := UIKit.b(task, "done")
		row.text = "%s %s %s" % [
			UIKit.s(task, "tag"),
			UIKit.s(task, "title"),
			"完成" if done else "%d/%d" % [int(progress[0]), int(progress[1])],
		]
		row.add_theme_color_override("font_color", UIKit.COL_JADE if done else UIKit.COL_TEXT)
