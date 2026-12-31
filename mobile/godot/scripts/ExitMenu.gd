class_name ExitMenu
extends Control
## The desktop's Esc menu for the Back key: shown when nothing else is open.

signal chosen(id: String)

## Where `MessageStrip` lies while the menu is open: above the card.
var strip_gap: Control = null

const ROWS := [
	["settings", "系统设置", "default"],
	["login", "返回登录", "default"],
	["quit", "退出游戏", "danger"],
	["return", "返回游戏", "gold"],
]

func _init() -> void:
	visible = false
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_IGNORE

func open() -> void:
	UIKit.clear_children(self, true)
	var shade := ColorRect.new()
	shade.color = Color(0, 0, 0, 0.58)
	shade.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shade.mouse_filter = Control.MOUSE_FILTER_STOP
	add_child(shade)
	strip_gap = Control.new()
	strip_gap.mouse_filter = Control.MOUSE_FILTER_IGNORE
	strip_gap.set_anchors_and_offsets_preset(Control.PRESET_TOP_WIDE)
	strip_gap.offset_top = 12.0
	strip_gap.offset_bottom = 56.0
	shade.add_child(strip_gap)
	var center := CenterContainer.new()
	center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shade.add_child(center)
	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 18, 14, "sheet.exit")
	FrameArt.dress(card, "window")
	card.custom_minimum_size = Vector2(320, 0)
	center.add_child(card)
	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 10)
	card.add_child(v)
	for row in ROWS:
		var id: String = row[0]
		var b := UIKit.btn(row[1], "exit.%s" % id, row[2], 16, 48.0)
		b.pressed.connect(func() -> void:
			close()
			chosen.emit(id)
		)
		v.add_child(b)
	visible = true
	UIKit.mark_dirty()

func close() -> void:
	if not visible:
		return
	visible = false
	UIKit.clear_children(self, true)
	UIKit.mark_dirty()
