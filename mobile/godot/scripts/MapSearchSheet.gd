class_name MapSearchSheet
extends RefCounted

## 九州舆图 sheet: current/world map canvas + virtualized NPC/portal/monster/coordinate search.

## Map search rows: button height and row pitch (height + 5 px gap).
const MAP_ROW_H := 44.0
const MAP_ROW_STEP := 49.0

var map_filter: String = ""
var active_map_canvas: BigMapCanvas = null
var active_map_name: String = ""
## The `guide` section last shown by the map page, and the list's refresh.
var _map_guide: Dictionary = {}
var map_refresh: Callable = Callable()

func open() -> void:
	map_filter = ""
	_map_guide = {}
	UIKit.act("guide_search", "")

func sync_live(snap: Dictionary) -> bool:
	if active_map_canvas == null or not is_instance_valid(active_map_canvas) or not active_map_canvas.is_inside_tree():
		return false
	var mm := UIKit.dict(snap, "minimap")
	if UIKit.s(mm, "map") != active_map_name:
		return false
	active_map_canvas.mm = mm
	active_map_canvas.queue_redraw()
	return true

## The answer to the map page's search is in: show the other maps' rows.
func sync_guide(snap: Dictionary) -> void:
	if map_refresh.is_valid():
		map_refresh.call(UIKit.dict(snap, "guide"))

## Remove one list row and its HUD tag (virtualized map search list).
func _drop_row(row: Control) -> void:
	var removed := UIKit._untag_subtree(row, PackedStringArray(), true)
	if UIKit.bridge != null and not removed.is_empty():
		UIKit.bridge.remove_hud_keys(removed)
	if row.get_parent() != null:
		row.get_parent().remove_child(row)
	row.queue_free()
	UIKit.layout_dirty = true

