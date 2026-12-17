class_name SecondarySheets
extends RefCounted

var craft := CraftSheet.new()

var map_filter: String = ""
var active_map_canvas: BigMapCanvas = null
var active_map_name: String = ""
## The `guide` section last shown by the map page, and the list's refresh.
var _map_guide: Dictionary = {}
var map_refresh: Callable = Callable()

var shop_tab: String = "buy"
## The bag slot whose 出售数量 row is open, and the number typed into it.
var shop_part_slot: int = -1
var shop_part_text: String = ""

var storage_gold_amt: String = "100"
## 选格移动: taps pick up and put down instead of storing and taking out.
var storage_moving: bool = false
var storage_pick := SlotPick.new()

var social_tab: String = ""
var social_rel_sub: String = "friends"
var social_input_text: String = ""
## The longest player name: 7 Chinese characters.
const NAME_BYTES := 14
var guild_page := GuildPage.new()
var trade_page := TradePage.new()
var vending_sheet := VendingSheet.new()

## Set by Main: aim the chat drawer at a player.
var whisper: Callable = Callable()

var dialogue_key: String = ""
var dialogue_input_val: String = ""

func _init() -> void:
	for page in [guild_page, trade_page, vending_sheet]:
		page.whisper = _whisper

func on_open_sheet(sheet_id: String) -> void:
	match sheet_id:
		"craft":
			craft.open()
		"map":
			map_filter = ""
			_map_guide = {}
			UIKit.act("guide_search", "")
		"shop":
			shop_tab = "buy"
			shop_part_slot = -1
		"storage":
			storage_moving = false
			storage_pick.drop()
		"social", "guild":
			social_tab = ""
			social_rel_sub = "friends"
		"vending":
			vending_sheet.tab = ""

func build_craft(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable, rerender: Callable) -> void:
	craft.build(host, snap, on_close, on_open_sheet, rerender)

## Dialogue head: the 128x160 source bust at twice its size, in a card wide
## enough to keep about 26 characters of text per line, as in the source.
const PORTRAIT_SIZE := Vector2(256, 320)
const PORTRAIT_GAP := 16
const DIALOGUE_HALF_W := 490.0
const DIALOGUE_PORTRAIT_HALF_W := 540.0

## The last shown head. Kept so the next line of the same speaker shows it in
## its first frame, even if the texture cache has dropped it meanwhile.
var portrait_uri: String = ""
var portrait_tex: Texture2D = null

## The speaker's head, its bust standing on the card's bottom edge. The slot
## has its size before the image is decoded, so the text does not move.
func _dialogue_portrait(uri: String) -> Control:
	var tr := TextureRect.new()
	tr.custom_minimum_size = PORTRAIT_SIZE
	tr.size_flags_vertical = Control.SIZE_SHRINK_END
	tr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	tr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	tr.mouse_filter = Control.MOUSE_FILTER_IGNORE
	UIKit.tag_hud(tr, "dialogue.portrait")
	if uri == portrait_uri and portrait_tex != null:
		tr.texture = portrait_tex
		return tr
	portrait_uri = uri
	portrait_tex = null
	UIKit.load_texture(tr, uri, func(tex: Texture2D) -> void:
		if uri == portrait_uri:
			portrait_tex = tex
		if tex == null and is_instance_valid(tr):
			tr.visible = false
	)
	return tr

## Half the card's width: inside the screen and clear of a cutout on either side.
func _dialogue_half_width(host: Control, wanted: float) -> float:
	var vp_w := host.get_viewport_rect().size.x
	var win_w := float(DisplayServer.window_get_size().x)
	var inset := 0.0
	var safe := DisplayServer.get_display_safe_area()
	if win_w > 0.0 and safe.size.x > 0:
		inset = maxf(safe.position.x, win_w - safe.end.x) * vp_w / win_w
	return minf(wanted, maxf(320.0, vp_w * 0.5 - maxf(inset, 0.0) - 8.0))

