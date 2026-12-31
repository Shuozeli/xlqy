class_name MinimapCanvas
extends Control
## The minimap in the corner, as the desktop draws it: the ground around the
## hero in two sizes, or the whole map with only the teammates on it.

const SMALL := Vector2(182, 112)
## Fits between the window keys above and the bag key below.
const LARGE := Vector2(300, 144)
## World pixels from top to bottom of the small map; the large one shows more.
const VIEW_WORLD := 960.0
const WHOLE_MAP := 2
const COL_LETTERS := Color(1.0, 1.0, 0.518)

var bridge: Node = null
var mm_data: Dictionary = {}
## 小地图NPC显示: off leaves teammates alone, as on the desktop.
var show_entities := true
## Held while it is on the screen, see `BigMapCanvas`.
var _ground: Texture2D = null

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE

## Take the section and the size it asks for.
func show_map(section: Dictionary) -> void:
	mm_data = section
	var frame := get_parent() as Control
	var want := SMALL
	match UIKit.i(section, "state"):
		1:
			want = LARGE
		WHOLE_MAP:
			var shape := UIKit.f(section, "worldW", 1.0) / maxf(1.0, UIKit.f(section, "worldH", 1.0))
			want = Vector2(clampf(LARGE.y * shape, LARGE.y, LARGE.x), LARGE.y)
	if frame.custom_minimum_size != want:
		frame.custom_minimum_size = want
		# A container keeps the width of its widest child until it is told.
		var column := frame.get_parent() as Control
		column.offset_left = column.offset_right - want.x
		UIKit.mark_dirty()
	queue_redraw()

func _draw() -> void:
	var w := size.x
	var h := size.y
	draw_rect(Rect2(0, 0, w, h), Color(0.045, 0.065, 0.09, 0.96))
	if mm_data.is_empty():
		draw_rect(Rect2(0, 0, w, h), UIKit.COL_GOLD_DIM, false, 1.5)
		return

	var ww := maxf(1.0, UIKit.f(mm_data, "worldW", 1000.0))
	var wh := maxf(1.0, UIKit.f(mm_data, "worldH", 1000.0))
	var hx_w := UIKit.f(mm_data, "heroX", 0.0)
	var hy_w := UIKit.f(mm_data, "heroY", 0.0)
	var whole := UIKit.i(mm_data, "state") == WHOLE_MAP
	var dots := show_entities and not whole
	var view_world := wh if whole else VIEW_WORLD * h / SMALL.y
	# One scale for both directions: the frame is wider than high.
	var view_w := ww if whole else view_world * w / maxf(1.0, h)
	var min_x := clampf(hx_w - view_w * 0.5, 0.0, maxf(0.0, ww - view_w))
	var min_y := clampf(hy_w - view_world * 0.5, 0.0, maxf(0.0, wh - view_world))
	var span_x := minf(ww, view_w)
	var span_y := minf(wh, view_world)

	var img_uri := UIKit.s(mm_data, "imgUri", "")
	_ground = bridge.get_texture(img_uri) if img_uri != "" and bridge != null else null
	if _ground != null:
		var tw := float(_ground.get_width())
		var th := float(_ground.get_height())
		if tw > 0.0 and th > 0.0:
			var src := Rect2(
				(min_x / ww) * tw,
				(min_y / wh) * th,
				(span_x / ww) * tw,
				(span_y / wh) * th
			)
			draw_texture_rect_region(_ground, Rect2(0, 0, w, h), src)

	var dest_v: Variant = mm_data.get("dest", null)
	if typeof(dest_v) == TYPE_ARRAY and (dest_v as Array).size() >= 2:
		var d_arr: Array = dest_v
		var p_hero := Vector2(((hx_w - min_x) / span_x) * w, ((hy_w - min_y) / span_y) * h)
		var p_dest := Vector2(((float(d_arr[0]) - min_x) / span_x) * w, ((float(d_arr[1]) - min_y) / span_y) * h)
		draw_line(p_hero, p_dest, UIKit.COL_GOLD, 2.0)

	for p in UIKit.arr(mm_data, "portals"):
		var px := ((UIKit.f(p, "x") - min_x) / span_x) * w
		var py := ((UIKit.f(p, "y") - min_y) / span_y) * h
		if px >= 0 and py >= 0 and px <= w and py <= h:
			draw_circle(Vector2(px, py), 4.0, Color(0.29, 0.89, 0.96, 0.9))

	# NPCs with a task to take or finish are named, as on the desktop.
	var font := get_theme_default_font()
	for n in UIKit.arr(mm_data, "npcs"):
		if not dots or not UIKit.b(n, "hasTask"):
			continue
		var nx := ((UIKit.f(n, "x") - min_x) / span_x) * w
		var ny := ((UIKit.f(n, "y") - min_y) / span_y) * h
		if nx < 0 or ny < 0 or nx > w or ny > h:
			continue
		var text := UIKit.s(n, "name")
		var text_w := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, 11).x
		var at := Vector2(clampf(nx - text_w * 0.5, 1.0, maxf(1.0, w - text_w - 1.0)), maxf(12.0, ny - 5.0))
		draw_string_outline(font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, 3, Color.BLACK)
		draw_string(font, at, text, HORIZONTAL_ALIGNMENT_LEFT, -1, 11, Color(1.0, 0.95, 0.3))

	for d in UIKit.arr(mm_data, "dots"):
		var dx := ((UIKit.f(d, "x") - min_x) / span_x) * w
		var dy := ((UIKit.f(d, "y") - min_y) / span_y) * h
		if dx < -2 or dy < -2 or dx > w + 2 or dy > h + 2:
			continue
		var kind := UIKit.s(d, "kind")
		if not dots and kind != "teammate":
			continue
		var col := Color(1.0, 0.89, 0.37)
		if kind == "npc":
			col = Color(0.24, 0.94, 0.49)
		elif kind == "boss":
			col = Color(1.0, 0.36, 0.96)
		elif kind == "monster":
			col = Color(1.0, 0.30, 0.26)
		elif kind == "passive":
			col = Color(0.36, 0.66, 1.0)
		elif kind == "teammate":
			col = Color(0.78, 0.40, 1.0)
		draw_circle(Vector2(dx, dy), 3.5 if kind == "boss" else 2.5, col)

	var hpx := ((hx_w - min_x) / span_x) * w
	var hpy := ((hy_w - min_y) / span_y) * h
	draw_circle(Vector2(hpx, hpy), 4.5, UIKit.COL_GOLD)
	draw_circle(Vector2(hpx, hpy), 3.0, Color.WHITE)
	if not whole:
		_draw_directions(font)
	draw_rect(Rect2(0, 0, w, h), UIKit.COL_GOLD_DIM, false, 1.5)

## The map is tilted: 西 is the top left corner (`SmallMap.cpp` DrawDirection).
func _draw_directions(font: Font) -> void:
	for corner in [["西", 0, 0], ["北", 1, 0], ["南", 0, 1], ["东", 1, 1]]:
		var at := Vector2(4.0 + (size.x - 20.0) * corner[1], 13.0 + (size.y - 18.0) * corner[2])
		draw_string_outline(font, at, corner[0], HORIZONTAL_ALIGNMENT_LEFT, -1, 12, 3, Color.BLACK)
		draw_string(font, at, corner[0], HORIZONTAL_ALIGNMENT_LEFT, -1, 12, COL_LETTERS)
