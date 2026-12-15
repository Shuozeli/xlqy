class_name BakedFace
## Pictures of HUD parts whose look rarely changes (round keys, the joystick's
## plate). Every circle, arc and line of them is a draw call of its own, about
## ten a key in every frame; the picture is one.
##
## `find` returns null until the picture is ready: draw the part itself then.

## Room around the part for rims, captions and their outlines.
const PAD := 12.0
const MAX_LOOKS := 96

static var looks: Dictionary = {}
static var pending: Dictionary = {}

## `paint` takes the CanvasItem to draw on; `size` is the part's own size.
static func find(ci: CanvasItem, look: String, size: Vector2, paint: Callable) -> Texture2D:
	if not ci.is_inside_tree():
		return null
	var scale: float = (ci.get_viewport().get_screen_transform() * ci.get_global_transform_with_canvas()).get_scale().x
	if scale <= 0.01:
		return null
	var key := "%s|%.1fx%.1f@%.3f" % [look, size.x, size.y, scale]
	if looks.has(key):
		return looks[key]
	if not pending.has(key) and DisplayServer.get_name() != "headless":
		pending[key] = true
		_bake(ci, key, size, scale, paint)
	return null

## Pixel for pixel: snapped to the screen's grid, or the picture turns soft.
static func draw(ci: CanvasItem, tex: Texture2D) -> void:
	var to_screen: Transform2D = ci.get_viewport().get_screen_transform() * ci.get_global_transform_with_canvas()
	var corner := (to_screen * Vector2(-PAD, -PAD)).round()
	ci.draw_texture_rect(tex, Rect2(to_screen.affine_inverse() * corner, tex.get_size() / to_screen.get_scale()), false)

static func _bake(ci: CanvasItem, key: String, size: Vector2, scale: float, paint: Callable) -> void:
	var vp := SubViewport.new()
	vp.transparent_bg = true
	vp.disable_3d = true
	vp.gui_disable_input = true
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
	if image == null or image.is_empty():
		return
	if looks.size() >= MAX_LOOKS:
		looks.clear()
	looks[key] = ImageTexture.create_from_image(XlqyBridge.straight_alpha(image))
	if is_instance_valid(ci):
		ci.queue_redraw()
