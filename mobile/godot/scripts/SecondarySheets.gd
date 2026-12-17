class_name SecondarySheets
extends RefCounted

class BigMapCanvas extends Control:
	var bridge: Node = null
	var mm: Dictionary = {}
	var tap_cb: Callable

	func _gui_input(event: InputEvent) -> void:
		if event is InputEventMouseButton and event.pressed and event.button_index == MOUSE_BUTTON_LEFT:
			var mb := event as InputEventMouseButton
			var ww := maxf(1.0, UIKit.f(mm, "worldW", 1000.0))
			var wh := maxf(1.0, UIKit.f(mm, "worldH", 1000.0))
			var wx := int(round((mb.position.x / maxf(1.0, size.x)) * ww))
			var wy := int(round((mb.position.y / maxf(1.0, size.y)) * wh))
			if tap_cb.is_valid():
				tap_cb.call(wx, wy)
			accept_event()

	func _draw() -> void:
		var w := size.x
		var h := size.y
		draw_rect(Rect2(0, 0, w, h), Color(0.045, 0.065, 0.09, 0.98))
		var img_uri := UIKit.s(mm, "imgUri")
		if img_uri != "" and bridge != null:
			var tex: Texture2D = bridge.get_texture(img_uri)
			if tex != null:
				draw_texture_rect(tex, Rect2(0, 0, w, h), false)
		var ww := maxf(1.0, UIKit.f(mm, "worldW", 1000.0))
		var wh := maxf(1.0, UIKit.f(mm, "worldH", 1000.0))
		for p in UIKit.arr(mm, "portals"):
			draw_circle(Vector2((UIKit.f(p, "x") / ww) * w, (UIKit.f(p, "y") / wh) * h), 5.0, Color(0.30, 0.89, 0.96))
		for n in UIKit.arr(mm, "npcs"):
			var ht := UIKit.b(n, "hasTask")
			draw_circle(Vector2((UIKit.f(n, "x") / ww) * w, (UIKit.f(n, "y") / wh) * h), 3.5 if ht else 2.5, UIKit.COL_GOLD if ht else UIKit.COL_JADE)
		var hx := (UIKit.f(mm, "heroX") / ww) * w
		var hy := (UIKit.f(mm, "heroY") / wh) * h
		draw_circle(Vector2(hx, hy), 6.0, UIKit.COL_GOLD)
		draw_circle(Vector2(hx, hy), 4.0, Color.WHITE)
		draw_rect(Rect2(0, 0, w, h), UIKit.COL_GOLD_DIM, false, 1.5)

var craft_tab: String = ""
var auto_star: int = 1
var craft_qty: int = 1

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
var guild_notice_text: String = ""
var guild_rank_text: String = "长老"
var guild_title_text: String = "护法先锋"
var guild_donate_text: String = "500"
var guild_look_text: String = ""
var trade_gold_text: String = "100"

var vending_tab: String = ""
var vending_ad_text: String = ""
var vending_price_text: String = "100"
var vending_word_text: String = ""

## Set by Main: aim the chat drawer at a player.
var whisper: Callable = Callable()

var dialogue_key: String = ""
var dialogue_input_val: String = ""

func on_open_sheet(sheet_id: String) -> void:
	match sheet_id:
		"craft":
			craft_tab = ""
			craft_qty = 1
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
			vending_tab = ""

func _build_stage_selector(ws: Dictionary, snap: Dictionary) -> Control:
	var sc := ScrollContainer.new()
	sc.custom_minimum_size = Vector2(340, 0)
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var v := VBoxContainer.new()
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	v.add_theme_constant_override("separation", 7)
	sc.add_child(v)
	v.add_child(UIKit.label("轻触选择目标装备", 13, UIKit.COL_GOLD))

	var ws_open := UIKit.b(ws, "open")
	for eq_v in UIKit.arr(snap, "equip"):
		var eq: Dictionary = eq_v
		if not UIKit.has_dict(eq, "item"):
			continue
		var it := UIKit.dict(eq, "item")
		var sidx := UIKit.i(eq, "slotIdx")
		var enc := UIKit.i(it, "enchant")
		var eb := UIKit.btn(
			"[穿戴·%s] %s%s" % [UIKit.s(eq, "label"), UIKit.s(it, "name"), (" +%d" % enc) if enc > 0 else ""],
			"craft.eq.%d" % sidx,
			"default",
			14,
			46.0
		)
		eb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		UIKit.attach_btn_icon(eb, UIKit.s(it, "icon"), Vector2(28, 28), 42)
		eb.pressed.connect(func() -> void:
			if ws_open:
				UIKit.act("workshop_select", "Equip:%d" % sidx)
			else:
				UIKit.act("craft_stage_equip", "", sidx)
		)
		v.add_child(eb)

	for it_v in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
		var it: Dictionary = it_v
		if not UIKit.b(it, "equippable"):
			continue
		var sl := UIKit.i(it, "slot")
		var enc := UIKit.i(it, "enchant")
		var bb := UIKit.btn(
			"[行囊] %s%s" % [UIKit.s(it, "name"), (" +%d" % enc) if enc > 0 else ""],
			"craft.bag.%d" % sl,
			"default",
			14,
			46.0
		)
		bb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		UIKit.attach_btn_icon(bb, UIKit.s(it, "icon"), Vector2(28, 28), 42)
		bb.pressed.connect(func() -> void:
			if ws_open:
				UIKit.act("workshop_select", "Bag:%d" % sl)
			else:
				UIKit.act("craft_add_bag", "", sl)
		)
		v.add_child(bb)
	return sc

## 升级 / 锻造神器: before and after, what it costs and where that comes from.
## The server works the preview out, only while 欧冶子's window is open.
func _build_upgrade(body: Control, ws: Dictionary, snap: Dictionary, forge: bool, on_close: Callable) -> void:
	if not UIKit.b(ws, "open"):
		body.add_child(UIKit.wrap_label(
			"升级装备和锻造神器要找欧冶子：点他对话，这里就能用。", 15, UIKit.COL_TEXT, "craft.upgrade.closed"
		))
		var go := UIKit.btn("前往欧冶子", "craft.upgrade.go", "gold", 15, 46.0)
		go.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		go.pressed.connect(func() -> void:
			UIKit.act("guide_find", "欧冶子")
			on_close.call()
		)
		body.add_child(go)
		return

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)
	split.add_child(_build_stage_selector(ws, snap))
	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 8)
	split.add_child(rv)

	var up := UIKit.dict(ws, "upgrade")
	if up.is_empty() or not UIKit.b(up, "loaded") or UIKit.b(up, "forge") != forge:
		rv.add_child(UIKit.label("正在读取欧冶子打造预览…", 14, UIKit.COL_MUTED))
		return
	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	rv.add_child(sc)
	var info := VBoxContainer.new()
	info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	info.add_theme_constant_override("separation", 7)
	sc.add_child(info)

	var target := UIKit.s(up, "target")
	if target != "":
		info.add_child(UIKit.wrap_label("%s  ➔  %s" % [UIKit.s(up, "current"), target], 15, UIKit.COL_GOLD, "craft.upgrade.target"))
	else:
		info.add_child(UIKit.wrap_label(
			"只有仙器装备和坐骑可以锻造成神器" if forge else "这件没有下一阶可升（装备最高 90 级）",
			14, UIKit.COL_MUTED, "craft.upgrade.target"
		))
	info.add_child(UIKit.wrap_label("强化星级、品质、洗练词条和宝石全部保留", 13, UIKit.COL_JADE))
	if forge:
		info.add_child(UIKit.wrap_label("锻造后强化上限 7★ 变 16★，洗练槽位 2 条变 3 条，并重铸神器附加属性", 13, UIKit.COL_TEXT))

	var rows := UIKit.arr(up, "rows")
	if not rows.is_empty():
		var grid := GridContainer.new()
		grid.columns = 2
		grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		grid.add_theme_constant_override("h_separation", 14)
		grid.add_theme_constant_override("v_separation", 4)
		info.add_child(grid)
		for row_v in rows:
			var row: Array = row_v
			var delta := int(row[2]) - int(row[1])
			var cell := UIKit.label(
				"%s %d ➔ %d%s" % [str(row[0]), int(row[1]), int(row[2]), (" (+%d)" % delta) if delta > 0 else ""],
				13, UIKit.COL_JADE if delta > 0 else UIKit.COL_TEXT
			)
			cell.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			grid.add_child(cell)

	var sources := UIKit.arr(up, "sources")
	var costs := UIKit.arr(up, "costs")
	for k in range(costs.size()):
		info.add_child(UIKit.wrap_label(str(costs[k]), 13, UIKit.COL_GOLD, "craft.upgrade.cost.%d" % k))
		if k < sources.size():
			info.add_child(UIKit.wrap_label(str(sources[k]), 12, UIKit.COL_MUTED))

	var msg := UIKit.s(up, "message")
	if msg == "" and UIKit.b(up, "ok"):
		msg = "成功了，现在是%s" % UIKit.s(up, "current")
	if msg != "":
		rv.add_child(UIKit.wrap_label(msg, 13, UIKit.COL_JADE if UIKit.b(up, "ok") or UIKit.b(up, "confirm") else UIKit.COL_DANGER, "craft.upgrade.message"))
	var confirm := UIKit.btn("确认锻造神器" if forge else "确认升级装备", "craft.upgrade.confirm", "gold", 15, 46.0)
	confirm.disabled = not UIKit.b(up, "confirm")
	var target_id := UIKit.s(up, "targetId")
	confirm.pressed.connect(func() -> void: UIKit.act("workshop_upgrade", target_id, 1 if forge else 0))
	rv.add_child(confirm)

