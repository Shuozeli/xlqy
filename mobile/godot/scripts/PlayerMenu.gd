class_name PlayerMenu
extends PanelContainer
## The desktop's player menu, opened by a tap on a person in the world or on a
## row of the team list. Rust decides what it offers (`player_menu.rs`).

signal chosen(action: Dictionary, player: String)

const COLUMNS := 3
const KEY := Vector2(92, 44)
## These cannot be taken back, so they ask once more.
const ASK := ["kick", "transfer", "leave"]

var player: String = ""
var sig: int = 0

func _init() -> void:
	visible = false
	mouse_filter = Control.MOUSE_FILTER_STOP
	add_theme_stylebox_override("panel", UIKit.style_box(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 10, 1, 10, 8))
	UIKit.tag_hud(self, "player_menu")

func sync(menu: Dictionary) -> void:
	if menu.is_empty():
		dismiss()
		return
	if visible and menu.hash() == sig:
		return
	sig = menu.hash()
	player = UIKit.s(menu, "name")
	UIKit.clear_children(self, true)
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 6)
	add_child(box)
	box.add_child(UIKit.label(player, 14, UIKit.COL_GOLD, "player_menu.name"))
	var grid := GridContainer.new()
	grid.columns = COLUMNS
	grid.add_theme_constant_override("h_separation", 6)
	grid.add_theme_constant_override("v_separation", 6)
	box.add_child(grid)
	for action: Dictionary in UIKit.arr(menu, "actions"):
		grid.add_child(_key(action))
	visible = true
	_place(UIKit.arr(menu, "at"))
	UIKit.mark_dirty()

func _key(action: Dictionary) -> Button:
	var id := UIKit.s(action, "id")
	var label := UIKit.s(action, "label")
	var ask := ASK.has(id)
	var b := UIKit.btn(label, "player_menu.%s" % id, "danger" if ask else "default", 14, KEY.y)
	b.custom_minimum_size = KEY
	b.pressed.connect(func() -> void:
		if ask and not b.has_meta("asked"):
			b.set_meta("asked", true)
			b.text = "确认%s" % label
			UIKit.mark_dirty()
			return
		var name_now := player
		dismiss()
		chosen.emit(action, name_now)
	)
	return b

## Beside the finger, inside the screen.
func _place(at: Array) -> void:
	reset_size()
	var room := get_viewport_rect().size
	var tap := Vector2(float(at[0]), float(at[1])) / get_window().content_scale_factor if at.size() >= 2 else room * 0.5
	var x := tap.x + 28.0
	if x + size.x > room.x - 8.0:
		x = tap.x - 28.0 - size.x
	position = Vector2(
		clampf(x, 8.0, maxf(8.0, room.x - size.x - 8.0)),
		clampf(tap.y - size.y * 0.5, 8.0, maxf(8.0, room.y - size.y - 8.0))
	)

func dismiss() -> void:
	if not visible:
		return
	visible = false
	sig = 0
	UIKit.clear_children(self, true)
	UIKit.mark_dirty()

## Close it here and in the model, which may already show another player.
func close() -> void:
	if visible:
		UIKit.act("player_menu_close", player)
		dismiss()
