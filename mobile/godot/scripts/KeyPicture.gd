class_name KeyPicture
## Painted pictures of the round keys, `assets/ui/phone-keys/<name>.webp`:
## one round picture for each name of `Glyph`, and the two rings around them.
##
## Pictures come with the APK, scripts also with a logic update. An older APK
## has none of these: `find` then stays null and the key draws its lines.

const RING := "ring"
const RING_GOLD := "ring-gold"
## Darkens the lower part of a picture, for the words on it.
const SHADE := "shade"

## Held, so a key never falls back to its lines when the cache is swept.
static var pictures: Dictionary = {}

static func find(name: String) -> Texture2D:
	if name == "" or UIKit.bridge == null:
		return null
	if not pictures.has(name):
		var picture: Texture2D = UIKit.bridge.get_texture(_file(name))
		if picture == null:
			return null
		pictures[name] = picture
	return pictures[name]

## Still being read: a later `find` may have it.
static func is_coming(name: String) -> bool:
	return name != "" and UIKit.bridge != null and find(name) == null \
			and not UIKit.bridge.texture_failed(_file(name))

static func _file(name: String) -> String:
	return "assets/ui/phone-keys/%s.webp" % name

## `picture` cut to a circle; `part` of its side is shown.
static func draw_round(ci: CanvasItem, picture: Texture2D, centre: Vector2, radius: float, part: float, shade: Color) -> void:
	const STEPS := 64
	var edge := PackedVector2Array()
	var at := PackedVector2Array()
	for k in range(STEPS):
		var out := Vector2.from_angle(TAU * float(k) / float(STEPS))
		edge.append(centre + out * radius)
		at.append(Vector2(0.5, 0.5) + out * 0.5 * part)
	ci.draw_colored_polygon(edge, shade, at, picture)
