class_name WorldMapCanvas
extends Control
## The picture of all regions with the mark on the hero's, as the desktop's
## 世界地图 (M) shows it. Takes the map page's canvas while it is open.

const PICTURE := "assets/ui/items/panel-world-map_f000.png"
const MARK := "assets/ui/items/world-map-position_f000.png"
const MARK_SIZE := 14.0

var bridge: Node = null
## The `worldMap` part of the minimap section: the mark and the picture's size.
var place: Dictionary = {}
## Held while they are on the screen, see `BigMapCanvas`.
var _picture: Texture2D = null
var _mark: Texture2D = null

func _draw() -> void:
	draw_rect(Rect2(Vector2.ZERO, size), Color(0.045, 0.065, 0.09, 0.98))
	var full := Vector2(maxf(1.0, UIKit.f(place, "w")), maxf(1.0, UIKit.f(place, "h")))
	var scale_by := minf(size.x / full.x, size.y / full.y)
	var picture := Rect2((size - full * scale_by) * 0.5, full * scale_by)
	_picture = bridge.get_texture(PICTURE) if bridge != null else null
	if _picture != null:
		draw_texture_rect(_picture, picture, false)
	elif is_inside_tree():
		# Still loading.
		get_tree().create_timer(0.2).timeout.connect(queue_redraw)
	var mark_at := picture.position + Vector2(UIKit.f(place, "x"), UIKit.f(place, "y")) * scale_by
	# The 14-pixel mark is hard to find on a phone: ring it.
	var centre := mark_at + Vector2.ONE * MARK_SIZE * 0.5 * scale_by
	_mark = bridge.get_texture(MARK) if bridge != null else null
	if _mark != null:
		draw_texture_rect(_mark, Rect2(mark_at, Vector2.ONE * MARK_SIZE * scale_by), false)
	draw_arc(centre, 13.0, 0.0, TAU, 32, UIKit.COL_GOLD, 2.5, true)
	draw_rect(Rect2(Vector2.ZERO, size), UIKit.COL_GOLD_DIM, false, 1.5)