func build_craft(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var ws := UIKit.dict(snap, "workshop")
	var craft := UIKit.dict(snap, "craft")
	var has_recycle := UIKit.has_dict(snap, "recycle")
	var recycle := UIKit.dict(snap, "recycle")
	var enh := UIKit.dict(ws, "enhance")

	if craft_tab == "":
		if has_recycle:
			craft_tab = "recycle"
		elif UIKit.has_dict(ws, "inlay"):
			craft_tab = "inlay"
		elif UIKit.has_dict(ws, "refine"):
			craft_tab = "refine"
		else:
			craft_tab = "enhance"

	var sh := UIKit.make_sheet(
		"sheet.craft",
		"神兵工坊 · 百工造物",
		[
			{"id": "enhance", "label": "强化"},
			{"id": "upgrade", "label": "升级"},
			{"id": "forge", "label": "锻造神器"},
			{"id": "inlay", "label": "镶嵌"},
			{"id": "refine", "label": "洗练"},
			{"id": "craft", "label": "制造"},
			{"id": "recycle", "label": "回收"},
		],
		craft_tab,
		func(tid: String) -> void:
			craft_tab = tid
			if tid == "recycle":
				UIKit.act("recycle_open")
			elif tid == "inlay":
				UIKit.act("workshop_tab", "inlay")
				UIKit.act("inlay_open")
			elif tid == "refine":
				UIKit.act("workshop_tab", "refine")
				UIKit.act("refine_open")
			elif tid in ["enhance", "upgrade", "forge"]:
				UIKit.act("workshop_tab", tid)
			rerender.call(),
		func() -> void:
			if UIKit.has_dict(ws, "inlay"):
				UIKit.act("inlay_close")
			if UIKit.has_dict(ws, "refine"):
				UIKit.act("refine_close")
			if UIKit.b(ws, "open"):
				UIKit.act("workshop_close")
			if has_recycle:
				UIKit.act("recycle_close")
			craft_tab = ""
			on_close.call()
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	if craft_tab in ["enhance", "upgrade", "forge", "inlay", "refine"]:
		var owned: Array = []
		for row_v in UIKit.arr(ws, "owned"):
			owned.append("%s %d" % [str(row_v[0]), int(row_v[1])])
		if not owned.is_empty():
			body.add_child(UIKit.wrap_label("现有：" + "  ·  ".join(owned), 12, UIKit.COL_MUTED, "craft.owned"))

	if craft_tab == "enhance":
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 12)
		split.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(split)
		split.add_child(_build_stage_selector(ws, snap))

		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 8)
		split.add_child(rv)

		var has_it := UIKit.b(enh, "hasItem")
		rv.add_child(UIKit.label(
			("%s (+%d ➔ +%d)" % [UIKit.s(enh, "itemName"), UIKit.i(enh, "star"), UIKit.i(enh, "nextStar")]) if has_it else "请先从左侧放入一件装备",
			15,
			UIKit.COL_GOLD
		))
		rv.add_child(UIKit.label(
			"成功率：%d%%    强化宝石：%d / %d    银两：%d    元神：%d" % [
				UIKit.i(enh, "successPct"),
				UIKit.i(enh, "gemsOwned"),
				UIKit.i(enh, "gemsReq"),
				UIKit.i(enh, "goldReq"),
				UIKit.i(enh, "numenReq"),
			],
			12,
			UIKit.COL_JADE
		))
		if has_it:
			var drop := UIKit.i(enh, "failDrop")
			var mult := UIKit.arr(enh, "multPct")
			var base := UIKit.i(enh, "basePct")
			rv.add_child(UIKit.wrap_label(
				"失败：%s%s%s" % [
					"不掉星" if drop == 0 else "掉 %d★" % drop,
					("    属性倍率：%d%% ➔ %d%%" % [int(mult[0]), int(mult[1])]) if mult.size() >= 2 else "",
					("    基础成功率 %d%%，幸运符加成后 %d%%" % [base, UIKit.i(enh, "successPct")]) if UIKit.i(enh, "successPct") > base else "",
				],
				12,
				UIKit.COL_JADE if drop == 0 else UIKit.COL_DANGER
			))
			rv.add_child(UIKit.label(
				("强化保底：%d / 200（满 200 下次必成）" % UIKit.i(enh, "pity")) if enh.get("pity") != null else "强化保底：失败会累积，满 200 下次必成",
				12, UIKit.COL_TEXT, "craft.pity"
			))
			var charms := UIKit.arr(enh, "charms")
			if charms.size() >= 3:
				rv.add_child(UIKit.wrap_label(
					"背包里的符会自动用掉：幸运符(+10%%) %d · 保护符(不掉星) %d · 灵符(少掉1★) %d" % [int(charms[0]), int(charms[1]), int(charms[2])],
					12, UIKit.COL_GOLD
				))
		var rsn := UIKit.s(enh, "reason")
		if rsn != "":
			rv.add_child(UIKit.wrap_label(rsn, 12, Color(1.0, 0.72, 0.45)))
		var ntc := UIKit.dict(enh, "notice")
		if not ntc.is_empty():
			rv.add_child(UIKit.wrap_label(UIKit.s(ntc, "text"), 12, UIKit.COL_JADE if UIKit.b(ntc, "ok") else UIKit.COL_DANGER))
		var ae_sum := UIKit.s(UIKit.dict(ws, "autoEnhance"), "summary")
		if ae_sum != "":
			rv.add_child(UIKit.wrap_label(ae_sum, 12, UIKit.COL_GOLD))

		var slots_r := HBoxContainer.new()
		slots_r.add_theme_constant_override("separation", 6)
		for s_v in UIKit.arr(craft, "slots"):
			var sd: Dictionary = s_v
			var sl := UIKit.i(sd, "slot")
			var usb := UIKit.btn("%s ✕" % UIKit.s(sd, "name"), "craft.unstage.%d" % sl, "default", 11, 28.0)
			usb.pressed.connect(func() -> void: UIKit.act("craft_remove", "", sl))
			slots_r.add_child(usb)
		rv.add_child(slots_r)

		var sp := Control.new()
		sp.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_child(sp)

		var ae := UIKit.dict(ws, "autoEnhance")
		# The preview knows the item's cap: 11 for a pet, up to 12 in one go else.
		var star_cap := mini(UIKit.i(enh, "starCap"), 12)
		if star_cap < 1:
			star_cap = 12
		auto_star = mini(auto_star, star_cap)
		var bot := HBoxContainer.new()
		bot.add_theme_constant_override("separation", 10)
		rv.add_child(bot)

		var st_inc := UIKit.btn("目标+%d" % auto_star, "craft.auto_star_inc", "default", 14, 46.0)
		st_inc.pressed.connect(func() -> void:
			auto_star = (auto_star % star_cap) + 1
			st_inc.text = "目标+%d" % auto_star
			UIKit.act("auto_enhance_target", "", auto_star)
		)
		bot.add_child(st_inc)

		if UIKit.b(ae, "running"):
			var astop := UIKit.btn("■ 停止自动 (%d次)" % UIKit.i(ae, "attempts"), "craft.auto_stop", "danger", 15, 46.0)
			astop.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			astop.pressed.connect(func() -> void: UIKit.act("auto_enhance_stop"))
			bot.add_child(astop)
		else:
			var astart := UIKit.btn("⚡ 自动强化", "craft.auto_start", "jade", 15, 46.0)
			astart.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			astart.pressed.connect(func() -> void: UIKit.act("auto_enhance_start", "", auto_star))
			bot.add_child(astart)

		var ebtn := UIKit.btn("✨ 单次淬炼", "craft.enhance_btn", "gold", 15, 46.0)
		ebtn.disabled = not UIKit.b(enh, "canEnhance")
		ebtn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ebtn.pressed.connect(func() -> void: UIKit.act("workshop_enhance"))
		bot.add_child(ebtn)

	elif craft_tab == "upgrade" or craft_tab == "forge":
		_build_upgrade(body, ws, snap, craft_tab == "forge", on_close)

	elif craft_tab == "inlay":
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 12)
		split.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(split)
		split.add_child(_build_stage_selector(ws, snap))

		var inl := UIKit.dict(ws, "inlay")
		var rv_sc := ScrollContainer.new()
		rv_sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		split.add_child(rv_sc)
		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 6)
		rv_sc.add_child(rv)

		rv.add_child(UIKit.label(UIKit.s(inl, "itemLine", "请先放入可镶嵌的装备或坐骑"), 14, UIKit.COL_GOLD))
		var imsg := UIKit.s(inl, "message")
		if imsg != "":
			rv.add_child(UIKit.wrap_label(imsg, 12, UIKit.COL_DANGER if UIKit.b(inl, "isError") else UIKit.COL_JADE))
		for row_v in UIKit.arr(inl, "rows"):
			var r: Dictionary = row_v
			var sw := UIKit.i(r, "statWire")
			var hb := HBoxContainer.new()
			hb.add_theme_constant_override("separation", 8)
			var inf := UIKit.label(
				"%s +%d（%d 层，下层 +%d）  %s %d/%d" % [
					UIKit.s(r, "label"), UIKit.i(r, "totalBonus"), UIKit.i(r, "stacks"), UIKit.i(r, "nextBonus"),
					UIKit.s(r, "gem"), UIKit.i(r, "gemsOwned"), UIKit.i(r, "nextCost"),
				],
				12,
				UIKit.COL_TEXT
			)
			inf.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hb.add_child(inf)
			var ib := UIKit.btn("镶嵌", "craft.inlay.%d" % sw, "gold", 12, 32.0)
			ib.disabled = not UIKit.b(r, "canInlay")
			ib.pressed.connect(func() -> void: UIKit.act("inlay_exec", "", sw))
			hb.add_child(ib)
			rv.add_child(hb)

	elif craft_tab == "refine":
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 12)
		split.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(split)
		split.add_child(_build_stage_selector(ws, snap))

		var ref_d := UIKit.dict(ws, "refine")
		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 6)
		split.add_child(rv)

		var iname := UIKit.s(ref_d, "itemName")
		rv.add_child(UIKit.label(("词条洗练：%s" % iname) if iname != "" else "请先放入可洗练的装备", 14, UIKit.COL_GOLD))
		if UIKit.s(ref_d, "costLine") != "":
			rv.add_child(UIKit.label(UIKit.s(ref_d, "costLine"), 12, UIKit.COL_MUTED))
		if UIKit.s(ref_d, "pityLine") != "":
			rv.add_child(UIKit.wrap_label(UIKit.s(ref_d, "pityLine"), 12, UIKit.COL_JADE, "craft.refine.pity"))
		if UIKit.s(ref_d, "message") != "":
			rv.add_child(UIKit.label(UIKit.s(ref_d, "message"), 12, UIKit.COL_JADE))

		for r_v in UIKit.arr(ref_d, "rows"):
			var r: Dictionary = r_v
			var ridx := UIKit.i(r, "idx")
			var hb := HBoxContainer.new()
			hb.add_theme_constant_override("separation", 8)
			var cand := UIKit.s(r, "candidate")
			var cur_col := Color(UIKit.s(r, "currentColor", "#ffffff"))
			var rl := UIKit.wrap_label(UIKit.s(r, "current"), 13, cur_col)
			rl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hb.add_child(rl)
			if cand != "":
				var cand_col := Color(UIKit.s(r, "candidateColor", "#ffffff"))
				var cl := UIKit.wrap_label("➔ %s" % cand, 13, cand_col)
				cl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				hb.add_child(cl)
			if UIKit.b(r, "lockable"):
				var tmask := UIKit.i(r, "toggledMask")
				var lkb := UIKit.btn("🔒 已锁" if UIKit.b(r, "locked") else "🔓 锁定", "craft.refine_lock.%d" % ridx, "default", 11, 28.0)
				lkb.pressed.connect(func() -> void: UIKit.act("refine_locks", "", tmask))
				hb.add_child(lkb)
			rv.add_child(hb)

		var sp := Control.new()
		sp.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_child(sp)

		var bot := HBoxContainer.new()
		bot.alignment = BoxContainer.ALIGNMENT_END
		bot.add_theme_constant_override("separation", 8)
		rv.add_child(bot)
		if UIKit.b(ref_d, "choiceEnabled"):
			var d_b := UIKit.btn("放弃新词条", "craft.refine_discard", "default", 12, 36.0)
			d_b.pressed.connect(func() -> void: UIKit.act("refine_discard"))
			var k_b := UIKit.btn("保留新词条", "craft.refine_keep", "gold", 12, 36.0)
			k_b.pressed.connect(func() -> void: UIKit.act("refine_keep"))
			bot.add_child(d_b)
			bot.add_child(k_b)
		else:
			var lmask := UIKit.i(ref_d, "lockMask", 0)
			var roll_b := UIKit.btn("🔮 洗练词条", "craft.refine_roll", "gold", 13, 36.0)
			roll_b.disabled = not UIKit.b(ref_d, "rollEnabled")
			roll_b.pressed.connect(func() -> void: UIKit.act("refine_roll", "", lmask))
			bot.add_child(roll_b)

	elif craft_tab == "craft":
		var cols := HBoxContainer.new()
		cols.add_theme_constant_override("separation", 10)
		cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(cols)

		var op_sc := ScrollContainer.new()
		op_sc.custom_minimum_size = Vector2(180, 0)
		cols.add_child(op_sc)
		var op_v := VBoxContainer.new()
		op_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		op_v.add_theme_constant_override("separation", 5)
		op_sc.add_child(op_v)
		var sel_op := UIKit.i(craft, "selectedOp")
		for op_item in UIKit.arr(craft, "operations"):
			var act_id := UIKit.i(op_item, "action")
			var ob := UIKit.btn(UIKit.s(op_item, "label"), "craft.op.%d" % act_id, "gold" if sel_op == act_id else "default", 12, 34.0)
			ob.pressed.connect(func() -> void: UIKit.act("craft_op", "", act_id))
			op_v.add_child(ob)

		var rec_sc := ScrollContainer.new()
		rec_sc.custom_minimum_size = Vector2(320, 0)
		cols.add_child(rec_sc)
		var rec_v := VBoxContainer.new()
		rec_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rec_v.add_theme_constant_override("separation", 5)
		rec_sc.add_child(rec_v)
		var recipes := UIKit.arr(craft, "recipes")
		var sel_rec := UIKit.i(craft, "selectedRecipe", 0)
		var listed := 0
		for r_item in (recipes if UIKit.b(craft, "needsRecipe", true) else []):
			var ridx := UIKit.i(r_item, "idx")
			if not UIKit.b(r_item, "listed", true):
				continue
			listed += 1
			var rb := UIKit.btn("%s (%s Lv.%d)" % [UIKit.s(r_item, "outName"), UIKit.s(r_item, "reqSkill"), UIKit.i(r_item, "reqLevel")], "craft.recipe.%d" % ridx, "active" if sel_rec == ridx else "default", 12, 38.0)
			rb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			UIKit.attach_btn_icon(rb, UIKit.s(r_item, "outIcon"), Vector2(24, 24), 36)
			rb.pressed.connect(func() -> void: UIKit.act("craft_recipe", "", ridx))
			rec_v.add_child(rb)
		if not UIKit.b(craft, "needsRecipe", true):
			rec_v.add_child(UIKit.label("点背包里的物品放进去", 13, UIKit.COL_GOLD))
			for it_v in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
				var bag_sl := UIKit.i(it_v, "slot")
				var ab := UIKit.btn("%s ×%d" % [UIKit.s(it_v, "name"), UIKit.i(it_v, "qty", 1)], "craft.put.%d" % bag_sl, "default", 13, 40.0)
				ab.alignment = HORIZONTAL_ALIGNMENT_LEFT
				UIKit.attach_btn_icon(ab, UIKit.s(it_v, "icon"), Vector2(24, 24), 36)
				ab.pressed.connect(func() -> void: UIKit.act("craft_add_bag", "", bag_sl))
				rec_v.add_child(ab)
		elif listed == 0:
			rec_v.add_child(UIKit.wrap_label("这一类还没有能做的配方：先学会对应的生活技能，或提高技能等级。", 12, UIKit.COL_MUTED))

		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 6)
		cols.add_child(rv)
		var needs_recipe := UIKit.b(craft, "needsRecipe", true)
		rv.add_child(UIKit.label("所需材料" if needs_recipe else "放入的物品（点一下取回）", 13, UIKit.COL_GOLD))
		if not needs_recipe:
			for s_v in UIKit.arr(craft, "slots"):
				var sl := UIKit.i(s_v, "slot")
				var ub := UIKit.btn("%s ✕" % UIKit.s(s_v, "name"), "craft.unstage.%d" % sl, "default", 13, 40.0)
				ub.pressed.connect(func() -> void: UIKit.act("craft_remove", "", sl))
				rv.add_child(ub)
		if needs_recipe and sel_rec >= 0 and sel_rec < recipes.size():
			for req in UIKit.arr(recipes[sel_rec], "reqs"):
				var req_r := HBoxContainer.new()
				req_r.add_theme_constant_override("separation", 6)
				req_r.add_child(UIKit.async_icon(UIKit.s(req, "icon"), UIKit.s(req, "name"), Vector2(22, 22)))
				req_r.add_child(UIKit.label("%s：%d / %d" % [UIKit.s(req, "name"), UIKit.i(req, "owned"), UIKit.i(req, "req")], 12, UIKit.COL_JADE if UIKit.b(req, "ok") else UIKit.COL_DANGER))
				rv.add_child(req_r)
		var cres := UIKit.dict(craft, "result")
		if not cres.is_empty():
			rv.add_child(UIKit.label(UIKit.s(cres, "reason", "产出：%s" % UIKit.s(cres, "output")), 12, UIKit.COL_JADE if UIKit.b(cres, "ok") else UIKit.COL_DANGER))
		var sp := Control.new()
		sp.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_child(sp)
		var bot := HBoxContainer.new()
		bot.add_theme_constant_override("separation", 6)
		rv.add_child(bot)
		var qb := UIKit.btn("×%d" % craft_qty, "craft.qty_cycle", "default", 12, 38.0)
		qb.pressed.connect(func() -> void:
			craft_qty = 5 if craft_qty == 1 else 1
			rerender.call()
		)
		qb.visible = needs_recipe
		var sb := UIKit.btn("🔨 开始制造" if needs_recipe else "开始", "craft.start", "gold", 13, 38.0)
		sb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		sb.pressed.connect(func() -> void: UIKit.act("craft_start", "", craft_qty))
		bot.add_child(qb)
		bot.add_child(sb)

	elif craft_tab == "recycle":
		body.add_child(UIKit.label("一键回收：勾选要回收的品级（凡器不回收；已绑定、强化、镶嵌、洗练过的自动跳过）", 14, UIKit.COL_GOLD))
		var mask := UIKit.i(recycle, "classMask", 3)
		var counts := UIKit.arr(recycle, "counts")
		var q_names := ["法器(绿)", "宝器(蓝)", "仙器(紫)", "神器(金)"]
		var m_row := HBoxContainer.new()
		m_row.add_theme_constant_override("separation", 8)
		body.add_child(m_row)
		for bit in range(4):
			var chk := ((mask & (1 << bit)) != 0)
			var cnt := int(counts[bit]) if bit < counts.size() else 0
			var mb := UIKit.btn("%s %s (%d件)" % ["☑" if chk else "☐", q_names[bit], cnt], "craft.recycle_mask.%d" % bit, "active" if chk else "default", 13, 44.0)
			mb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			var cap_bit := bit
			mb.pressed.connect(func() -> void: UIKit.act("recycle_toggle", "", cap_bit))
			m_row.add_child(mb)

		body.add_child(UIKit.wrap_label(
			"预计可回收 %d 件装备，获得银两 %d、元神 %d  %s" % [
				UIKit.i(recycle, "previewItems"),
				UIKit.i(recycle, "previewGold"),
				UIKit.i(recycle, "previewNumen"),
				UIKit.s(recycle, "message"),
			],
			13,
			UIKit.COL_TEXT
		))
		body.add_child(UIKit.wrap_label(
			"每件得：法器 1000仙币+1元神，0.1%强化宝石 · 宝器 3000仙币+5元神，0.5%强化宝石、0.2%洗练石 · "
			+ "仙器 10000仙币+30元神，5%强化宝石、3%洗练石、1%属性宝石、1%神器碎片 · "
			+ "神器 50000仙币+150元神，必得神器碎片，30%洗练石、15%属性宝石",
			12, UIKit.COL_MUTED, "craft.recycle.rewards"
		))
		var caps: Array = []
		for cap_v in UIKit.arr(recycle, "caps"):
			caps.append("%s %d/%d" % [str(cap_v[0]), int(cap_v[1]), int(cap_v[2])])
		if not caps.is_empty():
			body.add_child(UIKit.wrap_label("今天已得：" + "  ·  ".join(caps), 12, UIKit.COL_JADE, "craft.recycle.caps"))
		_build_auto_recycle(body, UIKit.dict(recycle, "auto"))
		body.add_child(UIKit.wrap_label(
			"一键分解不看上面的勾选：凡器到仙器全部分解成材料，现在可分解 %d 件。" % UIKit.i(recycle, "decomposeItems"),
			13,
			UIKit.COL_DANGER
		))
		var sp := Control.new()
		sp.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(sp)
		var bot := HBoxContainer.new()
		bot.alignment = BoxContainer.ALIGNMENT_END
		bot.add_theme_constant_override("separation", 10)
		body.add_child(bot)
		var dec_b := UIKit.btn("一键分解（%d件）" % UIKit.i(recycle, "decomposeItems"), "craft.decompose_exec", "jade", 13, 40.0)
		dec_b.disabled = not UIKit.b(recycle, "canDecompose")
		dec_b.pressed.connect(func() -> void: UIKit.act("recycle_decompose"))
		var rec_b := UIKit.btn("一键回收（%d件）" % UIKit.i(recycle, "previewItems"), "craft.recycle_exec", "gold", 13, 40.0)
		rec_b.disabled = not UIKit.b(recycle, "canRecycle")
		rec_b.pressed.connect(func() -> void: UIKit.act("recycle_exec"))
		bot.add_child(dec_b)
		bot.add_child(rec_b)

