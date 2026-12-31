class_name TitleStage
extends Control

## The preview of 称号殿: the title as it floats over a head, with the ring
## under the feet and the burst when it is put on. Drawn by `title_view.rs`.

var title := ""
var tier := 0
var _letters := Control.new()

func _init(shown_title: String, shown_tier: int, size_min: Vector2) -> void:
	title = shown_title
	tier = shown_tier
	custom_minimum_size = size_min
	clip_contents = true
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	_letters.mouse_filter = Control.MOUSE_FILTER_IGNORE
	_letters.material = TitleLetters.material()
	_letters.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_letters.draw.connect(func() -> void:
		UIKit.bridge.draw_title_letters(_letters, title, tier, size))
	add_child(_letters)

func _process(_delta: float) -> void:
	if is_visible_in_tree():
		queue_redraw()
		_letters.queue_redraw()

func _draw() -> void:
	draw_rect(Rect2(Vector2.ZERO, size), Color(0.03, 0.045, 0.07))
	UIKit.bridge.draw_title_light(self, title, tier, size)