func build_dialogue(host: Control, convo: Dictionary) -> void:
	UIKit.clear_children(host, true)
	var cur_key := "%s|%s" % [UIKit.s(convo, "speaker"), UIKit.s(convo, "text").substr(0, 24)]
	if cur_key != dialogue_key:
		dialogue_key = cur_key
		dialogue_input_val = ""

	var is_input := UIKit.i(convo, "inputMax", 0) > 0
	var choices := UIKit.arr(convo, "choices")
	var head_uri := UIKit.s(convo, "portraitUri")
	var has_head: bool = head_uri != "" and not UIKit.bridge.texture_failed(head_uri)

	var wrap := Control.new()
	wrap.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	wrap.mouse_filter = Control.MOUSE_FILTER_IGNORE
	host.add_child(wrap)

	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 18, 12, "sheet.dialogue")
	card.anchor_left = 0.5
	card.anchor_right = 0.5
	card.anchor_top = 1.0
	card.anchor_bottom = 1.0
	var half_w := _dialogue_half_width(host, DIALOGUE_PORTRAIT_HALF_W if has_head else DIALOGUE_HALF_W)
	card.offset_left = -half_w
	card.offset_right = half_w
	var card_top := -556 if choices.size() > 2 else (-440 if choices.size() > 0 or is_input else -330)
	if has_head:
		card_top = mini(card_top, -(int(PORTRAIT_SIZE.y) + 40))
	card.offset_top = card_top
	card.offset_bottom = -12
	# Text that needs more room pushes the top up, never the bottom off-screen,
	# and a text longer than the screen scrolls (`_fit_dialogue_text`).
	card.grow_vertical = Control.GROW_DIRECTION_BEGIN
	card.mouse_filter = Control.MOUSE_FILTER_STOP
	card.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			if not is_input and choices.is_empty():
				UIKit.act("dialogue_continue")
			card.accept_event()
	)
	wrap.add_child(card)

	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", PORTRAIT_GAP)
	card.add_child(cols)
	if has_head:
		cols.add_child(_dialogue_portrait(head_uri))

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	cols.add_child(v)

	var head := HBoxContainer.new()
	head.add_child(UIKit.label(UIKit.s(convo, "speaker", "江湖人物"), 21, UIKit.COL_GOLD, "dialogue.speaker"))
	var sp := Control.new()
	sp.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(sp)
	var cls := UIKit.btn("✕ 关闭", "dialogue.close", "danger", 14, 38.0)
	cls.custom_minimum_size = Vector2(66, 38)
	cls.pressed.connect(func() -> void: UIKit.act("dialogue_close"))
	# A plain choice has no answer that closes it: the server waits for one.
	if UIKit.b(convo, "canClose", true):
		head.add_child(cls)
	else:
		cls.free()
		head.add_child(UIKit.label("请选一项", 14, UIKit.COL_MUTED, "dialogue.must_choose"))
	v.add_child(head)

	# NPC speech is the text players read most: well above the sheet sizes.
	var body := UIKit.wrap_label(UIKit.s(convo, "text"), 22, UIKit.COL_TEXT, "dialogue.text")
	body.add_theme_constant_override("line_spacing", 4)
	var body_sc := ScrollContainer.new()
	body_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	# A tap on the text goes on to the card: it continues the line.
	body_sc.mouse_filter = Control.MOUSE_FILTER_PASS
	body_sc.add_child(body)
	v.add_child(body_sc)
	body.minimum_size_changed.connect(_fit_dialogue_text.bind(host, card, body_sc, body))
	_fit_dialogue_text.call_deferred(host, card, body_sc, body)

	if is_input:
		var ir := HBoxContainer.new()
		ir.add_theme_constant_override("separation", 10)
		var din := UIKit.line_edit(dialogue_input_val, "请输入内容…", "dialogue.input", UIKit.b(convo, "password"), 44.0)
		din.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		PageKit.limit(din, func(val: String) -> String: return PageKit.cut(val, UIKit.i(convo, "inputMax")), func(val: String) -> void: dialogue_input_val = val)
		var dsub := UIKit.btn("确定", "dialogue.submit", "gold", 15, 44.0)
		dsub.custom_minimum_size = Vector2(88, 44)
		dsub.pressed.connect(func() -> void:
			var val := din.text if is_instance_valid(din) else dialogue_input_val
			UIKit.act("dialogue_submit", val)
		)
		ir.add_child(din)
		ir.add_child(dsub)
		v.add_child(ir)
	elif not choices.is_empty():
		var c_sc := ScrollContainer.new()
		c_sc.custom_minimum_size = Vector2(0, 230 if choices.size() > 2 else 120)
		c_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		# Long labels wrap instead of running out of the card.
		c_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
		v.add_child(c_sc)
		var cg := GridContainer.new()
		cg.columns = 1
		cg.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cg.add_theme_constant_override("h_separation", 8)
		cg.add_theme_constant_override("v_separation", 7)
		c_sc.add_child(cg)
		for ch_v in choices:
			var ch: Dictionary = ch_v
			var cidx := UIKit.i(ch, "idx")
			var cb := UIKit.btn("▸ %s" % UIKit.s(ch, "label"), "dialogue.choice.%d" % cidx, "jade", 19, 52.0)
			cb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			cb.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			cb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			cb.pressed.connect(func() -> void: UIKit.act("dialogue_choose", "", cidx))
			var cells := UIKit.arr(ch, "columns")
			if not cells.is_empty():
				cb.text = ""
				cb.add_child(_dialogue_cells(cells))
			cg.add_child(cb)
	else:
		var br := HBoxContainer.new()
		br.alignment = BoxContainer.ALIGNMENT_END
		if has_head:
			# Beside a head the button stays put however long the line is.
			br.size_flags_vertical = Control.SIZE_EXPAND | Control.SIZE_SHRINK_END
		var cont := UIKit.btn("继续对话 ▸", "dialogue.continue", "gold", 18, 52.0)
		cont.custom_minimum_size = Vector2(170, 52)
		cont.pressed.connect(func() -> void: UIKit.act("dialogue_continue"))
		br.add_child(cont)
		v.add_child(br)

## Gives the text its full height while the card fits on the screen. Without
## this a long text (今日日常 with ten targets) pushed ✕ 关闭 over the top edge.
static func _fit_dialogue_text(host: Control, card: Control, scroll: ScrollContainer, body: Label) -> void:
	if not (is_instance_valid(card) and is_instance_valid(body) and card.is_inside_tree()):
		return
	var others := card.get_combined_minimum_size().y - scroll.custom_minimum_size.y
	var room := maxf(60.0, host.size.y - 24.0 - others)
	scroll.custom_minimum_size.y = minf(body.get_combined_minimum_size().y, room)

## One row of a choice table: its cells side by side, each at the same place in
## every row, as in the desktop's table.
static func _dialogue_cells(cells: Array) -> Control:
	var row := HBoxContainer.new()
	row.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT, Control.PRESET_MODE_MINSIZE, 12)
	row.add_theme_constant_override("separation", 12)
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	for cell in cells:
		var l := UIKit.label(str(cell), 17, UIKit.COL_TEXT)
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		l.size_flags_vertical = Control.SIZE_EXPAND_FILL
		l.size_flags_stretch_ratio = 1.0
		l.custom_minimum_size = Vector2(1, 0)
		l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		l.clip_text = true
		l.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		row.add_child(l)
	return row