func build(host: Control, snap: Dictionary, bridge: Node, on_close: Callable) -> void:
	UIKit.clear_children(host)
	var mm := UIKit.dict(snap, "minimap")
	active_map_name = UIKit.s(mm, "map")
	var hero := UIKit.dict(snap, "hero")
	var sh := UIKit.make_sheet("sheet.map", "九州舆图 · %s" % UIKit.s(hero, "posLabel", UIKit.s(mm, "map")), [], "", Callable(), on_close)
	host.add_child(sh["root"])

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(split)

	var canvas := BigMapCanvas.new()
	active_map_canvas = canvas
	canvas.bridge = bridge
	canvas.mm = mm
	canvas.show_position = UIKit.b(UIKit.dict(UIKit.dict(snap, "settings"), "look"), "minimapCoords", true)
	canvas.custom_minimum_size = Vector2(460, 380)
	canvas.size_flags_vertical = Control.SIZE_EXPAND_FILL
	canvas.tap_cb = func(wx: int, wy: int) -> void:
		UIKit.act("walk_to", "", wx, wy)
		on_close.call()
	UIKit.tag_hud(canvas, "map.canvas")
	split.add_child(canvas)
	var world_map := WorldMapCanvas.new()
	world_map.bridge = bridge
	world_map.place = UIKit.dict(mm, "worldMap")
	world_map.custom_minimum_size = canvas.custom_minimum_size
	world_map.size_flags_vertical = Control.SIZE_EXPAND_FILL
	world_map.visible = false
	UIKit.tag_hud(world_map, "map.world_canvas")
	split.add_child(world_map)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 6)
	split.add_child(rv)

	var f_in := UIKit.line_edit(map_filter, "搜索人物、怪物、地图，或输入坐标如 80,104", "map.filter", false, 40.0)
	var world_btn := UIKit.btn("世界地图", "map.world_btn", "default", 14, 40.0)
	world_btn.pressed.connect(func() -> void:
		world_map.visible = not world_map.visible
		canvas.visible = not world_map.visible
		world_btn.text = "当前地图" if world_map.visible else "世界地图"
		UIKit.mark_dirty()
	)
	var l_sc := PageKit.scroll()
	var list_box := Control.new()
	list_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	l_sc.add_child(list_box)
	# Row data for the whole list; only the rows inside the scroll view exist
	# as buttons. 杭州城 lists 346 NPCs, and building them all at once froze
	# the phone for ~11 s.
	var rows: Array = []
	var shown: Dictionary = {}

	var refresh_rows := func() -> void:
		if not is_instance_valid(l_sc):
			return
		var top := float(l_sc.scroll_vertical)
		var first := maxi(0, int(top / MAP_ROW_STEP) - 1)
		var last := mini(rows.size(), int((top + maxf(l_sc.size.y, 400.0)) / MAP_ROW_STEP) + 2)
		for idx in shown.keys():
			if idx < first or idx >= last:
				_drop_row(shown[idx])
				shown.erase(idx)
		for idx in range(first, last):
			if shown.has(idx):
				continue
			var row: Dictionary = rows[idx]
			var b := UIKit.btn(row["text"], row["hud"], "default", 14, MAP_ROW_H)
			b.alignment = HORIZONTAL_ALIGNMENT_LEFT
			b.set_anchors_preset(Control.PRESET_TOP_WIDE)
			b.offset_top = idx * MAP_ROW_STEP
			b.offset_bottom = idx * MAP_ROW_STEP + MAP_ROW_H
			var act: Callable = row["act"]
			b.pressed.connect(func() -> void:
				act.call()
				on_close.call()
			)
			list_box.add_child(b)
			shown[idx] = b

	var rebuild_list := func(flt: String) -> void:
		for idx in shown.keys():
			_drop_row(shown[idx])
		shown.clear()
		rows.clear()
		var q := flt.strip_edges()
		if BigMapCanvas.is_place(q):
			rows.append({
				"text": "📍 前往坐标 %s" % q,
				"hud": "map.goto",
				"act": func() -> void: UIKit.act("map_goto", q),
			})
		var portals := UIKit.arr(mm, "portals")
		for pi in range(portals.size()):
			var p: Dictionary = portals[pi]
			var to_s := UIKit.s(p, "to")
			if q != "" and not to_s.contains(q):
				continue
			var px := UIKit.i(p, "x")
			var py := UIKit.i(p, "y")
			rows.append({
				"text": "🌀 前往：%s %s" % [to_s, BigMapCanvas.place_text(px, py)],
				"hud": "map.portal.%d" % pi,
				"act": func() -> void: UIKit.act("walk_to", "", px, py),
			})
		var here := UIKit.s(mm, "map")
		var vis_idx := 0
		for n_v in UIKit.arr(mm, "npcs"):
			var npc: Dictionary = n_v
			var nname := UIKit.s(npc, "name")
			if q != "" and not nname.contains(q):
				continue
			var nx := UIKit.i(npc, "x")
			var ny := UIKit.i(npc, "y")
			rows.append({
				"text": "%s%s %s  寻路 ▸" % ["★ " if UIKit.b(npc, "hasTask") else "", nname, BigMapCanvas.place_text(nx, ny)],
				"hud": "map.npc.%d" % vis_idx,
				"act": func() -> void: UIKit.act("guide_npc", "%s\t%s" % [nname, here], nx, ny),
			})
			vis_idx += 1
		# Other maps: the client searches its own tables and answers in the
		# next snapshot.
		if q != "" and UIKit.s(_map_guide, "search") == q:
			var found := UIKit.arr(_map_guide, "found")
			for fi in range(found.size()):
				var hit: Dictionary = found[fi]
				var fmap := UIKit.s(hit, "map")
				var is_npc := UIKit.b(hit, "npc")
				if fmap == here and is_npc:
					continue
				var fname := UIKit.s(hit, "name")
				var fx := UIKit.i(hit, "x", -1)
				var fy := UIKit.i(hit, "y", -1)
				rows.append({
					"text": "%s  ·  %s%s  寻路 ▸" % [fname, fmap, "" if is_npc else "（怪物）"],
					"hud": "map.world.%d" % fi,
					"act": func() -> void:
						UIKit.act("guide_npc" if is_npc else "guide_monster", "%s\t%s" % [fname, fmap], fx, fy),
				})
		list_box.custom_minimum_size = Vector2(0, rows.size() * MAP_ROW_STEP)
		l_sc.scroll_vertical = 0
		refresh_rows.call()

	f_in.text_changed.connect(func(v: String) -> void:
		map_filter = v
		UIKit.act("guide_search", v.strip_edges())
		rebuild_list.call(v)
	)
	map_refresh = func(guide: Dictionary) -> void:
		if is_instance_valid(l_sc) and UIKit.s(guide, "search") != UIKit.s(_map_guide, "search"):
			_map_guide = guide
			rebuild_list.call(map_filter)
	l_sc.get_v_scroll_bar().value_changed.connect(func(_v: float) -> void: refresh_rows.call())
	l_sc.resized.connect(refresh_rows)
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 6)
	f_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(f_in)
	head.add_child(world_btn)
	rv.add_child(head)
	rv.add_child(l_sc)
	rebuild_list.call(map_filter)