## 自动回收: new drops the server takes apart by itself. 等级 0 is no limit.
func _build_auto_recycle(body: Control, auto: Dictionary) -> void:
	if auto.is_empty():
		return
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	body.add_child(row)
	var on := UIKit.b(auto, "enabled")
	var sw := UIKit.btn("%s 自动分解" % ("☑" if on else "☐"), "craft.auto_recycle", "active" if on else "default", 13, 42.0)
	sw.pressed.connect(func() -> void: UIKit.act("recycle_auto", "on", 0 if on else 1))
	row.add_child(sw)
	var level := UIKit.i(auto, "maxLevel")
	var down := UIKit.btn("－", "craft.auto_recycle.down", "default", 15, 42.0)
	down.custom_minimum_size = Vector2(42, 42)
	down.pressed.connect(func() -> void: UIKit.act("recycle_auto", "level", maxi(0, level - 5)))
	row.add_child(down)
	row.add_child(UIKit.label("等级不限" if level == 0 else "%d 级以下" % level, 13, UIKit.COL_TEXT, "craft.auto_recycle.level"))
	var up := UIKit.btn("＋", "craft.auto_recycle.up", "default", 15, 42.0)
	up.custom_minimum_size = Vector2(42, 42)
	up.pressed.connect(func() -> void: UIKit.act("recycle_auto", "level", mini(120, level + 5)))
	row.add_child(up)
	var mask := UIKit.i(auto, "classMask")
	var names := ["凡器", "法器", "宝器", "仙器"]
	for bit in range(names.size()):
		var picked := (mask & (1 << bit)) != 0
		var b := UIKit.btn("%s %s" % ["☑" if picked else "☐", names[bit]], "craft.auto_recycle.class.%d" % bit, "active" if picked else "default", 13, 42.0)
		b.pressed.connect(func() -> void: UIKit.act("recycle_auto", "class", bit))
		row.add_child(b)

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
	# Text that needs more room pushes the top up, never the bottom off-screen.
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
	head.add_child(cls)
	v.add_child(head)

	# NPC speech is the text players read most: well above the sheet sizes.
	var body := UIKit.wrap_label(UIKit.s(convo, "text"), 22, UIKit.COL_TEXT, "dialogue.text")
	body.add_theme_constant_override("line_spacing", 4)
	v.add_child(body)

	if is_input:
		var ir := HBoxContainer.new()
		ir.add_theme_constant_override("separation", 10)
		var din := UIKit.line_edit(dialogue_input_val, "请输入内容…", "dialogue.input", UIKit.b(convo, "password"), 44.0)
		din.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		din.text_changed.connect(func(val: String) -> void: dialogue_input_val = val)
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
	canvas.custom_minimum_size = Vector2(460, 380)
	canvas.size_flags_vertical = Control.SIZE_EXPAND_FILL
	canvas.tap_cb = func(wx: int, wy: int) -> void:
		UIKit.act("walk_to", "", wx, wy)
		on_close.call()
	UIKit.tag_hud(canvas, "map.canvas")
	split.add_child(canvas)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 6)
	split.add_child(rv)

	var f_in := UIKit.line_edit(map_filter, "搜索人物 / 怪物 / 地图（全世界）…", "map.filter", false, 36.0)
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
		var portals := UIKit.arr(mm, "portals")
		for pi in range(portals.size()):
			var p: Dictionary = portals[pi]
			var to_s := UIKit.s(p, "to")
			if q != "" and not to_s.contains(q):
				continue
			var px := UIKit.i(p, "x")
			var py := UIKit.i(p, "y")
			rows.append({
				"text": "🌀 前往：%s (%d,%d)" % [to_s, px, py],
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
				"text": "%s%s (%d,%d)  寻路 ▸" % ["★ " if UIKit.b(npc, "hasTask") else "", nname, nx, ny],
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
	rv.add_child(f_in)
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

static func _is_damaged(it: Dictionary) -> bool:
	return UIKit.i(it, "wearMax") > 0 and UIKit.i(it, "wear") < UIKit.i(it, "wearMax")

func _shop_services(body: VBoxContainer, snap: Dictionary, rerender: Callable) -> void:
	var bag_items := UIKit.arr(UIKit.dict(snap, "bag"), "items")
	var worn_damaged: Array = UIKit.arr(snap, "equip").filter(
		func(eq: Dictionary) -> bool: return _is_damaged(UIKit.dict(eq, "item"))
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
	var damaged := not worn_damaged.is_empty() or bag_items.any(_is_damaged)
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
		if _is_damaged(it):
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

## One offered item: icon, name with +N in its class colour; hold for details.
func _trade_item(item: Dictionary, hud_id: String) -> Control:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	row.add_child(UIKit.async_icon(UIKit.s(item, "icon"), UIKit.s(item, "name"), Vector2(30, 30)))
	var lbl := UIKit.label("%s ×%d" % [HintCard.item_title(item), UIKit.i(item, "qty", 1)], 13, HintCard.title_color(UIKit.arr(item, "hint")), hud_id)
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	HintCard.attach_item(lbl, item)
	row.add_child(lbl)
	return row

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
		UIKit.s(ud, "location"),
	], 13, UIKit.COL_GOLD)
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
	var gear := UIKit.btn("装备", "%s_inspect.%d" % [prefix, idx], "default", 11, 30.0)
	gear.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 2))
	row.add_child(gear)
	var state := UIKit.btn("属性", "%s_attributes.%d" % [prefix, idx], "default", 11, 30.0)
	state.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 1))
	row.add_child(state)