func sync_map_live(snap: Dictionary) -> bool:
	if active_map_canvas == null or not is_instance_valid(active_map_canvas) or not active_map_canvas.is_inside_tree():
		return false
	var mm := UIKit.dict(snap, "minimap")
	if UIKit.s(mm, "map") != active_map_name:
		return false
	active_map_canvas.mm = mm
	active_map_canvas.queue_redraw()
	return true

## The answer to the map page's search is in: show the other maps' rows.
func sync_map_guide(snap: Dictionary) -> void:
	if map_refresh.is_valid():
		map_refresh.call(UIKit.dict(snap, "guide"))

## Map search rows: button height and row pitch (height + 5 px gap).
const MAP_ROW_H := 44.0
const MAP_ROW_STEP := 49.0

## Remove one list row and its HUD tag (virtualized map search list).
func _drop_row(row: Control) -> void:
	var removed := UIKit._untag_subtree(row, PackedStringArray(), true)
	if UIKit.bridge != null and not removed.is_empty():
		UIKit.bridge.remove_hud_keys(removed)
	if row.get_parent() != null:
		row.get_parent().remove_child(row)
	row.queue_free()
	UIKit.layout_dirty = true

func build_map_search(host: Control, snap: Dictionary, bridge: Node, on_close: Callable, rerender: Callable) -> void:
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
	var l_sc := ScrollContainer.new()
	l_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	l_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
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

func build_shop(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable, on_open_sheet: Callable) -> void:
	UIKit.clear_children(host)
	var shop := UIKit.dict(snap, "shop")
	var hero := UIKit.dict(snap, "hero")
	# 藏珍阁 only sells.
	var full_shop := UIKit.s(shop, "kind") == "Normal"
	if not full_shop:
		shop_tab = "buy"
	var sh := UIKit.make_sheet(
		"sheet.shop",
		UIKit.s(shop, "npcName", "商铺"),
		[
			{"id": "buy", "label": "购买商品"},
			{"id": "sell", "label": "出售/鉴定/修理"},
		] if full_shop else [],
		shop_tab,
		func(tid: String) -> void:
			shop_tab = tid
			rerender.call(),
		func() -> void:
			UIKit.act("shop_close")
			on_close.call()
	)
	host.add_child(sh["root"])
	var hr: HBoxContainer = sh["header_right"]
	hr.add_child(UIKit.label("长按看属性   银两:%d  元宝:%d" % [UIKit.i(hero, "gold"), UIKit.i(hero, "itemGold")], 12, UIKit.COL_GOLD))
	if full_shop:
		var bag_b := UIKit.btn("背包", "shop.open_bag", "default", 14, 40.0)
		bag_b.pressed.connect(func() -> void: on_open_sheet.call("bag"))
		hr.add_child(bag_b)

	if shop_tab == "buy":
		var sc := ScrollContainer.new()
		sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		(sh["body"] as VBoxContainer).add_child(sc)
		var grid := GridContainer.new()
		grid.columns = 2
		grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		grid.add_theme_constant_override("h_separation", 10)
		grid.add_theme_constant_override("v_separation", 8)
		sc.add_child(grid)
		for it_v in UIKit.arr(shop, "items"):
			var it: Dictionary = it_v
			var idx := UIKit.i(it, "idx")
			var on_sale := UIKit.b(it, "available", true)
			var bb := UIKit.btn(
				"%s  (%d %s)  %s" % [
					UIKit.s(it, "name"), UIKit.i(it, "price"), UIKit.s(it, "currency", "银两"),
					"[购买]" if on_sale else "暂不出售",
				],
				"shop.buy.%d" % idx,
				"gold" if on_sale else "default",
				14,
				50.0
			)
			bb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			UIKit.attach_btn_icon(bb, UIKit.s(it, "icon"), Vector2(30, 30), 44)
			bb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			bb.disabled = not on_sale
			bb.pressed.connect(func() -> void: UIKit.act("shop_buy", "", idx))
			HintCard.attach_item(bb, it)
			grid.add_child(bb)
	else:
		_shop_services(sh["body"], snap, rerender)

