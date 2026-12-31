extends SceneTree
## The game with an eye on its own screen, for `XLQY_E2E_HEADLESS=draw`: twice a
## second it reads the picture back and writes to the log which round keys, stick
## or maps are a plain white rectangle. That is how Godot draws a picture that
## was freed while something still shows it.

const EVERY_MS := 500
## Just outside a round key, where its picture has nothing.
const RIM := 6.0

var _next_ms := 0
var _names := {}

func _initialize() -> void:
	RenderingServer.frame_post_draw.connect(_after_draw)
	change_scene_to_file("res://scenes/Boot.tscn")

func _after_draw() -> void:
	for look: String in BakedFace.looks:
		if not _names.has(look):
			_names[look] = true
			print("[look] ", look)
	if Time.get_ticks_msec() < _next_ms:
		return
	_next_ms = Time.get_ticks_msec() + EVERY_MS
	var screen := root.get_texture().get_image()
	var white: Array[String] = []
	var seen := 0
	for part: Control in _parts(root, []):
		seen += 1
		if _is_white(part, screen):
			white.append(str(part.get_meta("hud_id", part.get_script().get_global_name())))
	print("[watch] ", JSON.stringify({
		"at": Time.get_ticks_msec() / 1000.0,
		"white": white,
		"seen": seen,
		"looks": BakedFace.looks.size(),
		"names": _names.size(),
		"textureMiB": Performance.get_monitor(Performance.RENDER_TEXTURE_MEM_USED) / 1048576.0,
		"heapMiB": OS.get_static_memory_usage() / 1048576.0,
	}))

func _parts(node: Node, found: Array) -> Array:
	if node is RoundButton or node is OuterHud.JoystickPad or node is MinimapCanvas or node is BigMapCanvas or node is WorldMapCanvas:
		if node.is_visible_in_tree():
			found.append(node)
	for child in node.get_children():
		_parts(child, found)
	return found

func _is_white(part: Control, screen: Image) -> bool:
	var round_one := part is RoundButton or part is OuterHud.JoystickPad
	var place := Rect2(Vector2.ZERO, part.size).grow(RIM if round_one else -RIM)
	var to_screen := part.get_viewport().get_screen_transform() * part.get_global_transform_with_canvas()
	var looked := 0
	for corner: Vector2 in [Vector2(0, 0), Vector2(1, 0), Vector2(0, 1), Vector2(1, 1)]:
		var at := Vector2i(to_screen * (place.position + place.size * corner))
		if not Rect2i(Vector2i.ZERO, screen.get_size()).has_point(at):
			continue
		looked += 1
		var pixel := screen.get_pixelv(at)
		if minf(pixel.r, minf(pixel.g, pixel.b)) < 0.99:
			return false
	return looked > 1
