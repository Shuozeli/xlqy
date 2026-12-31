class_name SlotLight
extends Control

## The light around a precious item, as on the desktop. `light` comes with the
## item (`slot_aura/grade.rs`): 1 宝 2 仙 3 神 4 神兽, +8 enchanted, +16 three
## gold lines, 0 for none. The shader runs by itself; nothing is drawn anew.

const FRONT := 32

static var _material: ShaderMaterial = null
var look := 0

## On a cell or on the box of an icon, whose picture is there already.
static func put(on: Control, light: int) -> void:
	if light == 0:
		return
	var back := SlotLight.new(light)
	on.add_child(back)
	on.move_child(back, 0)
	var front := SlotLight.new(light + FRONT)
	on.add_child(front)
	if on is Container:
		back.custom_minimum_size = on.custom_minimum_size
		front.custom_minimum_size = on.custom_minimum_size

func _init(with_look: int) -> void:
	look = with_look
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	if _material == null:
		_material = ShaderMaterial.new()
		_material.shader = load("res://shaders/slot_light.gdshader")
	material = _material

func _draw() -> void:
	var slot := size.floor().min(Vector2(500, 500))
	# Room for the stars on the border; the shader counts it the same way.
	var room := 7.0 * clampf(minf(slot.x, slot.y) / 40.0, 0.7, 1.7)
	var from := Vector2(-room, -room)
	var to := slot - from
	var code := Vector2(slot.x, slot.y + 512.0 * look) * 2.0
	draw_primitive(
		PackedVector2Array([from, Vector2(to.x, from.y), to, Vector2(from.x, to.y)]),
		PackedColorArray([Color.WHITE]),
		PackedVector2Array([code, code + Vector2.RIGHT, code + Vector2.ONE, code + Vector2.DOWN])
	)
