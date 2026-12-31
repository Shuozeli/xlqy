class_name WaitPlaque
extends PanelContainer
## 「正在处理…」 at the place of the tap: the server has not answered it yet.
## One small plate over everything, so that every window has it. It takes no
## touch. When it shows is decided by the client (`xlqy_app::AnswerWatch`), as
## for the desktop (`screen_ui/answer_note.rs`).

## Free place between the finger and the plate: a finger covers more than a
## pointer does.
const AWAY := 46.0
const MARGIN := 6.0
const PX := 14

var tapped := Vector2.ZERO
var shown := ""

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	visible = false
	add_theme_stylebox_override("panel", UIKit.style_box(UIKit.COL_BG_DARK, UIKit.COL_GOLD_DIM, 14, 1, 12, 5))
	UIKit.tag_hud(self, "hud.waiting")

func _input(event: InputEvent) -> void:
	if event is InputEventScreenTouch and (event as InputEventScreenTouch).pressed:
		tapped = (event as InputEventScreenTouch).position
	elif event is InputEventMouseButton and (event as InputEventMouseButton).pressed:
		tapped = (event as InputEventMouseButton).position

## Once a frame, with what there is to say; empty for nothing.
func follow(text: String) -> void:
	if text == shown:
		return
	var came_up := shown == ""
	shown = text
	visible = text != ""
	for child in get_children():
		remove_child(child)
		child.queue_free()
	if visible:
		add_child(LoadingRing.line(text, PX, "hud.waiting.text"))
		_place(came_up)
	UIKit.mark_dirty()

## Over the tap, under it where the screen ends. A longer text later grows
## from the same middle.
func _place(came_up: bool) -> void:
	var middle := position + size * 0.5
	size = get_combined_minimum_size()
	var room := get_viewport_rect().size
	if came_up:
		var above := tapped.y - AWAY - size.y
		position = Vector2(tapped.x - size.x * 0.5, above if above >= MARGIN else tapped.y + AWAY)
	else:
		position = middle - size * 0.5
	var last := (room - size - Vector2(MARGIN, MARGIN)).max(Vector2(MARGIN, MARGIN))
	position = position.clamp(Vector2(MARGIN, MARGIN), last)