func _shop_services(body: VBoxContainer, snap: Dictionary, rerender: Callable) -> void:
	var bag_items := UIKit.arr(UIKit.dict(snap, "bag"), "items")
	var worn_damaged: Array = UIKit.arr(snap, "equip").filter(
		func(eq: Dictionary) -> bool: return HintCard.is_damaged(UIKit.dict(eq, "item"))
	)
	var unknown := bag_items.any(func(it: Dictionary) -> bool: return UIKit.b(it, "unidentified"))
	var all_r := HBoxContainer.new()
	all_r.add_theme_constant_override("separation", 10)
	body.add_child(all_r)
	var id_all := UIKit.btn("全部鉴定" if unknown else "全部鉴定（没有要鉴定的）", "shop.identify_all", "jade", 14, 42.0)
	id_all.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	id_all.disabled = not unknown
	id_all.pressed.connect(func() -> void: UIKit.act("shop_identify_all"))
	all_r.add_child(id_all)
	var damaged := not worn_damaged.is_empty() or bag_items.any(HintCard.is_damaged)
	var rep_all := UIKit.btn("全部修理" if damaged else "全部修理（没有要修理的）", "shop.repair_all", "jade", 14, 42.0)
	rep_all.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rep_all.disabled = not damaged
	rep_all.pressed.connect(func() -> void: UIKit.act("shop_repair_all"))
	all_r.add_child(rep_all)

	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(sc)
	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 8)
	sc.add_child(lv)
	for eq_v in worn_damaged:
		var eq: Dictionary = eq_v
		var it := UIKit.dict(eq, "item")
		var sidx := UIKit.i(eq, "slotIdx")
		var wr := _goods_row(it, "身上 %s · 耐久 %d/%d" % [HintCard.item_title(it), UIKit.i(it, "wear"), UIKit.i(it, "wearMax")])
		wr.add_child(_row_btn("修理", "shop.repair_worn.%d" % sidx, "default", func() -> void: UIKit.act("shop_service_item", "repair", sidx, 1)))
		lv.add_child(wr)
	for it_v in bag_items:
		var it: Dictionary = it_v
		var sl := UIKit.i(it, "slot")
		var stack := UIKit.i(it, "qty", 1)
		var hb := _goods_row(it, "%s ×%d (每个卖 %d 两)" % [HintCard.item_title(it), stack, UIKit.i(it, "sellPrice")])
		if UIKit.b(it, "unidentified"):
			hb.add_child(_row_btn("鉴定", "shop.identify.%d" % sl, "jade", func() -> void: UIKit.act("shop_service_item", "identify", sl, 0)))
		if HintCard.is_damaged(it):
			hb.add_child(_row_btn("修理", "shop.repair_bag.%d" % sl, "default", func() -> void: UIKit.act("shop_service_item", "repair", sl, 0)))
		if stack > 1:
			hb.add_child(_row_btn("出售部分", "shop.sell_part.%d" % sl, "default", func() -> void:
				shop_part_slot = -1 if shop_part_slot == sl else sl
				shop_part_text = ""
				rerender.call()
			))
		hb.add_child(_row_btn("全部出售" if stack > 1 else "出售", "shop.sell.%d" % sl, "gold", func() -> void: UIKit.act("shop_sell", "", sl, 0)))
		lv.add_child(hb)
		if stack > 1 and shop_part_slot == sl:
			lv.add_child(_sell_part_row(sl, stack, rerender))

static func _row_btn(text: String, hud_id: String, style: String, on_tap: Callable) -> Button:
	var b := UIKit.btn(text, hud_id, style, 14, 42.0)
	b.custom_minimum_size = Vector2(72, 42)
	b.pressed.connect(on_tap)
	return b

static func _goods_row(it: Dictionary, text: String) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.add_child(UIKit.async_icon(UIKit.s(it, "icon"), UIKit.s(it, "name"), Vector2(32, 32)))
	var lb := UIKit.label(text, 14, HintCard.title_color(UIKit.arr(it, "hint")))
	HintCard.attach_item(lb, it)
	lb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(lb)
	return row

func _sell_part_row(slot: int, stack: int, rerender: Callable) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	var qty_in := UIKit.line_edit(shop_part_text, "出售多少个？（共%d个）" % stack, "shop.sell_part_input", false, 42.0)
	qty_in.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
	qty_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(qty_in)
	var ok := _row_btn("出售", "shop.sell_part_ok", "gold", func() -> void:
		UIKit.act("shop_sell", "", slot, mini(shop_part_text.to_int(), stack))
		shop_part_slot = -1
		rerender.call()
	)
	ok.disabled = shop_part_text.to_int() <= 0
	qty_in.text_changed.connect(func(v: String) -> void:
		shop_part_text = v
		ok.disabled = v.to_int() <= 0
	)
	row.add_child(ok)
	return row

func _fit_item_button(btn: Button) -> void:
	btn.clip_text = true
	btn.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS

## The server does not answer about somebody on another map.
func _pending_card() -> Control:
	var row := PageKit.row()
	var l := UIKit.wrap_label("还没有收到对方的资料。装备、属性和座标要两个人在同一张地图才能看。", 12, UIKit.COL_MUTED, "social.userdata_pending")
	l.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	row.add_child(l)
	var close := UIKit.btn("关闭", "social.userdata_pending_close", "default", 13, 38.0)
	close.pressed.connect(func() -> void: UIKit.act("close_userdata"))
	row.add_child(close)
	return row

## Map and, when the server told it, the spot on it.
static func _place(ud: Dictionary) -> String:
	var place := UIKit.s(ud, "location")
	var spot := Vector2i(UIKit.i(ud, "x"), UIKit.i(ud, "y"))
	return place if spot == Vector2i.ZERO else "%s (%d, %d)" % [place, spot.x, spot.y]

