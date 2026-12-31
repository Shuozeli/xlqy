class_name BakedFace
## A picture of a HUD part whose look rarely changes (round keys, the joystick's
## plate). Every circle, arc and line of them is a draw call of its own, about
## ten a key in every frame; the picture is one.
##
## Each part has a `BakedFace` of its own, because it holds the picture as long
## as the part shows it: a picture that nobody holds is freed, and Godot draws a
## white square for it until the part is drawn anew.
##
## `draw` returns false until the picture is ready: draw the part itself then.

## Room around the part for rims, captions and their outlines.
const PAD := 12.0
## Pictures kept for parts that show another look at the moment.
const MAX_LOOKS := 96
## A look that never bakes well stays drawn by its part.
const MAX_TRIES := 3

## Name of a look -> its picture; the one used last is at the end.
static var looks: Dictionary = {}
static var pending: Dictionary = {}
static var failures: Dictionary = {}

## The picture the part shows now.
var shown: Texture2D = null

## Draws `ci` from the picture of `look`. The name has to tell everything that
## `paint` draws, and only that: a number that goes on counting (an instance id,
## the time, an amount) makes a new picture each time. `paint` takes the
## CanvasItem to draw on; `size` is the part's own size.
func draw(ci: CanvasItem, look: String, size: Vector2, paint: Callable) -> bool:
	shown = find(ci, look, size, paint)
	if shown == null:
		return false
	# Pixel for pixel: snapped to the screen's grid, or the picture turns soft.
	var to_screen: Transform2D = ci.get_viewport().get_screen_transform() * ci.get_global_transform_with_canvas()
	var corner := (to_screen * Vector2(-PAD, -PAD)).round()
	ci.draw_texture_rect(shown, Rect2(to_screen.affine_inverse() * corner, shown.get_size() / to_screen.get_scale()), false)
	return true

## The picture of `look`, or null while there is none.
static func find(ci: CanvasItem, look: String, size: Vector2, paint: Callable) -> Texture2D:
	if not ci.is_inside_tree():
		return null
	var scale: float = (ci.get_viewport().get_screen_transform() * ci.get_global_transform_with_canvas()).get_scale().x
	if scale <= 0.01:
		return null
	var key := "%s|%.1fx%.1f@%.3f" % [look, size.x, size.y, scale]
	if looks.has(key):
		var picture: Texture2D = looks[key]
		keep(key, picture)
		return picture
	if not pending.has(key) and failures.get(key, 0) < MAX_TRIES and DisplayServer.get_name() != "headless":
		pending[key] = true
		_bake(ci, key, size, scale, paint)
	return null

## Puts `picture` at the end and lets the looks go that were used longest ago.
static func keep(key: String, picture: Texture2D) -> void:
	looks.erase(key)
	looks[key] = picture
	while looks.size() > MAX_LOOKS:
		looks.erase(looks.keys()[0])

## A part is round, so the corners of its picture are empty and the rest is not.
## Anything else is a viewport that was not drawn as it should be.
static func is_sound(image: Image) -> bool:
	if image == null or image.is_empty() or image.is_invisible():
		return false
	var end := image.get_size() - Vector2i.ONE
	return [Vector2i.ZERO, Vector2i(end.x, 0), Vector2i(0, end.y), end].all(
			func(corner: Vector2i) -> bool: return image.get_pixelv(corner).a < 0.01)

static func _bake(ci: CanvasItem, key: String, size: Vector2, scale: float, paint: Callable) -> void:
	var vp := SubViewport.new()
	vp.transparent_bg = true
	vp.disable_3d = true
	vp.gui_disable_input = true
	vp.canvas_item_default_texture_filter = Viewport.DEFAULT_CANVAS_ITEM_TEXTURE_FILTER_LINEAR_WITH_MIPMAPS
	vp.size = Vector2i(((size + Vector2(PAD, PAD) * 2.0) * scale).ceil())
	vp.oversampling_override = scale
	vp.render_target_update_mode = SubViewport.UPDATE_ONCE
	var part := Node2D.new()
	part.scale = Vector2(scale, scale)
	part.position = Vector2(PAD, PAD) * scale
	part.draw.connect(func() -> void: paint.call(part))
	vp.add_child(part)
	ci.get_tree().root.add_child.call_deferred(vp)
	await vp.ready
	await RenderingServer.frame_post_draw
	var image := vp.get_texture().get_image()
	vp.queue_free()
	pending.erase(key)
	if not is_sound(image):
		failures[key] = failures.get(key, 0) + 1
		return
	failures.erase(key)
	keep(key, ImageTexture.create_from_image(XlqyBridge.straight_alpha(image)))
	if is_instance_valid(ci):
		ci.queue_redraw()
