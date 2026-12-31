class_name KeyboardLift
extends RefCounted
## Android's keyboard covers the lower half of a landscape screen, and the app
## draws behind it. While an input box has the focus, its layer moves up just
## far enough to show the box and, where there is room, the card around it.

const GAP := 6.0

var _layer: Control = null
var _lift: float = 0.0

## `keyboard_px` is the keyboard's height in device pixels, 0 when closed.
func follow(ui_layer: CanvasLayer, keyboard_px: int, window_h: float) -> void:
	var viewport := ui_layer.get_viewport()
	var box := viewport.gui_get_focus_owner()
	if not (box is LineEdit or box is TextEdit):
		box = null
	var layer: Control = null
	if keyboard_px > 0 and window_h > 0.0 and box != null:
		layer = _layer_of(ui_layer, box)
	if layer != _layer:
		_move(0.0)
		_layer = layer
	if layer == null:
		return
	var screen_h := viewport.get_visible_rect().size.y
	var free_h := screen_h * (1.0 - float(keyboard_px) / window_h)
	var held := _held_bottoms(box, layer, free_h - 2.0 * GAP)
	var hidden := held.x + _lift + GAP - free_h
	if hidden > 0.0:
		hidden += held.y - held.x
	_move(maxf(0.0, hidden))

func _move(lift: float) -> void:
	if is_instance_valid(_layer) and absf(lift - _lift) > 0.5:
		_layer.position.y += _lift - lift
		_lift = lift
	elif not is_instance_valid(_layer):
		_lift = 0.0

static func _layer_of(ui_layer: CanvasLayer, box: Control) -> Control:
	var node: Node = box
	while node != null and node.get_parent() != ui_layer:
		node = node.get_parent()
	return node as Control

## Two bottom edges. x: of the box with the cards around it that fit into the
## free height, such as the row of the chat line. y: of what also fits below it
## in the next larger card, such as the keys of a question.
static func _held_bottoms(box: Control, layer: Control, free_h: float) -> Vector2:
	var held := box.get_global_rect()
	var node := box.get_parent()
	while node is Control and node != layer:
		var around := (node as Control).get_global_rect()
		if around.size.y > free_h:
			return Vector2(held.end.y, clampf(around.end.y, held.end.y, held.position.y + free_h))
		held = around
		node = node.get_parent()
	return Vector2(held.end.y, held.end.y)