## The player opened with 装备, 属性 or 资料, above the list of any social tab.
func _inspect_card(ud: Dictionary) -> Control:
	var page := UIKit.s(ud, "page")
	var pname := UIKit.s(ud, "name")
	var card := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_GOLD, 8, 10, 6, "social.userdata_card")
	var col := VBoxContainer.new()
	col.add_theme_constant_override("separation", 6)
	card.add_child(col)
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 6)
	col.add_child(head)
	var title := UIKit.label("%s · Lv.%d %s · 帮派 %s · 位置 %s" % [
		pname, UIKit.i(ud, "level"), UIKit.s(ud, "prof"),
		UIKit.s(ud, "guild") if UIKit.s(ud, "guild") != "" else "无",
		_place(ud),
	], 13, UIKit.COL_GOLD, "social.userdata.title")
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(title)
	for def in [["equip", "装备", 2], ["state", "属性", 1]]:
		var kind: int = def[2]
		var tab := UIKit.btn(def[1], "social.userdata.page.%s" % def[0], "active" if page == def[0] else "default", 13, 38.0)
		tab.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, kind))
		head.add_child(tab)
	var close := UIKit.btn("关闭", "social.userdata_close", "default", 13, 38.0)
	close.pressed.connect(func() -> void: UIKit.act("close_userdata"))
	head.add_child(close)

	if page == "equip":
		var worn := GridContainer.new()
		worn.columns = 5
		worn.add_theme_constant_override("h_separation", 6)
		worn.add_theme_constant_override("v_separation", 6)
		col.add_child(worn)
		for slot_v in UIKit.arr(ud, "equip"):
			var slot: Dictionary = slot_v
			worn.add_child(_inspect_item(UIKit.dict(slot, "item"), UIKit.s(slot, "label"), "social.userdata.equip.%d" % UIKit.i(slot, "slotIdx")))
		var bag := UIKit.arr(ud, "bag")
		if UIKit.b(ud, "detailsVisible"):
			col.add_child(UIKit.label("背包  银两 %d" % UIKit.i(ud, "gold"), 12, UIKit.COL_GOLD))
			var bag_sc := ScrollContainer.new()
			bag_sc.set_meta("scroll_key", "inspected bag")
			bag_sc.custom_minimum_size = Vector2(0, 112)
			bag_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
			col.add_child(bag_sc)
			var bag_g := GridContainer.new()
			bag_g.columns = 6
			bag_g.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			bag_g.add_theme_constant_override("h_separation", 6)
			bag_g.add_theme_constant_override("v_separation", 6)
			bag_sc.add_child(bag_g)
			for k in range(bag.size()):
				bag_g.add_child(_inspect_item(bag[k], "", "social.userdata.bag.%d" % k))
	else:
		var rows := UIKit.arr(ud, "identity") + UIKit.arr(ud, "attributes") + UIKit.arr(ud, "combat")
		var grid := PrimarySheets.stat_grid(rows, "social.userdata.stats")
		grid.columns = 5
		col.add_child(grid)
	if page != "profile" and not UIKit.b(ud, "detailsVisible"):
		col.add_child(UIKit.label("四维、攻防和背包只有情侣，或你背包里有天眼符时才能看。", 12, UIKit.COL_MUTED))
	return card

## An item of another player; a tap shows its full description.
func _inspect_item(item: Dictionary, empty_caption: String, hud_id: String) -> Button:
	var qty := UIKit.i(item, "qty", 1)
	var caption := empty_caption
	if not item.is_empty():
		caption = "%s%s" % [HintCard.item_title(item), (" ×%d" % qty) if qty > 1 else ""]
	var btn := UIKit.btn(caption, hud_id, "default", 12, 44.0)
	btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_fit_item_button(btn)
	if not item.is_empty():
		UIKit.attach_slot_icon(btn, UIKit.s(item, "icon"), Vector2(24, 24))
		var lines := UIKit.arr(item, "hint")
		var icon := UIKit.s(item, "icon")
		btn.pressed.connect(func() -> void: HintCard.show_card(btn, lines, icon))
	return btn

## 装备 and 属性 buttons of a player row.
func _add_inspect_buttons(row: HBoxContainer, pname: String, prefix: String, idx: int) -> void:
	var gear := UIKit.btn("装备", "%s_inspect.%d" % [prefix, idx], "default", 11, 38.0)
	gear.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 2))
	row.add_child(gear)
	var state := UIKit.btn("属性", "%s_attributes.%d" % [prefix, idx], "default", 11, 38.0)
	state.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 1))
	row.add_child(state)

## Open the chat page on 私聊 with this player.
func _whisper(pname: String, on_open_sheet: Callable) -> void:
	UIKit.act("chat_target", pname)
	on_open_sheet.call("chat")
	if whisper.is_valid():
		whisper.call(pname)

## One side of the warehouse window. Normally a tap stores an item or takes it
## out; in 选格移动 every slot shows and taps pick up and put down.
func _storage_cells(grid: GridContainer, side: String, items: Array, capacity: int, rerender: Callable) -> void:
	var in_bag := side == "bag"
	var shown := items
	if storage_moving:
		var in_slot := SlotPick.by_slot(items)
		shown = range(capacity).map(func(n: int) -> Dictionary: return in_slot.get(n, {}))
	for n in range(shown.size()):
		var it: Dictionary = shown[n]
		var sl := UIKit.i(it, "slot", n)
		var text := "空"
		if not it.is_empty():
			text = "%s\n×%d" % [HintCard.item_title(it), UIKit.i(it, "qty", 1)]
			if not storage_moving:
				text += " (存入)" if in_bag else " (取出)"
		var look := "default" if in_bag or it.is_empty() else "jade"
		if storage_pick.is_at(side, sl):
			look = "active"
		var cell := UIKit.btn(text, ("storage.bag.%d" if in_bag else "storage.slot.%d") % sl, look, 13, 56.0)
		UIKit.attach_slot_icon(cell, UIKit.s(it, "icon"), Vector2(26, 26))
		cell.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cell.disabled = it.is_empty() and not storage_pick.holding()
		cell.pressed.connect(func() -> void:
			if storage_moving:
				storage_pick.tap(side, sl, it)
				rerender.call()
			else:
				UIKit.act("to_storage" if in_bag else "from_storage", "", sl)
		)
		_fit_item_button(cell)
		HintCard.attach_item(cell, it)
		grid.add_child(cell)

