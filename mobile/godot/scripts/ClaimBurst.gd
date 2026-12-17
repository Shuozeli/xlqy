class_name ClaimBurst
extends RefCounted
## The desktop's reward animation: the words rise from the key and fade.

const RISE := 46.0
const SECONDS := 1.1

static func show(from: Control, words: String) -> void:
	# Its own layer: the page under it is rebuilt when the answer arrives.
	var layer := CanvasLayer.new()
	layer.layer = 60
	from.get_tree().root.add_child(layer)
	var l := UIKit.label(words, 20, UIKit.COL_GOLD, "claim.burst")
	l.add_theme_color_override("font_outline_color", Color.BLACK)
	l.add_theme_constant_override("outline_size", 8)
	l.mouse_filter = Control.MOUSE_FILTER_IGNORE
	layer.add_child(l)
	var view := from.get_viewport_rect().size
	var need := l.get_minimum_size()
	var at := from.get_global_rect().get_center() - need * 0.5
	l.position = at.clamp(Vector2(8, 8 + RISE), (view - need - Vector2(8, 8)).max(Vector2(8, 8 + RISE)))
	var tween := l.create_tween().set_parallel()
	tween.tween_property(l, "position:y", l.position.y - RISE, SECONDS).set_ease(Tween.EASE_OUT).set_trans(Tween.TRANS_CUBIC)
	tween.tween_property(l, "modulate:a", 0.0, SECONDS * 0.4).set_delay(SECONDS * 0.6)
	tween.chain().tween_callback(func() -> void:
		layer.queue_free()
		UIKit.mark_dirty()
	)
