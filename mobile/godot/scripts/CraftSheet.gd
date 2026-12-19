class_name CraftSheet
extends RefCounted

## The 工坊 sheet: 欧冶子's workshop (强化 升级 锻造神器 洗练), 镶嵌, the 21
## operations of 生活技能 (制造) and 回收. What a button may do is decided by
## the shared core; a button that can do nothing is off and says why.

var tab: String = ""
var make := CraftMakePage.new()
var _open_sheet: Callable = Callable()

const WORKSHOP_TABS := ["enhance", "upgrade", "forge", "inlay", "refine"]

func open() -> void:
	tab = ""
	make.open()

func build(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	_open_sheet = on_open_sheet
	var ws := UIKit.dict(snap, "workshop")
	var tools := UIKit.dict(ws, "tools")
	# Until the player picks a tab, what is open on the server decides: the bag's
	# 批量回收 opens the sheet a moment before 回收 is there.
	var shown := tab
	if shown == "":
		if UIKit.has_dict(snap, "recycle"):
			shown = "recycle"
		elif UIKit.has_dict(ws, "inlay"):
			shown = "inlay"
		elif UIKit.has_dict(ws, "refine"):
			shown = "refine"
		else:
			shown = "enhance"

	var select := func(tid: String) -> void:
		tab = tid
		if tid == "recycle":
			UIKit.act("recycle_open")
		elif tid != "craft":
			UIKit.act("workshop_tab", tid)
			if tid == "inlay":
				UIKit.act("inlay_open")
			elif tid == "refine":
				UIKit.act("refine_open")
		rerender.call()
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
		shown,
		select,
		func() -> void:
			leave(snap)
			on_close.call()
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	if shown in WORKSHOP_TABS:
		var help := UIKit.b(tools, "showHelp")
		var hb := UIKit.btn("返回" if help else "说明", "craft.help", "default", 14, 40.0)
		hb.pressed.connect(func() -> void: UIKit.act("workshop_help"))
		(sh["header_right"] as HBoxContainer).add_child(hb)
		if help:
			_build_help(body, tools)
			return
		var owned: Array = []
		for row_v in UIKit.arr(ws, "owned"):
			owned.append("%s %d" % [str(row_v[0]), int(row_v[1])])
		if not owned.is_empty():
			body.add_child(UIKit.wrap_label("现有：" + "  ·  ".join(owned), 12, UIKit.COL_MUTED, "craft.owned"))
		# 强化 also answers 欧冶子's older question; the other three only his window.
		if shown == "enhance" and not UIKit.b(tools, "atSmith"):
			_build_far(body, "强化装备要找欧冶子：点他对话，这里就能用。装备不用先脱下来。", on_close)
			return
		if shown in ["upgrade", "forge"] and not UIKit.b(ws, "open"):
			_build_far(body, "升级装备和锻造神器要找欧冶子：点他对话，这里就能用。", on_close)
			return
		if shown == "refine" and not UIKit.b(ws, "open"):
			_build_far(body, "洗练装备要找欧冶子：点他对话，这里就能用。", on_close)
			return
		if UIKit.b(tools, "cluttered"):
			_build_cluttered(body, snap)
			return

	match shown:
		"enhance":
			_build_enhance(body, ws, snap)
		"upgrade", "forge":
			_build_upgrade(body, ws, snap, shown == "forge")
		"inlay":
			_build_inlay(body, ws, snap)
		"refine":
			_build_refine(body, ws, snap)
		"craft":
			make.build(body, snap, func() -> void: select.call("inlay"), rerender)
		"recycle":
			_build_recycle(body, UIKit.dict(snap, "recycle"))

## Ends what the sheet opened on the server. The box empties itself once the
## sheet is gone (`craft_sheet.rs`).
func leave(snap: Dictionary) -> void:
	var ws := UIKit.dict(snap, "workshop")
	if UIKit.has_dict(ws, "inlay"):
		UIKit.act("inlay_close")
	if UIKit.has_dict(ws, "refine"):
		UIKit.act("refine_close")
	if UIKit.b(ws, "open"):
		UIKit.act("workshop_close")
	if UIKit.has_dict(snap, "recycle"):
		UIKit.act("recycle_close")
	if UIKit.b(UIKit.dict(ws, "tools"), "showHelp"):
		UIKit.act("workshop_help")
	tab = ""

func _build_help(body: VBoxContainer, tools: Dictionary) -> void:
	body.add_child(UIKit.label("神兵工坊 · 装备提升速查", 16, UIKit.COL_GOLD, "craft.help.title"))
	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	body.add_child(sc)
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	list.add_theme_constant_override("separation", 10)
	sc.add_child(list)
	for tip in UIKit.arr(tools, "help"):
		list.add_child(UIKit.wrap_label(str(tip), 14, UIKit.COL_TEXT))

## A step that only works beside 欧冶子, and the way there.
func _build_far(body: VBoxContainer, text: String, on_close: Callable) -> void:
	body.add_child(UIKit.wrap_label(text, 15, UIKit.COL_TEXT, "craft.far"))
	var go := UIKit.btn("前往欧冶子", "craft.go_ouyezi", "gold", 15, 46.0)
	go.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	go.pressed.connect(func() -> void:
		UIKit.act("guide_find", "欧冶子")
		on_close.call()
	)
	body.add_child(go)

## The workshop works on one piece: anything else in the box goes back first.
func _build_cluttered(body: VBoxContainer, snap: Dictionary) -> void:
	body.add_child(UIKit.wrap_label(
		"格子里已有多件或不是装备的东西，先放回背包再用工坊。", 15, UIKit.COL_TEXT, "craft.cluttered"
	))
	var names: Array = []
	for item in UIKit.arr(UIKit.dict(snap, "craft"), "slots"):
		names.append(UIKit.s(item, "name"))
	body.add_child(UIKit.wrap_label("、".join(names), 13, UIKit.COL_MUTED))
	var back := UIKit.btn("一键移回背包", "craft.clear_box", "gold", 15, 46.0)
	back.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	back.pressed.connect(func() -> void: UIKit.act("craft_return_all"))
	body.add_child(back)

## Where a material comes from, with 去获取 to the 仙途活动 page that gives it.
func _source_row(source: Dictionary, hud_id: String) -> Control:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.add_child(UIKit.wrap_label(UIKit.s(source, "hint"), 12, UIKit.COL_MUTED))
	var page := UIKit.s(source, "tab")
	var go := UIKit.btn("去获取", hud_id, "default", 13, 40.0)
	go.pressed.connect(func() -> void:
		UIKit.act("workshop_source", page)
		tab = ""
		_open_sheet.call("activity")
	)
	row.add_child(go)
	return row

## Left list: what is in the box on top (tap to take back), then worn and bag
## gear. Another piece swaps places with the one in the box.
func _selector(snap: Dictionary) -> Control:
	var sc := ScrollContainer.new()
	sc.custom_minimum_size = Vector2(340, 0)
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	var v := VBoxContainer.new()
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	v.add_theme_constant_override("separation", 7)
	sc.add_child(v)
	v.add_child(UIKit.label("轻触选择目标装备", 13, UIKit.COL_GOLD))
	for item in UIKit.arr(UIKit.dict(snap, "craft"), "slots"):
		var slot := UIKit.i(item, "slot")
		_selector_row(v, item, "✓ 已选", "craft.unstage.%d" % slot, "active", func() -> void: UIKit.act("craft_remove", "", slot))
	for eq_v in UIKit.arr(snap, "equip"):
		if UIKit.has_dict(eq_v, "item"):
			var worn := UIKit.i(eq_v, "slotIdx")
			_selector_row(v, UIKit.dict(eq_v, "item"), "[穿戴·%s]" % UIKit.s(eq_v, "label"), "craft.eq.%d" % worn, "default", func() -> void: UIKit.act("workshop_select", "Equip:%d" % worn))
	for item in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
		if UIKit.b(item, "equippable"):
			var bag_slot := UIKit.i(item, "slot")
			_selector_row(v, item, "[行囊]", "craft.bag.%d" % bag_slot, "default", func() -> void: UIKit.act("workshop_select", "Bag:%d" % bag_slot))
	return sc

func _selector_row(list: VBoxContainer, item: Dictionary, tag: String, hud_id: String, look: String, tapped: Callable) -> void:
	var button := HintCard.item_button(item, "%s %s" % [tag, HintCard.item_title(item)], hud_id, look, 14, 46.0)
	button.pressed.connect(tapped)
	list.add_child(button)

func _split(body: VBoxContainer, snap: Dictionary) -> VBoxContainer:
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)
	split.add_child(_selector(snap))
	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 8)
	split.add_child(rv)
	return rv