func build_storage(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var st := UIKit.dict(snap, "storage")
	var hero := UIKit.dict(snap, "hero")
	var sh := UIKit.make_sheet(
		"sheet.storage",
		"珍藏钱庄 · 仓库",
		[],
		"",
		Callable(),
		func() -> void:
			UIKit.act("storage_close")
			on_close.call()
	)
	host.add_child(sh["root"])
	var bag_items := UIKit.arr(UIKit.dict(snap, "bag"), "items")
	var st_items := UIKit.arr(st, "items")
	storage_pick.check(st_items if storage_pick.from == "store" else bag_items)
	var mv_b := UIKit.btn("选格移动：%s" % ("开" if storage_moving else "关"), "storage.move_toggle", "active" if storage_moving else "default", 14, 40.0)
	mv_b.pressed.connect(func() -> void:
		storage_moving = not storage_moving
		storage_pick.drop()
		rerender.call()
	)
	(sh["header_right"] as HBoxContainer).add_child(mv_b)
	(sh["header_right"] as HBoxContainer).add_child(UIKit.label("长按看属性   背包 %d/%d  仓库 %d/%d   身上:%d  庄内:%d" % [
		UIKit.arr(UIKit.dict(snap, "bag"), "items").size(), UIKit.i(UIKit.dict(snap, "bag"), "capacity"),
		UIKit.arr(st, "items").size(), UIKit.i(st, "capacity", 64),
		UIKit.i(hero, "gold"), UIKit.i(st, "storeGold"),
	], 12, UIKit.COL_GOLD))

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(split)

	var bag_sc := ScrollContainer.new()
	bag_sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	split.add_child(bag_sc)
	var bag_g := GridContainer.new()
	bag_g.columns = 3
	bag_g.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bag_g.add_theme_constant_override("h_separation", 6)
	bag_g.add_theme_constant_override("v_separation", 6)
	bag_sc.add_child(bag_g)
	_storage_cells(bag_g, "bag", bag_items, UIKit.i(UIKit.dict(snap, "bag"), "capacity"), rerender)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 8)
	split.add_child(rv)

	var st_sc := ScrollContainer.new()
	st_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_child(st_sc)
	var st_g := GridContainer.new()
	st_g.columns = 3
	st_g.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	st_g.add_theme_constant_override("h_separation", 8)
	st_g.add_theme_constant_override("v_separation", 8)
	st_sc.add_child(st_g)
	_storage_cells(st_g, "store", st_items, UIKit.i(st, "capacity", 64), rerender)
	if storage_moving:
		rv.add_child(storage_pick.help() if storage_pick.holding() else UIKit.wrap_label("先点要移动的物品，再点目标格子。", 13, UIKit.COL_GOLD, "pick.help"))

	var gr := HBoxContainer.new()
	gr.add_theme_constant_override("separation", 8)
	var gin := UIKit.line_edit(storage_gold_amt, "银两数额", "storage.gold_input", false, 44.0)
	gin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	gin.text_changed.connect(func(v: String) -> void: storage_gold_amt = v)
	var dep := UIKit.btn("存银", "storage.deposit_gold", "default", 14, 44.0)
	dep.pressed.connect(func() -> void:
		var amt := (gin.text if is_instance_valid(gin) else storage_gold_amt).to_int()
		UIKit.act("storage_gold", "", 1, amt)
	)
	var wit := UIKit.btn("取银", "storage.withdraw_gold", "gold", 14, 44.0)
	wit.pressed.connect(func() -> void:
		var amt := (gin.text if is_instance_valid(gin) else storage_gold_amt).to_int()
		UIKit.act("storage_gold", "", -1, amt)
	)
	gr.add_child(gin)
	gr.add_child(dep)
	gr.add_child(wit)
	rv.add_child(gr)

