class_name SystemGlyphs
## The phone's own fonts for Chinese, symbols and emoji, loaded once at start.
##
## The engine's UI font has none of these. It then looks for a system font by
## itself, for every changed text that a font at hand cannot show: 35 ms a time,
## whenever the 对话 key named the next NPC on a walk.

## One character of each kind the UI shows.
const SAMPLES: Array[String] = ["杭", "✦", "⚖", "☑", "➔", "⚡", "💬"]

static func load_fonts() -> Array[Font]:
	var fonts: Array[Font] = []
	var missing := ""
	for sample in SAMPLES:
		var code := sample.unicode_at(0)
		if fonts.any(func(f: Font) -> bool: return f.has_char(code)):
			continue
		var found := _font_with(code, OS.get_system_font_path_for_text("sans-serif", sample, "zh"))
		if found != null:
			fonts.append(found)
		else:
			missing += sample
	print("[fonts] ", fonts.map(func(f: Font) -> String: return f.get_font_name()), " missing: ", missing)
	return fonts

static func _font_with(code: int, paths: PackedStringArray) -> FontFile:
	for path in paths:
		var file := FontFile.new()
		if file.load_dynamic_font(path) != OK:
			continue
		var font := _face(file.data, 0)
		# A collection holds one face per country: take the mainland's shapes.
		for index in range(1, font.get_face_count()):
			if font.get_font_name().contains(" SC"):
				break
			var other := _face(file.data, index)
			if other.get_font_name().contains(" SC"):
				font = other
		# A variable font starts at its thinnest weight.
		var weight := TextServerManager.get_primary_interface().name_to_tag("wght")
		if font.get_supported_variation_list().has(weight):
			font.set_variation_coordinates(0, {weight: 400})
		if font.has_char(code):
			return font
	return null

## The face comes before the data: a font that has read its data stays with the
## first face, whatever index it reports.
static func _face(data: PackedByteArray, index: int) -> FontFile:
	var font := FontFile.new()
	font.set_face_index(0, index)
	font.data = data
	return font
