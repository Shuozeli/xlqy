class_name PowerChange
extends Control

## The celebration of a higher combat power, over every window, as on the
## desktop. Drawn by `power_view.rs`.

var _beside: Control
var _shown := false

## `beside` shows the combat power all the time.
static func over(hud: Control, beside: Control) -> void:
	var layer := CanvasLayer.new()
	layer.layer = 55
	hud.add_child(layer)
	var change := PowerChange.new()
	change._beside = beside
	change.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	change.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(change)

func _process(_delta: float) -> void:
	var now: bool = UIKit.bridge != null and UIKit.bridge.power_change_shown()
	# Once more afterwards, to wipe it away.
	if now or _shown:
		queue_redraw()
	_shown = now

func _draw() -> void:
	if _shown:
		var at := _beside.get_global_rect()
		UIKit.bridge.draw_power_change(
			self, _beside.get_theme_font("font"), size, Vector2(at.end.x + 8.0, at.get_center().y)
		)