func _build_enhance(body: VBoxContainer, ws: Dictionary, snap: Dictionary) -> void:
	var enh := UIKit.dict(ws, "enhance")
	var rv := _split(body, snap)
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
	if UIKit.i(enh, "gemsOwned") < UIKit.i(enh, "gemsReq"):
		rv.add_child(_source_row(UIKit.dict(UIKit.dict(ws, "tools"), "enhanceSource"), "craft.source.enhance"))
	if has_it:
		var drop := UIKit.i(enh, "failDrop")
		var floor_star := UIKit.i(enh, "noSetbackStar")
		var sure := UIKit.b(enh, "sureToday")
		if UIKit.s(enh, "sureHint") != "":
			rv.add_child(UIKit.wrap_label(UIKit.s(enh, "sureHint"), 13, UIKit.COL_JADE if sure else UIKit.COL_TEXT, "craft.enhance.sure"))
		var mult := UIKit.arr(enh, "multPct")
		var base := UIKit.i(enh, "basePct")
		rv.add_child(UIKit.wrap_label(
			"失败：%s%s%s" % [
				"不掉星" if drop == 0 else (("掉 %d★（不低于 %d★）" % [drop, floor_star]) if floor_star > 0 else "掉 %d★" % drop),
				("    属性倍率：%d%% ➔ %d%%" % [int(mult[0]), int(mult[1])]) if mult.size() >= 2 else "",
				("    基础成功率 %d%%，幸运符加成后 %d%%" % [base, UIKit.i(enh, "successPct")]) if not sure and UIKit.i(enh, "successPct") > base else "",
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
	var ntc := UIKit.dict(enh, "notice")
	if not ntc.is_empty():
		rv.add_child(UIKit.wrap_label(UIKit.s(ntc, "text"), 12, UIKit.COL_JADE if UIKit.b(ntc, "ok") else UIKit.COL_DANGER))
	var ae_sum := UIKit.s(UIKit.dict(ws, "autoEnhance"), "summary")
	if ae_sum != "":
		rv.add_child(UIKit.wrap_label(ae_sum, 12, UIKit.COL_GOLD))

	var sp := Control.new()
	sp.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_child(sp)

	var ae := UIKit.dict(ws, "autoEnhance")
	var once_blocked := UIKit.s(enh, "blocked")
	var auto_blocked := UIKit.s(ae, "blocked")
	var running := UIKit.b(ae, "running")
	var why := once_blocked if once_blocked != "" else auto_blocked
	if why != "" and not running:
		rv.add_child(UIKit.wrap_label(why, 13, Color(1.0, 0.72, 0.45), "craft.enhance.blocked"))
	var bot := HBoxContainer.new()
	bot.add_theme_constant_override("separation", 8)
	rv.add_child(bot)
	if running:
		var astop := UIKit.btn("■ 停止自动 (%d次)" % UIKit.i(ae, "attempts"), "craft.auto_stop", "danger", 15, 46.0)
		astop.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		astop.pressed.connect(func() -> void: UIKit.act("auto_enhance_stop"))
		bot.add_child(astop)
		return

	# 连续强化至: up to the item's own cap, 16 for 神器 and 11 for a pet.
	var target := UIKit.i(ae, "targetStar", 1)
	var dec := UIKit.btn("−", "craft.auto_star_dec", "default", 16, 46.0)
	dec.disabled = not has_it or target <= UIKit.i(enh, "star") + 1
	dec.pressed.connect(func() -> void: UIKit.act("auto_enhance_target", "", target - 1))
	bot.add_child(dec)
	var goal := UIKit.label("强化到 +%d" % target, 14, UIKit.COL_GOLD, "craft.auto_star")
	goal.custom_minimum_size = Vector2(104, 0)
	goal.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	bot.add_child(goal)
	var inc := UIKit.btn("+", "craft.auto_star_inc", "default", 16, 46.0)
	inc.disabled = not has_it or target >= UIKit.i(enh, "starCap")
	inc.pressed.connect(func() -> void: UIKit.act("auto_enhance_target", "", target + 1))
	bot.add_child(inc)
	var astart := UIKit.btn("⚡ 自动强化", "craft.auto_start", "jade", 15, 46.0)
	astart.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	astart.disabled = auto_blocked != ""
	astart.pressed.connect(func() -> void: UIKit.act("auto_enhance_start"))
	bot.add_child(astart)
	var once := UIKit.btn("✨ 强化一次", "craft.enhance_btn", "gold", 15, 46.0)
	once.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	once.disabled = once_blocked != ""
	once.pressed.connect(func() -> void: UIKit.act("workshop_enhance"))
	bot.add_child(once)

## 升级 / 锻造神器: before and after, what it costs and where that comes from.
## The server works the preview out, only while 欧冶子's window is open.
func _build_upgrade(body: Control, ws: Dictionary, snap: Dictionary, forge: bool) -> void:
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)
	split.add_child(_selector(snap))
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
			info.add_child(_source_row(sources[k], "craft.source.upgrade.%d" % k))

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

func _build_inlay(body: VBoxContainer, ws: Dictionary, snap: Dictionary) -> void:
	var tools := UIKit.dict(ws, "tools")
	var inl := UIKit.dict(ws, "inlay")
	var owned_only := UIKit.b(tools, "ownedOnly")
	var page := _split(body, snap)
	var bar := HBoxContainer.new()
	bar.add_theme_constant_override("separation", 8)
	page.add_child(bar)
	var filter := UIKit.btn("✓ 仅看我有宝石的" if owned_only else "仅看我有宝石的", "craft.inlay.owned_only", "active" if owned_only else "default", 13, 40.0)
	filter.pressed.connect(func() -> void: UIKit.act("workshop_owned_gems"))
	bar.add_child(filter)
	var source := _source_row(UIKit.dict(tools, "inlaySource"), "craft.source.inlay")
	source.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bar.add_child(source)

	var rv_sc := ScrollContainer.new()
	rv_sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	page.add_child(rv_sc)
	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 6)
	rv_sc.add_child(rv)
	rv.add_child(UIKit.wrap_label(UIKit.s(inl, "itemLine", "请先从左边选一件可镶嵌的装备或坐骑"), 14, UIKit.COL_GOLD, "craft.inlay.item"))
	var imsg := UIKit.s(inl, "message")
	if imsg != "":
		rv.add_child(UIKit.wrap_label(imsg, 12, UIKit.COL_DANGER if UIKit.b(inl, "isError") else UIKit.COL_JADE))
	var shown := 0
	for r in UIKit.arr(inl, "rows"):
		var gems := UIKit.i(r, "gemsOwned")
		if owned_only and gems <= 0 and UIKit.i(r, "stacks") <= 0:
			continue
		shown += 1
		var sw := UIKit.i(r, "statWire")
		var hb := HBoxContainer.new()
		hb.add_theme_constant_override("separation", 8)
		hb.add_child(UIKit.wrap_label(
			"%s +%d（%d 层，下层 +%d）  %s %d/%d" % [
				UIKit.s(r, "label"), UIKit.i(r, "totalBonus"), UIKit.i(r, "stacks"), UIKit.i(r, "nextBonus"),
				UIKit.s(r, "gem"), gems, UIKit.i(r, "nextCost"),
			],
			12,
			UIKit.COL_TEXT
		))
		var can := UIKit.b(r, "canInlay")
		var ib := UIKit.btn("镶嵌" if can else ("宝石不足" if gems < UIKit.i(r, "nextCost") else "不可用"), "craft.inlay.%d" % sw, "gold", 12, 40.0)
		ib.disabled = not can
		ib.pressed.connect(func() -> void: UIKit.act("inlay_exec", "", sw))
		hb.add_child(ib)
		rv.add_child(hb)
	if owned_only and shown == 0:
		rv.add_child(UIKit.wrap_label("背包暂无对应属性宝石，可点「去获取」刷日常和宝箱", 13, UIKit.COL_MUTED, "craft.inlay.none"))

func _build_refine(body: VBoxContainer, ws: Dictionary, snap: Dictionary) -> void:
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)
	split.add_child(_selector(snap))

	var ref_d := UIKit.dict(ws, "refine")
	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 6)
	split.add_child(rv)

	var iname := UIKit.s(ref_d, "itemName")
	rv.add_child(UIKit.label(("词条洗练：%s" % iname) if iname != "" else "请先放入可洗练的装备", 14, UIKit.COL_GOLD))
	if UIKit.s(ref_d, "costLine") != "":
		rv.add_child(UIKit.label(UIKit.s(ref_d, "costLine"), 12, UIKit.COL_MUTED, "craft.refine.cost"))
		rv.add_child(_source_row(UIKit.dict(UIKit.dict(ws, "tools"), "refineSource"), "craft.source.refine"))
	if UIKit.s(ref_d, "pityLine") != "":
		rv.add_child(UIKit.wrap_label(UIKit.s(ref_d, "pityLine"), 12, UIKit.COL_JADE, "craft.refine.pity"))
	var why := UIKit.s(ref_d, "blocked")
	if UIKit.s(ref_d, "message") not in ["", why]:
		rv.add_child(UIKit.label(UIKit.s(ref_d, "message"), 12, UIKit.COL_JADE))

	for r_v in UIKit.arr(ref_d, "rows"):
		var r: Dictionary = r_v
		var ridx := UIKit.i(r, "idx")
		var hb := HBoxContainer.new()
		hb.add_theme_constant_override("separation", 8)
		var cand := UIKit.s(r, "candidate")
		var cur_col := Color(UIKit.s(r, "currentColor", "#ffffff"))
		var rl := UIKit.wrap_label(UIKit.s(r, "current"), 13, cur_col, "craft.refine.line.%d" % ridx)
		rl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		hb.add_child(rl)
		if cand != "":
			var cand_col := Color(UIKit.s(r, "candidateColor", "#ffffff"))
			var cl := UIKit.wrap_label("➔ %s" % cand, 13, cand_col, "craft.refine.candidate.%d" % ridx)
			cl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hb.add_child(cl)
		if UIKit.b(r, "lockable"):
			var tmask := UIKit.i(r, "toggledMask")
			var lkb := UIKit.btn("🔒 已锁" if UIKit.b(r, "locked") else "🔓 锁定", "craft.refine_lock.%d" % ridx, "default", 11, 40.0)
			lkb.pressed.connect(func() -> void: UIKit.act("refine_locks", "", tmask))
			hb.add_child(lkb)
		rv.add_child(hb)

	var sp := Control.new()
	sp.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_child(sp)

	if why != "":
		rv.add_child(UIKit.wrap_label(why, 13, Color(1.0, 0.72, 0.45), "craft.refine.blocked"))
	var bot := HBoxContainer.new()
	bot.alignment = BoxContainer.ALIGNMENT_END
	bot.add_theme_constant_override("separation", 8)
	rv.add_child(bot)
	if UIKit.b(ref_d, "choiceEnabled"):
		var d_b := UIKit.btn("放弃新词条", "craft.refine_discard", "default", 12, 42.0)
		d_b.pressed.connect(func() -> void: UIKit.act("refine_discard"))
		var k_b := UIKit.btn("保留新词条", "craft.refine_keep", "gold", 12, 42.0)
		k_b.pressed.connect(func() -> void: UIKit.act("refine_keep"))
		bot.add_child(d_b)
		bot.add_child(k_b)
	else:
		var lmask := UIKit.i(ref_d, "lockMask", 0)
		var roll_b := UIKit.btn("🔮 洗练词条", "craft.refine_roll", "gold", 13, 42.0)
		roll_b.disabled = not UIKit.b(ref_d, "rollEnabled")
		roll_b.pressed.connect(func() -> void: UIKit.act("refine_roll", "", lmask))
		bot.add_child(roll_b)

func _build_recycle(body: VBoxContainer, recycle: Dictionary) -> void:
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
