class_name FrameArt
## Painted frames of the screen, `assets/ui/phone-frames/<name>.webp`: windows,
## panels, bars, the minimap and the stick, with two pixels for each unit.
##
## Like the pictures of the keys (`KeyPicture`) they come with the APK. Without
## them everything keeps the plain look it is built with. A frame never changes
## a size: the room inside stays that of the plain style box.

## name -> units of a corner. The rest of a frame is stretched.
const CORNERS := {
	"window": 23.0,
	"panel": 10.0,
	"panel-red": 10.0,
	"minimap": 12.0,
	"bar-back": 3.0,
	"bar-rim": 3.0,
}
const LIQUID_END := 3.0
const PIXELS_PER_UNIT := 2.0

## Held, so a frame never falls back to its plain look when the cache is swept.
static var pictures: Dictionary = {}
static var waiting: Array[Callable] = []

static func find(name: String) -> Texture2D:
	if UIKit.bridge == null:
		return null
	if not pictures.has(name):
		var picture: ImageTexture = UIKit.bridge.get_texture(_file(name))
		if picture == null:
			return null
		# Its size in units: a corner of a style box is as large as in its picture.
		picture.set_size_override(Vector2i(picture.get_size() / PIXELS_PER_UNIT))
		pictures[name] = picture
	return pictures[name]

static func _file(name: String) -> String:
	return "assets/ui/phone-frames/%s.webp" % name

## `use` gets the picture: now, or when it is read. Never without one.
static func when_ready(name: String, use: Callable) -> void:
	var picture := find(name)
	if picture != null:
		use.call(picture)
	elif UIKit.bridge != null:
		waiting.append(func() -> bool:
			var read := find(name)
			if read != null and use.is_valid():
				use.call(read)
			return read != null or UIKit.bridge.texture_failed(_file(name)))

## Every frame, until all pictures asked for are read.
static func pump() -> void:
	if not waiting.is_empty():
		waiting = waiting.filter(func(done: Callable) -> bool: return not done.call())

## `panel` in the painted frame, with the room inside that it has now.
static func dress(panel: Control, name: String, slot: String = "panel") -> void:
	when_ready(name, _dress.bind(weakref(panel), name, slot))

static func _dress(picture: Texture2D, panel: WeakRef, name: String, slot: String) -> void:
	var ctrl := panel.get_ref() as Control
	if ctrl != null:
		ctrl.add_theme_stylebox_override(slot, _box(picture, CORNERS[name], ctrl.get_theme_stylebox(slot)))

static func _box(picture: Texture2D, corner: float, plain: StyleBox) -> StyleBoxTexture:
	var box := StyleBoxTexture.new()
	box.texture = picture
	box.set_texture_margin_all(corner)
	for side: Side in [SIDE_LEFT, SIDE_TOP, SIDE_RIGHT, SIDE_BOTTOM]:
		box.set_content_margin(side, plain.get_content_margin(side))
	return box

## A frame over `ctrl`, above what `ctrl` draws and what it holds so far.
static func lay_over(ctrl: Control, name: String) -> void:
	var over := Panel.new()
	over.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	over.mouse_filter = Control.MOUSE_FILTER_IGNORE
	over.add_theme_stylebox_override("panel", StyleBoxEmpty.new())
	ctrl.add_child(over)
	dress(over, name)

## A bar of the height of its picture: dark tube, coloured liquid, metal rim.
static func dress_bar(bar: ProgressBar, liquid: String) -> void:
	dress(bar, "bar-back", "background")
	fill_bar(bar, liquid)
	lay_over(bar, "bar-rim")

## Only the liquid, for thin bars.
static func fill_bar(bar: ProgressBar, liquid: String) -> void:
	when_ready("bar-%s" % liquid, _fill.bind(weakref(bar)))

static func _fill(picture: Texture2D, bar: WeakRef) -> void:
	var pb := bar.get_ref() as ProgressBar
	if pb != null:
		var end := minf(LIQUID_END, pb.custom_minimum_size.y * 0.5)
		pb.add_theme_stylebox_override("fill", _box(picture, end, pb.get_theme_stylebox("fill")))