func build_social(host: Control, snap: Dictionary, initial_tab: String, on_open_sheet: Callable, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var social := UIKit.dict(snap, "social")
	var team := UIKit.dict(social, "team")
	var guild := UIKit.dict(social, "guild")
	var trade := UIKit.dict(social, "trade")
	var nearby := UIKit.arr(social, "nearby")
	var friends := UIKit.arr(social, "friends")

	if UIKit.b(trade, "active"):
		social_tab = "trade"
	elif social_tab == "" or social_tab == "trade":
		social_tab = initial_tab
	if social_tab != "trade" and GuildPage.looks_at_own(social):
		UIKit.act("guild_close_inspect")
		social_tab = "guild"

	var tabs_arr: Array = [
		{"id": "team", "label": "队伍 (%d)" % UIKit.arr(team, "members").size()},
		{"id": "nearby", "label": "附近 (%d)" % nearby.size()},
		{"id": "friends", "label": "关系 (%d)" % friends.size()},
		{"id": "guild", "label": "帮派宗门"},
	]
	if UIKit.b(trade, "active"):
		tabs_arr.append({"id": "trade", "label": "当面交易"})

	var sh := UIKit.make_sheet(
		"sheet.social",
		"江湖结义 · 社交宗门",
		tabs_arr,
		social_tab,
		func(tid: String) -> void:
			social_tab = tid
			rerender.call(),
		func() -> void:
			social_tab = ""
			on_close.call()
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	if social_tab != "trade" and UIKit.has_dict(social, "userData"):
		body.add_child(_inspect_card(UIKit.dict(social, "userData")))
	elif social_tab != "trade":
		if UIKit.b(social, "userDataPending"):
			body.add_child(_pending_card())
		guild_page.build_look_card(body, social)

	if social_tab == "team":
		var members := UIKit.arr(team, "members")
		var is_leader := UIKit.b(team, "isLeader")
		if not members.is_empty() and is_leader:
			var mr := HBoxContainer.new()
			mr.add_theme_constant_override("separation", 6)
			mr.add_child(UIKit.label("经验:", 11, UIKit.COL_MUTED))
			for m in range(2):
				var eb := UIKit.btn("独享" if m == 0 else "共享", "social.team_exp.%d" % m, "active" if UIKit.i(team, "expMode") == m else "default", 11, 28.0)
				var cap_m := m
				eb.pressed.connect(func() -> void: UIKit.act("team_exp_mode", "", cap_m))
				mr.add_child(eb)
			mr.add_child(UIKit.label("  拾取:", 11, UIKit.COL_MUTED))
			var im_names := ["个人", "自由", "轮流"]
			for m in range(3):
				var ib := UIKit.btn(im_names[m], "social.team_item.%d" % m, "active" if UIKit.i(team, "itemMode") == m else "default", 11, 28.0)
				var cap_m := m
				ib.pressed.connect(func() -> void: UIKit.act("team_item_mode", "", cap_m))
				mr.add_child(ib)
			body.add_child(mr)
		elif not members.is_empty():
			body.add_child(UIKit.label("经验：%s   拾取：%s（队长可改）" % [
				"共享" if UIKit.i(team, "expMode") == 1 else "独享",
				["个人", "自由", "轮流"][clampi(UIKit.i(team, "itemMode"), 0, 2)],
			], 12, UIKit.COL_TEXT, "social.team_modes"))

		var sc := ScrollContainer.new()
		sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(sc)
		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 6)
		sc.add_child(lv)
		for m_v in members:
			var m: Dictionary = m_v
			var midx := UIKit.i(m, "idx")
			var mname := UIKit.s(m, "name")
			var ml := UIKit.b(m, "isLeader")
			var hb := HBoxContainer.new()
			hb.add_theme_constant_override("separation", 6)
			var inf := UIKit.label("%s%s · Lv.%d %s · %s" % ["👑 " if ml else "", mname, UIKit.i(m, "level"), UIKit.s(m, "prof"), UIKit.s(m, "presence")], 13, UIKit.COL_TEXT)
			inf.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hb.add_child(inf)
			if mname != UIKit.s(UIKit.dict(snap, "hero"), "name"):
				var loc_b := UIKit.btn("座标", "social.team_locate.%d" % midx, "default", 11, 38.0)
				loc_b.pressed.connect(func() -> void: UIKit.act("team_locate", mname))
				hb.add_child(loc_b)
			if mname != UIKit.s(UIKit.dict(snap, "hero"), "name"):
				_add_inspect_buttons(hb, mname, "social.team", midx)
			if is_leader and not ml:
				var tr_b := UIKit.btn("移交队长", "social.team_transfer.%d" % midx, "jade", 11, 28.0)
				tr_b.pressed.connect(func() -> void: UIKit.act("team_transfer", mname, midx))
				var kk_b := UIKit.btn("请离", "social.team_kick.%d" % midx, "danger", 11, 28.0)
				kk_b.pressed.connect(func() -> void: UIKit.act("team_kick", mname, midx))
				hb.add_child(tr_b)
				hb.add_child(kk_b)
			lv.add_child(hb)

		var bot := HBoxContainer.new()
		bot.alignment = BoxContainer.ALIGNMENT_END
		body.add_child(bot)
		if members.is_empty():
			var nb := UIKit.btn("创建队伍", "social.team_new", "gold", 13, 36.0)
			nb.pressed.connect(func() -> void: UIKit.act("team_new"))
			bot.add_child(nb)
		else:
			var lb := UIKit.btn("离开队伍", "social.team_leave", "danger", 13, 36.0)
			lb.pressed.connect(func() -> void: UIKit.act("team_leave"))
			bot.add_child(lb)

	elif social_tab == "nearby":
		var sc := ScrollContainer.new()
		sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(sc)
		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 6)
		sc.add_child(lv)
		for p_v in nearby:
			var p: Dictionary = p_v
			var pidx := UIKit.i(p, "idx")
			var pname := UIKit.s(p, "name")
			var pid := UIKit.s(p, "id", pname)
			var hb := HBoxContainer.new()
			hb.add_theme_constant_override("separation", 5)
			UIKit.tag_hud(hb, "social.nearby_row.%d" % pidx)
			var pl := UIKit.label("%s  Lv.%d · %s" % [pname, UIKit.i(p, "level"), UIKit.s(p, "prof")], 12, UIKit.COL_TEXT)
			pl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hb.add_child(pl)
			if UIKit.b(p, "onSale"):
				var stb := UIKit.btn("逛摊", "social.nearby_stall.%d" % pidx, "gold", 11, 38.0)
				stb.pressed.connect(func() -> void:
					UIKit.act("vending_view", pid)
					on_open_sheet.call("vending")
				)
				hb.add_child(stb)
			var b_inv := UIKit.btn("邀入队", "social.nearby_invite.%d" % pidx, "jade", 11, 38.0)
			b_inv.pressed.connect(func() -> void: UIKit.act("team_invite", pname, pidx))
			var b_app := UIKit.btn("申入队", "social.nearby_apply.%d" % pidx, "default", 11, 38.0)
			b_app.pressed.connect(func() -> void: UIKit.act("team_apply", pname))
			var b_frd := UIKit.btn("加好友", "social.nearby_friend.%d" % pidx, "default", 11, 38.0)
			b_frd.pressed.connect(func() -> void: UIKit.act("friend_add", pname))
			var b_trd := UIKit.btn("交易", "social.nearby_trade.%d" % pidx, "default", 11, 38.0)
			b_trd.pressed.connect(func() -> void: UIKit.act("nearby_trade", pid, pidx))
			hb.add_child(b_inv)
			hb.add_child(b_app)
			hb.add_child(b_frd)
			hb.add_child(b_trd)
			_add_inspect_buttons(hb, pname, "social.nearby", pidx)
			lv.add_child(hb)
			var more := HBoxContainer.new()
			more.alignment = BoxContainer.ALIGNMENT_END
			more.add_theme_constant_override("separation", 5)
			var b_fol := UIKit.btn("跟随", "social.nearby_follow.%d" % pidx, "default", 11, 38.0)
			b_fol.pressed.connect(func() -> void: UIKit.act("follow_player", pid))
			more.add_child(b_fol)
			var b_chat := UIKit.btn("私聊", "social.nearby_chat.%d" % pidx, "default", 11, 38.0)
			b_chat.pressed.connect(func() -> void: _whisper(pname, on_open_sheet))
			more.add_child(b_chat)
			var b_prof := UIKit.btn("资料", "social.nearby_profile.%d" % pidx, "default", 11, 38.0)
			b_prof.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 0))
			more.add_child(b_prof)
			var b_look := UIKit.btn("帮派", "social.nearby_guild_look.%d" % pidx, "default", 11, 38.0)
			b_look.pressed.connect(func() -> void: UIKit.act("guild_inspect", pname))
			more.add_child(b_look)
			if UIKit.b(guild, "recruits"):
				var b_gi := UIKit.btn("邀入帮", "social.nearby_guild.%d" % pidx, "default", 11, 38.0)
				b_gi.pressed.connect(func() -> void: UIKit.act("guild_invite", pname))
				more.add_child(b_gi)
			lv.add_child(more)

	elif social_tab == "friends":
		var sub_r := HBoxContainer.new()
		sub_r.add_theme_constant_override("separation", 6)
		var sub_defs := [
			["friends", "好友 (%d)" % friends.size()],
			["enemies", "仇人 (%d)" % UIKit.arr(social, "enemies").size()],
			["blocked", "屏蔽 (%d)" % UIKit.arr(social, "blocked").size()],
		]
		for sd in sub_defs:
			var sk: String = sd[0]
			var sb := UIKit.btn(sd[1], "social.rel_tab.%s" % sk, "active" if social_rel_sub == sk else "default", 12, 38.0)
			sb.pressed.connect(func() -> void:
				social_rel_sub = sk
				rerender.call()
			)
			sub_r.add_child(sb)
		body.add_child(sub_r)

		var in_r := HBoxContainer.new()
		in_r.add_theme_constant_override("separation", 6)
		var rin := UIKit.line_edit(social_input_text, "输入侠客名号…", "social.rel_input", false, 38.0)
		rin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		PageKit.limit(rin, func(v: String) -> String: return PageKit.cut(v, NAME_BYTES), func(v: String) -> void: social_input_text = v)
		var radd := UIKit.btn("加仇人" if social_rel_sub == "enemies" else ("加屏蔽" if social_rel_sub == "blocked" else "加好友"), "social.rel_add", "gold", 12, 38.0)
		radd.pressed.connect(func() -> void:
			var nm := social_input_text.strip_edges()
			if PageKit.byte_len(nm) < 2:
				rin.grab_focus()
				return
			if social_rel_sub == "enemies":
				UIKit.act("enemy_set", nm, 1)
			elif social_rel_sub == "blocked":
				UIKit.act("block_set", nm, 1)
			else:
				UIKit.act("friend_add", nm)
			social_input_text = ""
			if is_instance_valid(rin):
				rin.text = ""
		)
		in_r.add_child(rin)
		in_r.add_child(radd)
		body.add_child(in_r)

		var rel_list := UIKit.arr(social, social_rel_sub)
		var sc := ScrollContainer.new()
		sc.set_meta("scroll_key", "rel.%s" % social_rel_sub)
		sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(sc)
		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 5)
		sc.add_child(lv)
		for f_v in rel_list:
			var fd: Dictionary = f_v
			var fidx := UIKit.i(fd, "idx")
			var fname := UIKit.s(fd, "name")
			var hb := HBoxContainer.new()
			hb.add_theme_constant_override("separation", 6)
			var about := ""
			if social_rel_sub == "friends":
				about = "  Lv.%d · 好感 %d（对方 %d） · %s" % [
					UIKit.i(fd, "level"), UIKit.i(fd, "favor"), UIKit.i(fd, "otherFavor"), UIKit.s(fd, "presence"),
				]
				if UIKit.i(fd, "unread") > 0:
					about += " · 未读 %d" % UIKit.i(fd, "unread")
			var fl := UIKit.label("● %s%s" % [fname, about], 12, UIKit.COL_JADE if UIKit.b(fd, "online") else UIKit.COL_MUTED)
			fl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hb.add_child(fl)
			if social_rel_sub == "friends":
				var prof_b := UIKit.btn("资料", "social.friend_profile.%d" % fidx, "default", 11, 38.0)
				prof_b.pressed.connect(func() -> void: UIKit.act("inspect_player", fname, 0))
				hb.add_child(prof_b)
				var chat_b := UIKit.btn("私聊", "social.friend_chat.%d" % fidx, "jade", 11, 38.0)
				chat_b.pressed.connect(func() -> void: _whisper(fname, on_open_sheet))
				hb.add_child(chat_b)
			var del_b := UIKit.btn("移除", "social.rel_del.%d" % fidx, "danger", 11, 38.0)
			del_b.pressed.connect(func() -> void:
				if social_rel_sub == "enemies":
					UIKit.act("enemy_set", fname, 0)
				elif social_rel_sub == "blocked":
					UIKit.act("block_set", fname, 0)
				else:
					UIKit.act("friend_del", fname)
			)
			hb.add_child(del_b)
			lv.add_child(hb)

	elif social_tab == "guild":
		if not UIKit.has_dict(social, "inspectedGuild"):
			guild_page.build_look_box(body)
		guild_page.build(body, snap, on_open_sheet, rerender)

	elif social_tab == "trade":
		trade_page.build(body, snap, on_open_sheet)

func build_vending(host: Control, snap: Dictionary, on_open_sheet: Callable, on_close: Callable, rerender: Callable) -> void:
	vending_sheet.build(host, snap, on_open_sheet, on_close, rerender)
