extends SceneTree
## Checks of suite 34 that need no game, only a client that draws: each writes
## `[check] {"name": …, "found": …}` to the log.

const KEY_AT := Vector2(40, 40)

## The texture cache at its worst: it forgets every picture at once.
class Forgetful extends Node:
	var gone := false
	func get_texture(uri: String) -> Texture2D:
		if gone or uri.contains("phone-"):
			return null
		var image := Image.create_empty(32, 32, false, Image.FORMAT_RGBA8)
		image.fill(Color(0.2, 0.4, 0.2))
		return ImageTexture.create_from_image(image)
	func texture_failed(_uri: String) -> bool:
		return true

var _stage := SubViewport.new()

func _initialize() -> void:
	_run()

func _run() -> void:
	_stage.size = Vector2i(400, 300)
	_stage.render_target_update_mode = SubViewport.UPDATE_ALWAYS
	root.add_child(_stage)
	UIKit.bridge = Forgetful.new()
	root.add_child(UIKit.bridge)
	await _a_key_outlives_its_look()
	await _an_icon_read_again()
	await _an_amount_without_its_icon()
	await _maps_hold_their_ground()
	_bad_pictures()
	quit()

func _tell(name: String, found: Variant) -> void:
	print("[check] ", JSON.stringify({"name": name, "found": found}))

func _frames(count: int) -> void:
	for frame in count:
		await process_frame
	await RenderingServer.frame_post_draw

func _key(at: Vector2) -> RoundButton:
	var key := RoundButton.new().setup(60.0, "", "", false, 14).with_glyph("jump")
	key.position = at
	_stage.add_child(key)
	return key

func _is_white(at: Vector2) -> bool:
	return _stage.get_texture().get_image().get_pixelv(Vector2i(at)).is_equal_approx(Color.WHITE)

func _a_key_outlives_its_look() -> void:
	var still := _key(KEY_AT)
	var busy := _key(Vector2(200, 40))
	await _frames(6)
	for px in 120:
		busy.font_px = 100 + px
		busy.queue_redraw()
		await _frames(3)
	_tell("a key nobody draws anew is white after 120 other looks", _is_white(KEY_AT - Vector2(4, 4)))
	_tell("pictures held after 120 looks are too many", BakedFace.looks.size() > 97)
	still.free()
	busy.free()

func _an_icon_read_again() -> void:
	var key := _key(KEY_AT)
	key.with_glyph("")
	BakedFace.looks.clear()
	for turn in 20:
		key.show_icon("a" if turn % 2 == 0 else "b")
		await _frames(4)
	_tell("looks of two icons shown in turn", BakedFace.looks.size())
	key.free()

func _an_amount_without_its_icon() -> void:
	UIKit.bridge.gone = true
	var key := _key(KEY_AT)
	key.show_icon("missing")
	BakedFace.looks.clear()
	for amount in 20:
		key.text = "×%d" % amount
		key.queue_redraw()
		await _frames(4)
	_tell("looks of an amount that counts", BakedFace.looks.size())
	key.free()
	UIKit.bridge.gone = false

func _maps_hold_their_ground() -> void:
	var section := {"imgUri": "map", "worldW": 1000.0, "worldH": 1000.0, "heroX": 500.0, "heroY": 500.0}
	var small := MinimapCanvas.new()
	small.mm_data = section
	var big := BigMapCanvas.new()
	big.mm = section
	var world := WorldMapCanvas.new()
	world.place = {"w": 100.0, "h": 100.0, "x": 60.0, "y": 60.0}
	for map: Control in [small, big, world]:
		map.bridge = UIKit.bridge
		map.size = Vector2(100, 100)
		_stage.add_child(map)
		await _frames(6)
		_tell("%s is white while nobody draws it anew" % map.get_script().get_global_name(), _is_white(Vector2(20, 20)))
		map.free()

func _bad_pictures() -> void:
	var empty := Image.create_empty(20, 20, false, Image.FORMAT_RGBA8)
	var white := Image.create_empty(20, 20, false, Image.FORMAT_RGBA8)
	white.fill(Color.WHITE)
	var round_one := Image.create_empty(20, 20, false, Image.FORMAT_RGBA8)
	round_one.fill_rect(Rect2i(5, 5, 10, 10), Color.RED)
	_tell("empty, white and round pictures are sound", [empty, white, round_one].map(BakedFace.is_sound))
