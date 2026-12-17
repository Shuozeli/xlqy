class_name MessageStrip
extends PanelContainer
## New system lines over an open window. The HUD and its log are hidden then,
## so without this a refused tap (locked, 认主, no team) looks dead. It lies in
## the empty part of the window's title row and takes no touch.

const LINES := 2
const LINE_H := 18.0
const LINE_PX := 14
const SHOW_MS := 5000
const MAX_W := 560.0
## With less room than this it lies over the window's title as well.
const WANTED_W := 300.0
const LEAST_W := 160.0
const MARGIN := 8.0

var rows: Array[Label] = []
var news: Array[Dictionary] = []
## Number of the newest line already known (`ChatLine.serial`).
var seen: int = 0

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	var sb := UIKit.style_box(Color(0.02, 0.03, 0.05, 0.94), UIKit.COL_GOLD_DIM, 8, 1, 10, 1)
	add_theme_stylebox_override("panel", sb)
	visible = false
	UIKit.tag_hud(self, "hud.notice")
	var box := VBoxContainer.new()
	box.add_theme_constant_override("separation", 0)
	box.alignment = BoxContainer.ALIGNMENT_CENTER
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(box)
	for _i in range(LINES):
		var lbl := Label.new()
		lbl.custom_minimum_size = Vector2(0, LINE_H)
		lbl.clip_text = true
		lbl.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		lbl.add_theme_font_size_override("font_size", LINE_PX)
		lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
		lbl.visible = false
		box.add_child(lbl)
		rows.append(lbl)

## `log_d` is the HUD log, so the options that hide system lines apply here
## too. Lines that arrive while no window is open count as read.
func sync(log_d: Dictionary, window_open: bool) -> void:
	var newest := UIKit.i(log_d, "n")
	if newest < seen:
		seen = 0  # 清屏, or another character
	if window_open:
		for line in UIKit.arr(log_d, "system"):
			if UIKit.i(line, "n") > seen:
				_add(line)
	elif not news.is_empty():
		clear()
	seen = newest

func clear() -> void:
	news.clear()
	_show()

func _add(line: Dictionary) -> void:
	var text := UIKit.s(line, "text")
	news = news.filter(func(old: Dictionary) -> bool: return old["text"] != text)
	news.append({"text": text, "color": UIKit.s(line, "color"), "until": Time.get_ticks_msec() + SHOW_MS})
	news = news.slice(-LINES)
	_show()

func _show() -> void:
	visible = not news.is_empty()
	for i in range(LINES):
		rows[i].visible = i < news.size()
		if rows[i].visible:
			rows[i].text = news[i]["text"]
			rows[i].add_theme_color_override("font_color", Color.from_string(news[i]["color"], UIKit.COL_TEXT))
	UIKit.mark_dirty()

func _process(_delta: float) -> void:
	if not news.is_empty() and Time.get_ticks_msec() >= int(news[0]["until"]):
		news.pop_front()
		_show()

## Lie in `gap`, the free part of the open window's title row. It never covers
## a key: without room there it stays away.
func place(gap: Control) -> void:
	if news.is_empty():
		return
	var free := gap.get_global_rect() if gap != null and gap.is_inside_tree() else Rect2()
	if gap != null and free.size.x < WANTED_W:
		free = free.merge((gap.get_parent().get_child(0) as Control).get_global_rect())
	var room := free.size.x >= LEAST_W
	if visible != room:
		visible = room
		UIKit.mark_dirty()
	if not room:
		return
	var width := minf(free.size.x - MARGIN * 2.0, MAX_W)
	var height := get_combined_minimum_size().y
	var at := Vector2(free.get_center().x - width * 0.5, free.get_center().y - height * 0.5)
	if not position.is_equal_approx(at) or not is_equal_approx(size.x, width) or not is_equal_approx(size.y, height):
		position = at
		size = Vector2(width, height)
		UIKit.mark_dirty()