## A button for what cannot be undone: the first tap asks, the second does it.
func _sure_btn(text: String, hud_id: String, sz: int, h: float, act: Callable) -> Button:
	var b := UIKit.btn(text, hud_id, "danger", sz, h)
	b.pressed.connect(func() -> void:
		if b.has_meta("asked"):
			act.call()
			return
		b.set_meta("asked", true)
		b.text = "再点一次确认"
		b.get_tree().create_timer(3.0).timeout.connect(func() -> void:
			if is_instance_valid(b):
				b.remove_meta("asked")
				b.text = text
		)
	)
	return b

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
	elif social_tab == "":
		social_tab = initial_tab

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

	if social_tab != "guild" and UIKit.has_dict(social, "userData"):
		body.add_child(_inspect_card(UIKit.dict(social, "userData")))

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
			if not ml:
				var loc_b := UIKit.btn("座标", "social.team_locate.%d" % midx, "default", 11, 28.0)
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
				var stb := UIKit.btn("逛摊", "social.nearby_stall.%d" % pidx, "gold", 11, 30.0)
				stb.pressed.connect(func() -> void:
					UIKit.act("vending_view", pid)
					on_open_sheet.call("vending")
				)
				hb.add_child(stb)
			var b_inv := UIKit.btn("邀入队", "social.nearby_invite.%d" % pidx, "jade", 11, 30.0)
			b_inv.pressed.connect(func() -> void: UIKit.act("team_invite", pname, pidx))
			var b_app := UIKit.btn("申入队", "social.nearby_apply.%d" % pidx, "default", 11, 30.0)
			b_app.pressed.connect(func() -> void: UIKit.act("team_apply", pname))
			var b_frd := UIKit.btn("加好友", "social.nearby_friend.%d" % pidx, "default", 11, 30.0)
			b_frd.pressed.connect(func() -> void: UIKit.act("friend_add", pname))
			var b_trd := UIKit.btn("交易", "social.nearby_trade.%d" % pidx, "default", 11, 30.0)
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
			var b_fol := UIKit.btn("跟随", "social.nearby_follow.%d" % pidx, "default", 11, 30.0)
			b_fol.pressed.connect(func() -> void: UIKit.act("follow_player", pid))
			more.add_child(b_fol)
			var b_chat := UIKit.btn("私聊", "social.nearby_chat.%d" % pidx, "default", 11, 30.0)
			b_chat.pressed.connect(func() -> void: _whisper(pname, on_open_sheet))
			more.add_child(b_chat)
			var b_prof := UIKit.btn("资料", "social.nearby_profile.%d" % pidx, "default", 11, 30.0)
			b_prof.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 0))
			more.add_child(b_prof)
			if UIKit.b(guild, "joined"):
				var b_gi := UIKit.btn("邀入帮", "social.nearby_guild.%d" % pidx, "default", 11, 30.0)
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
			var sb := UIKit.btn(sd[1], "social.rel_tab.%s" % sk, "active" if social_rel_sub == sk else "default", 12, 28.0)
			sb.pressed.connect(func() -> void:
				social_rel_sub = sk
				rerender.call()
			)
			sub_r.add_child(sb)
		body.add_child(sub_r)

		var in_r := HBoxContainer.new()
		in_r.add_theme_constant_override("separation", 6)
		var rin := UIKit.line_edit(social_input_text, "输入侠客名号…", "social.rel_input", false, 34.0)
		rin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rin.text_changed.connect(func(v: String) -> void: social_input_text = v)
		var radd := UIKit.btn("加仇人" if social_rel_sub == "enemies" else ("加屏蔽" if social_rel_sub == "blocked" else "加好友"), "social.rel_add", "gold", 12, 34.0)
		radd.pressed.connect(func() -> void:
			var nm := rin.text if is_instance_valid(rin) else social_input_text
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
				var prof_b := UIKit.btn("资料", "social.friend_profile.%d" % fidx, "default", 11, 30.0)
				prof_b.pressed.connect(func() -> void: UIKit.act("inspect_player", fname, 0))
				hb.add_child(prof_b)
				var chat_b := UIKit.btn("私聊", "social.friend_chat.%d" % fidx, "jade", 11, 30.0)
				chat_b.pressed.connect(func() -> void: _whisper(fname, on_open_sheet))
				hb.add_child(chat_b)
			var del_b := UIKit.btn("移除", "social.rel_del.%d" % fidx, "danger", 11, 28.0)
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
		_build_guild_look(body, social)
		if not UIKit.b(guild, "joined"):
			var cv := VBoxContainer.new()
			cv.custom_minimum_size = Vector2(360, 0)
			cv.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
			cv.size_flags_vertical = Control.SIZE_SHRINK_CENTER
			cv.add_theme_constant_override("separation", 8)
			body.add_child(cv)
			cv.add_child(UIKit.label("尚未加入帮派，可开宗立派或输入帮主名号申请加入：", 13, UIKit.COL_MUTED))
			var gin := UIKit.line_edit(social_input_text, "输入新帮派名号或帮主名号…", "guild.create_input", false, 36.0)
			gin.text_changed.connect(func(v: String) -> void: social_input_text = v)
			cv.add_child(gin)
			var gr := HBoxContainer.new()
			gr.add_theme_constant_override("separation", 8)
			var g_cr := UIKit.btn("创立帮派", "guild.create_btn", "gold", 13, 38.0)
			g_cr.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			g_cr.pressed.connect(func() -> void:
				var nm := gin.text if is_instance_valid(gin) else social_input_text
				UIKit.act("guild_create", nm)
			)
			var g_ap := UIKit.btn("申请入帮", "guild.apply_btn", "jade", 13, 38.0)
			g_ap.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			g_ap.pressed.connect(func() -> void:
				var nm := gin.text if is_instance_valid(gin) else social_input_text
				UIKit.act("guild_apply", nm)
			)
			gr.add_child(g_cr)
			gr.add_child(g_ap)
			cv.add_child(gr)
		else:
			var self_name := UIKit.s(UIKit.dict(snap, "hero"), "name")
			var is_master := (UIKit.s(guild, "master") == self_name)
			body.add_child(UIKit.label(
				_guild_line(guild), 13, UIKit.COL_GOLD, "guild.line"
			))
			var nr := HBoxContainer.new()
			nr.add_theme_constant_override("separation", 6)
			var nin := UIKit.line_edit(guild_notice_text, "发布宗门公告或输入邀请侠客名…", "guild.notice_input", false, 32.0)
			nin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			nin.text_changed.connect(func(v: String) -> void: guild_notice_text = v)
			var npub := UIKit.btn("发公告", "guild.notice_pub", "gold", 11, 32.0)
			npub.pressed.connect(func() -> void:
				var txt := nin.text if is_instance_valid(nin) else guild_notice_text
				UIKit.act("guild_notice", txt)
				guild_notice_text = ""
				if is_instance_valid(nin):
					nin.text = ""
			)
			var ninv := UIKit.btn("邀入帮", "guild.invite_btn", "jade", 11, 32.0)
			ninv.pressed.connect(func() -> void:
				var txt := nin.text if is_instance_valid(nin) else guild_notice_text
				UIKit.act("guild_invite", txt)
				guild_notice_text = ""
				if is_instance_valid(nin):
					nin.text = ""
			)
			nr.add_child(nin)
			nr.add_child(npub)
			nr.add_child(ninv)
			body.add_child(nr)
			if is_master:
				var sr := HBoxContainer.new()
				sr.add_theme_constant_override("separation", 6)
				body.add_child(sr)
				sr.add_child(UIKit.label("职位", 12, UIKit.COL_MUTED))
				var rk_in := UIKit.line_edit(guild_rank_text, "职位名", "guild.rank_input", false, 32.0)
				rk_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				rk_in.text_changed.connect(func(v: String) -> void: guild_rank_text = v)
				sr.add_child(rk_in)
				sr.add_child(UIKit.label("封号", 12, UIKit.COL_MUTED))
				var tt_in := UIKit.line_edit(guild_title_text, "封号", "guild.title_input", false, 32.0)
				tt_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				tt_in.text_changed.connect(func(v: String) -> void: guild_title_text = v)
				sr.add_child(tt_in)

			var sc := ScrollContainer.new()
			sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
			body.add_child(sc)
			var lv := VBoxContainer.new()
			lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			lv.add_theme_constant_override("separation", 5)
			sc.add_child(lv)

			for n_v in UIKit.arr(guild, "notices"):
				var n: Dictionary = n_v
				var nidx := UIKit.i(n, "idx")
				var nh := HBoxContainer.new()
				var nl := UIKit.label("📜 [%s] %s" % [UIKit.s(n, "author"), UIKit.s(n, "text")], 12, UIKit.COL_GOLD)
				nl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				nh.add_child(nl)
				if is_master:
					var ndel := UIKit.btn("删", "guild.notice_del.%d" % nidx, "default", 11, 26.0)
					ndel.pressed.connect(func() -> void: UIKit.act("guild_notice_del", "", nidx))
					nh.add_child(ndel)
				lv.add_child(nh)

			for m_v in UIKit.arr(guild, "members"):
				var m: Dictionary = m_v
				var midx := UIKit.i(m, "idx")
				var mname := UIKit.s(m, "name")
				var mh := HBoxContainer.new()
				mh.add_theme_constant_override("separation", 5)
				var ml := UIKit.label("%s %s (%s%s) · 贡献 %d" % [
					"🟢" if UIKit.b(m, "online") else "⚪",
					mname,
					UIKit.s(m, "rank"),
					("·%s" % UIKit.s(m, "title")) if UIKit.s(m, "title") != "" else "",
					UIKit.i(m, "contrib"),
				], 12, UIKit.COL_TEXT)
				ml.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				mh.add_child(ml)
				if is_master and mname != self_name:
					var rk_b := UIKit.btn("授职位", "guild.rank.%d" % midx, "default", 11, 30.0)
					rk_b.pressed.connect(func() -> void: UIKit.act("guild_rank", "%s:%s" % [mname, guild_rank_text]))
					var tt_b := UIKit.btn("赐封号", "guild.title.%d" % midx, "default", 11, 30.0)
					tt_b.pressed.connect(func() -> void: UIKit.act("guild_title", "%s:%s" % [mname, guild_title_text]))
					mh.add_child(_sure_btn("传位", "guild.transfer.%d" % midx, 11, 30.0, func() -> void: UIKit.act("guild_transfer", mname)))
					var kk_b := UIKit.btn("踢出", "guild.kick.%d" % midx, "danger", 11, 26.0)
					kk_b.pressed.connect(func() -> void: UIKit.act("guild_kick", mname))
					mh.add_child(rk_b)
					mh.add_child(tt_b)
					mh.add_child(kk_b)
				lv.add_child(mh)

			var bot := HBoxContainer.new()
			bot.alignment = BoxContainer.ALIGNMENT_END
			bot.add_theme_constant_override("separation", 8)
			var don_in := UIKit.line_edit(guild_donate_text, "银两", "guild.donate_input", false, 34.0)
			don_in.custom_minimum_size = Vector2(120, 34)
			don_in.text_changed.connect(func(v: String) -> void: guild_donate_text = v)
			bot.add_child(don_in)
			var don_b := UIKit.btn("捐献银两", "guild.donate", "default", 12, 34.0)
			don_b.pressed.connect(func() -> void: UIKit.act("guild_donate", guild_donate_text))
			bot.add_child(don_b)
			if is_master:
				bot.add_child(_sure_btn("解散帮派", "guild.dissolve", 12, 34.0, func() -> void: UIKit.act("guild_dissolve")))
			var lv_b := UIKit.btn("退出帮派", "guild.leave", "danger", 12, 34.0)
			lv_b.pressed.connect(func() -> void: UIKit.act("guild_leave"))
			bot.add_child(lv_b)
			body.add_child(bot)

	elif social_tab == "trade":
		var mine_locked := UIKit.b(trade, "mineLocked")
		var theirs_locked := UIKit.b(trade, "theirsLocked")
		var top := HBoxContainer.new()
		top.add_theme_constant_override("separation", 8)
		var tl := UIKit.label("正在与「%s」当面交易" % UIKit.s(trade, "partner"), 14, UIKit.COL_GOLD)
		tl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		top.add_child(tl)
		var tgin := UIKit.line_edit(trade_gold_text, "银两", "trade.gold_input", false, 32.0)
		tgin.text_changed.connect(func(v: String) -> void: trade_gold_text = v)
		var tgset := UIKit.btn("设银两", "trade.gold_set", "default", 12, 32.0)
		tgset.disabled = mine_locked
		tgset.pressed.connect(func() -> void:
			var amt := (tgin.text if is_instance_valid(tgin) else trade_gold_text).to_int()
			UIKit.act("trade_gold", "", amt)
		)
		top.add_child(tgin)
		top.add_child(tgset)
		body.add_child(top)

		var cols := HBoxContainer.new()
		cols.add_theme_constant_override("separation", 10)
		cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(cols)

		var b_sc := ScrollContainer.new()
		b_sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cols.add_child(b_sc)
		var bv := VBoxContainer.new()
		bv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		bv.add_theme_constant_override("separation", 4)
		b_sc.add_child(bv)
		bv.add_child(UIKit.label("背包（点一下放上，长按看属性）", 12, UIKit.COL_GOLD))
		for it_v in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
			var it: Dictionary = it_v
			var sl := UIKit.i(it, "slot")
			var tb := UIKit.btn("%s ×%d" % [HintCard.item_title(it), UIKit.i(it, "qty", 1)], "trade.add_bag.%d" % sl, "default", 11, 30.0)
			tb.disabled = mine_locked or UIKit.b(it, "bound")
			tb.pressed.connect(func() -> void: UIKit.act("trade_add", "", sl, -1))
			HintCard.attach_item(tb, it)
			bv.add_child(tb)

		var mv := VBoxContainer.new()
		mv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		mv.add_child(UIKit.label("我方：%d 两 %s" % [UIKit.i(trade, "mineGold"), "🔒" if mine_locked else ""], 13, UIKit.COL_TEXT))
		for mi in UIKit.arr(trade, "mineItems"):
			mv.add_child(_trade_item(mi, ""))
		cols.add_child(mv)

		var tv := VBoxContainer.new()
		tv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		tv.add_child(UIKit.label("对方：%d 两 %s" % [UIKit.i(trade, "theirsGold"), "🔒" if theirs_locked else ""], 13, UIKit.COL_TEXT))
		var theirs := UIKit.arr(trade, "theirsItems")
		for k in range(theirs.size()):
			tv.add_child(_trade_item(theirs[k], "trade.theirs.%d" % k))
		cols.add_child(tv)

		var bot := HBoxContainer.new()
		bot.alignment = BoxContainer.ALIGNMENT_END
		bot.add_theme_constant_override("separation", 8)
		var tc_b := UIKit.btn("取消交易", "trade.cancel", "danger", 12, 36.0)
		tc_b.pressed.connect(func() -> void: UIKit.act("trade_cancel"))
		var tl_b := UIKit.btn("解除锁定" if mine_locked else "锁定物品", "trade.lock", "default", 12, 36.0)
		tl_b.pressed.connect(func() -> void: UIKit.act("trade_unlock" if mine_locked else "trade_lock"))
		var ok_b := UIKit.btn("确认成交", "trade.confirm", "gold", 13, 36.0)
		ok_b.disabled = not (mine_locked and theirs_locked)
		ok_b.pressed.connect(func() -> void: UIKit.act("trade_confirm"))
		bot.add_child(tc_b)
		bot.add_child(tl_b)
		bot.add_child(ok_b)
		body.add_child(bot)

func _guild_line(g: Dictionary) -> String:
	var xp := UIKit.arr(g, "exp")
	return "%s · Lv.%d · 帮主 %s · 成员 %d/%d · 经验 %d/%d · 声望 %d · 资金 %d" % [
		UIKit.s(g, "name"), UIKit.i(g, "level"), UIKit.s(g, "master"),
		UIKit.i(g, "memberCount"), UIKit.i(g, "memberCap"),
		int(xp[0]) if xp.size() > 0 else 0, int(xp[1]) if xp.size() > 1 else 0,
		UIKit.i(g, "fame"), UIKit.i(g, "money"),
	]

## 查看帮派: any guild by its name or a member's name.
func _build_guild_look(body: Control, social: Dictionary) -> void:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	body.add_child(row)
	var look := UIKit.dict(social, "inspectedGuild")
	if not look.is_empty():
		var l := UIKit.wrap_label("查看：%s" % _guild_line(look), 12, UIKit.COL_JADE, "guild.look.line")
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(l)
		var close := UIKit.btn("关闭", "guild.look.close", "default", 12, 34.0)
		close.pressed.connect(func() -> void: UIKit.act("guild_close_inspect"))
		row.add_child(close)
		return
	var gin := UIKit.line_edit(guild_look_text, "查看别的帮派：输入帮派名或玩家名", "guild.look.input", false, 34.0)
	gin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	gin.text_changed.connect(func(v: String) -> void: guild_look_text = v)
	row.add_child(gin)
	var b := UIKit.btn("查看", "guild.look", "default", 12, 34.0)
	b.pressed.connect(func() -> void: UIKit.act("guild_inspect", guild_look_text))
	row.add_child(b)

func build_vending(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var vd := UIKit.dict(snap, "vending")
	var has_buyer := UIKit.has_dict(vd, "buyer")
	var buyer := UIKit.dict(vd, "buyer")
	var words := UIKit.dict(vd, "words")
	var on_sale := UIKit.b(vd, "onSale")

	if vending_tab == "":
		vending_tab = "buyer" if has_buyer else "seller"
	elif has_buyer and vending_tab == "seller" and not on_sale and UIKit.arr(vd, "saleItems").is_empty():
		vending_tab = "buyer"

	if vending_ad_text == "":
		vending_ad_text = UIKit.s(vd, "saleAd", "奇珍异宝欢迎选购")

	var active_seller_id := UIKit.s(buyer, "sellerId")
	if active_seller_id == "":
		active_seller_id = UIKit.s(words, "sellerId", UIKit.s(vd, "selfSellerId"))

	var tabs_arr: Array = [{"id": "seller", "label": "我的摊位 (营业中)" if on_sale else "我的摊位"}]
	if has_buyer:
		tabs_arr.append({"id": "buyer", "label": "%s的摊位" % UIKit.s(buyer, "sellerName")})
	tabs_arr.append({"id": "words", "label": "摊位留言板"})

	var sh := UIKit.make_sheet(
		"sheet.vending",
		"长安百货 · 摆摊市集",
		tabs_arr,
		vending_tab,
		func(tid: String) -> void:
			if tid == "words":
				UIKit.act("vending_words_open", active_seller_id)
			vending_tab = tid
			rerender.call(),
		func() -> void:
			UIKit.act("vending_close")
			vending_tab = ""
			on_close.call()
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	if vending_tab == "seller":
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 12)
		split.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(split)

		var b_sc := ScrollContainer.new()
		b_sc.custom_minimum_size = Vector2(340, 0)
		split.add_child(b_sc)
		var bv := VBoxContainer.new()
		bv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		bv.add_theme_constant_override("separation", 5)
		b_sc.add_child(bv)
		bv.add_child(UIKit.label("背包（点一下上架，长按看属性）", 12, UIKit.COL_GOLD))
		for it_v in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
			var it: Dictionary = it_v
			if UIKit.b(it, "bound"):
				continue
			var sl := UIKit.i(it, "slot")
			var vb := UIKit.btn("%s ×%d  上架 ▸" % [HintCard.item_title(it), UIKit.i(it, "qty", 1)], "vending.bag.%d" % sl, "default", 12, 34.0)
			vb.disabled = on_sale
			vb.pressed.connect(func() -> void: UIKit.act("vending_stage_bag", "", sl))
			HintCard.attach_item(vb, it)
			bv.add_child(vb)

		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 6)
		split.add_child(rv)

		var top_r := HBoxContainer.new()
		top_r.add_theme_constant_override("separation", 6)
		var ad_in := UIKit.line_edit(vending_ad_text, "摊位招牌…", "vending.ad_input", false, 32.0)
		ad_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ad_in.text_changed.connect(func(v: String) -> void: vending_ad_text = v)
		var ad_set := UIKit.btn("设招牌", "vending.ad_set", "default", 11, 32.0)
		ad_set.pressed.connect(func() -> void:
			var ad := ad_in.text if is_instance_valid(ad_in) else vending_ad_text
			UIKit.act("vending_set_ad", ad)
		)
		var pr_in := UIKit.line_edit(vending_price_text, "单价", "vending.price_input", false, 32.0)
		pr_in.custom_minimum_size = Vector2(80, 32)
		pr_in.text_changed.connect(func(v: String) -> void: vending_price_text = v)
		top_r.add_child(ad_in)
		top_r.add_child(ad_set)
		top_r.add_child(pr_in)
		rv.add_child(top_r)

		var s_sc := ScrollContainer.new()
		s_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_child(s_sc)
		var sv := VBoxContainer.new()
		sv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		sv.add_theme_constant_override("separation", 5)
		s_sc.add_child(sv)
		for it_v in UIKit.arr(vd, "saleItems"):
			var it: Dictionary = it_v
			var sl := UIKit.i(it, "slot")
			var shb := HBoxContainer.new()
			shb.add_theme_constant_override("separation", 6)
			var price := UIKit.i(it, "salePrice")
			var slbl := UIKit.label(
				"%s ×%d · %s" % [HintCard.item_title(it), UIKit.i(it, "qty", 1), ("单价 %d 两" % price) if price > 0 else "还没定价"],
				12,
				UIKit.COL_TEXT if price > 0 else UIKit.COL_DANGER
			)
			HintCard.attach_item(slbl, it)
			slbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			shb.add_child(slbl)
			if not on_sale:
				var sp_b := UIKit.btn("改价", "vending.set_price.%d" % sl, "jade", 11, 28.0)
				sp_b.pressed.connect(func() -> void:
					var pr := (pr_in.text if is_instance_valid(pr_in) else vending_price_text).to_int()
					UIKit.act("vending_set_price", "", sl, pr)
				)
				var us_b := UIKit.btn("下架", "vending.unstage.%d" % sl, "default", 11, 28.0)
				us_b.pressed.connect(func() -> void: UIKit.act("vending_unstage", "", sl))
				shb.add_child(sp_b)
				shb.add_child(us_b)
			sv.add_child(shb)

		var tog := UIKit.btn("收摊歇业" if on_sale else "开始摆摊营业", "vending.toggle", "danger" if on_sale else "gold", 13, 38.0)
		tog.pressed.connect(func() -> void: UIKit.act("vending_toggle"))
		rv.add_child(tog)

	elif vending_tab == "buyer":
		if UIKit.s(buyer, "ad") != "":
			body.add_child(UIKit.wrap_label("招牌：%s" % UIKit.s(buyer, "ad"), 13, UIKit.COL_GOLD, "vending.buyer.ad"))
		body.add_child(UIKit.label("长按商品看属性", 12, UIKit.COL_GOLD))
		if UIKit.s(buyer, "notice") != "":
			body.add_child(UIKit.wrap_label(UIKit.s(buyer, "notice"), 12, UIKit.COL_JADE, "vending.buyer.notice"))
		var sc := ScrollContainer.new()
		sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(sc)
		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 6)
		sc.add_child(lv)
		var sid := UIKit.s(buyer, "sellerId")
		for l_v in UIKit.arr(buyer, "listings"):
			var l: Dictionary = l_v
			var sl := UIKit.i(l, "slot")
			var it := UIKit.dict(l, "item")
			var bb := UIKit.btn("%s ×%d · 单价 %d 两  [购买]" % [HintCard.item_title(it), UIKit.i(it, "qty", 1), UIKit.i(l, "price")], "vending.buy.%d" % sl, "gold", 12, 38.0)
			bb.pressed.connect(func() -> void: UIKit.act("vending_buy", sid, sl, 1))
			HintCard.attach_item(bb, it)
			lv.add_child(bb)

	elif vending_tab == "words":
		var in_r := HBoxContainer.new()
		in_r.add_theme_constant_override("separation", 6)
		var win := UIKit.line_edit(vending_word_text, "给摊主留言…", "vending.word_input", false, 34.0)
		win.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		win.text_changed.connect(func(v: String) -> void: vending_word_text = v)
		var wpost := UIKit.btn("发布留言", "vending.word_post", "gold", 12, 34.0)
		wpost.pressed.connect(func() -> void:
			var wtxt := win.text if is_instance_valid(win) else vending_word_text
			UIKit.act("vending_word_post", "%s:%s" % [active_seller_id, wtxt])
			vending_word_text = ""
			if is_instance_valid(win):
				win.text = ""
		)
		in_r.add_child(win)
		in_r.add_child(wpost)
		body.add_child(in_r)

		var sc := ScrollContainer.new()
		sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(sc)
		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 5)
		sc.add_child(lv)
		for w_v in UIKit.arr(words, "rows"):
			var w: Dictionary = w_v
			var widx := UIKit.i(w, "idx")
			var wh := HBoxContainer.new()
			var wl := UIKit.label("[%s] %s" % [UIKit.s(w, "author"), UIKit.s(w, "word")], 12, UIKit.COL_TEXT)
			wl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			wh.add_child(wl)
			var wdel := UIKit.btn("删", "vending.word_del.%d" % widx, "danger", 11, 26.0)
			wdel.pressed.connect(func() -> void: UIKit.act("vending_word_del", active_seller_id, widx))
			wh.add_child(wdel)
			lv.add_child(wh)
