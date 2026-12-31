class_name BigMapCanvas
extends Control
## The whole current map on the map page: portals, NPCs, the hero and the
## teammates in sight. A finger on it shows the coordinates of the place
## (系统设置 → 小地图坐标显示); letting go walks there.

## One step of the coordinates that the place label shows, in world pixels.
const STEP := Vector2(128.0, 64.0)

var bridge: Node = null
var mm: Dictionary = {}
var tap_cb: Callable
## 小地图坐标显示.
var show_position := true
## Where the finger is, or INF.
var at := Vector2.INF
## Held while it is on the screen: the texture cache drops what nobody asks for,
## and a freed picture is a white rectangle until the next `_draw`.
var _ground: Texture2D = null

static func place_text(x: float, y: float) -> String:
	return "(%d,%d)" % [int(x / STEP.x), int(y / STEP.y)]

## `80,104`, also with the wide comma of a Chinese keyboard.
static func is_place(text: String) -> bool:
	var parts := text.replace("，", ",").split(",")
	return parts.size() == 2 and parts[0].strip_edges().is_valid_int() and parts[1].strip_edges().is_valid_int()

func _world() -> Vector2:
	return Vector2(maxf(1.0, UIKit.f(mm, "worldW", 1000.0)), maxf(1.0, UIKit.f(mm, "worldH", 1000.0)))

func _world_at(point: Vector2) -> Vector2:
	return (point / size.max(Vector2.ONE) * _world()).round()

func _on_map(of: Dictionary, x: String = "x", y: String = "y") -> Vector2:
	return Vector2(UIKit.f(of, x), UIKit.f(of, y)) / _world() * size

func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton and event.button_index == MOUSE_BUTTON_LEFT:
		accept_event()
		if event.pressed:
			at = event.position
		elif at != Vector2.INF:
			at = Vector2.INF
			# Slid off the map: no walk.
			if Rect2(Vector2.ZERO, size).has_point(event.position) and tap_cb.is_valid():
				var goal := _world_at(event.position)
				tap_cb.call(int(goal.x), int(goal.y))
		queue_redraw()
	elif event is InputEventMouseMotion and at != Vector2.INF:
		at = event.position.clamp(Vector2.ZERO, size)
		queue_redraw()

func _draw() -> void:
	draw_rect(Rect2(Vector2.ZERO, size), Color(0.045, 0.065, 0.09, 0.98))
	var img_uri := UIKit.s(mm, "imgUri")
	_ground = bridge.get_texture(img_uri) if img_uri != "" and bridge != null else null
	if _ground != null:
		draw_texture_rect(_ground, Rect2(Vector2.ZERO, size), false)
	for p in UIKit.arr(mm, "portals"):
		draw_circle(_on_map(p), 5.0, Color(0.30, 0.89, 0.96))
	for n in UIKit.arr(mm, "npcs"):
		var ht := UIKit.b(n, "hasTask")
		draw_circle(_on_map(n), 3.5 if ht else 2.5, UIKit.COL_GOLD if ht else UIKit.COL_JADE)
	for d in UIKit.arr(mm, "dots"):
		if UIKit.s(d, "kind") == "teammate":
			draw_circle(_on_map(d), 6.0, Color.BLACK)
			draw_circle(_on_map(d), 4.5, Color(0.78, 0.40, 1.0))
	var hero := _on_map(mm, "heroX", "heroY")
	draw_circle(hero, 6.0, UIKit.COL_GOLD)
	draw_circle(hero, 4.0, Color.WHITE)
	if at != Vector2.INF:
		_draw_finger()
	draw_rect(Rect2(Vector2.ZERO, size), UIKit.COL_GOLD_DIM, false, 1.5)

func _draw_finger() -> void:
	draw_line(Vector2(at.x, 0), Vector2(at.x, size.y), Color(1, 1, 1, 0.35), 1.0)
	draw_line(Vector2(0, at.y), Vector2(size.x, at.y), Color(1, 1, 1, 0.35), 1.0)
	if not show_position:
		return
	# Above the finger, which would hide it.
	var font := get_theme_default_font()
	var goal := _world_at(at)
	var text := place_text(goal.x, goal.y)
	var wide := font.get_string_size(text, HORIZONTAL_ALIGNMENT_LEFT, -1, 16).x
	var origin := Vector2(clampf(at.x - wide * 0.5, 4.0, size.x - wide - 4.0), maxf(20.0, at.y - 34.0))
	draw_rect(Rect2(origin + Vector2(-5, -17), Vector2(wide + 10.0, 24.0)), Color(0, 0, 0, 0.75))
	draw_string(font, origin, text, HORIZONTAL_ALIGNMENT_LEFT, -1, 16, Color.WHITE)
