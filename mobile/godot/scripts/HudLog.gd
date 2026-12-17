class_name HudLog
extends PanelContainer
## The always-visible message block above the chat key: 公告, the last two chat
## lines and the last two system lines (experience, items, money, why an action
## failed). Display only; every tap goes through to the world.

const LINE_H := 18.0
const LINE_PX := 14
const LINES := 5

var rows: Array[Label] = []
var sig: int = 0

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	show_background(true)
	visible = false
	UIKit.tag_hud(self, "hud.log")
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 0)
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(box)
	for i in range(LINES):
		var lbl := Label.new()
		lbl.custom_minimum_size = Vector2(0, LINE_H)
		lbl.clip_text = true
		lbl.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		lbl.add_theme_font_size_override("font_size", LINE_PX)
		lbl.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.9))
		lbl.add_theme_constant_override("outline_size", 3)
		lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
		lbl.visible = false
		box.add_child(lbl)
		rows.append(lbl)

## 聊天背景: the dark block behind the lines.
func show_background(on: bool) -> void:
	var sb := UIKit.style_box(Color(0.02, 0.03, 0.05, 0.42 if on else 0.0), Color(0, 0, 0, 0), 8, 0, 8, 4)
	add_theme_stylebox_override("panel", sb)

func sync(log_d: Dictionary) -> void:
	var lines: Array = UIKit.arr(log_d, "gm").slice(-1) + UIKit.arr(log_d, "chat").slice(-2) + UIKit.arr(log_d, "system").slice(-2)
	var next := lines.hash()
	if next == sig:
		return
	sig = next
	visible = not lines.is_empty()
	for i in range(rows.size()):
		rows[i].visible = i < lines.size()
		if i < lines.size():
			rows[i].text = UIKit.s(lines[i], "text")
			rows[i].add_theme_color_override("font_color", Color.from_string(UIKit.s(lines[i], "color"), UIKit.COL_TEXT))
	UIKit.mark_dirty()
