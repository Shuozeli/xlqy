class_name BagSheet
extends RefCounted

## 背包 & 装备 sheet: worn gear around the hero/details pane, bag grid, quick items,
## slot-pick move mode, box-scroll picker, compare card, and batch use.

const PAGE_SIZE := PageKit.BAG_PAGE_SIZE
var page: int = 0
var query: String = ""
var cat: String = "all"
var sel_from: String = "bag"
var sel_slot: int = -1
## The item being moved to another slot.
var pick := SlotPick.new()
var box_scroll := BoxScroll.new()
## The bag slot whose 批量使用 row is open, and the number typed into it.
var batch_slot: int = -1
var batch_text: String = ""

func open() -> void:
	page = 0
	query = ""
	cat = "all"
	sel_from = "bag"
	sel_slot = -1
	pick.drop()
	box_scroll.drop()

## Icon on top, name under it, count or enhancement in the corner.
static func _item_cell(item: Dictionary, title: String, corner: String, hud_id: String, picked: bool) -> Button:
	var icon := UIKit.s(item, "icon")
	var cell := UIKit.btn(title, hud_id, "active" if picked else "default", 10, 76.0)
	cell.custom_minimum_size = Vector2(76, 76)
	cell.clip_text = true
	for st in ["normal", "hover", "pressed", "focus", "disabled"]:
		var sb := cell.get_theme_stylebox(st)
		if sb is StyleBoxFlat:
			var dup := (sb as StyleBoxFlat).duplicate() as StyleBoxFlat
			dup.content_margin_left = 2
			dup.content_margin_right = 2
			dup.content_margin_top = 46 if icon != "" else 4
			dup.content_margin_bottom = 4
			cell.add_theme_stylebox_override(st, dup)
	if icon != "":
		var ic := UIKit.async_icon(icon, "", Vector2(40, 40))
		ic.anchor_left = 0.5
		ic.anchor_right = 0.5
		ic.offset_left = -20
		ic.offset_right = 20
		ic.offset_top = 5
		ic.offset_bottom = 45
		cell.add_child(ic)
	SlotLight.put(cell, UIKit.i(item, "light"))
	if corner != "":
		var mark := UIKit.label(corner, 10, UIKit.COL_GOLD)
		mark.anchor_left = 1.0
		mark.anchor_right = 1.0
		mark.grow_horizontal = Control.GROW_DIRECTION_BEGIN
		mark.offset_right = -4
		mark.offset_top = 1
		mark.add_theme_color_override("font_outline_color", Color.BLACK)
		mark.add_theme_constant_override("outline_size", 4)
		mark.mouse_filter = Control.MOUSE_FILTER_IGNORE
		cell.add_child(mark)
	return cell

## The hero between the worn items, while no item is picked.
static func _hero_card(into: VBoxContainer, snap: Dictionary) -> void:
	var hero := UIKit.dict(snap, "hero")
	var ch := UIKit.dict(snap, "character")
	var who := UIKit.label(UIKit.s(hero, "name"), 16, UIKit.COL_GOLD, "bag.hero")
	who.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	into.add_child(who)
	var about := UIKit.label(
		"%d级 · %s" % [UIKit.i(hero, "level", 1), UIKit.s(hero, "prof", "散修")], 13, UIKit.COL_TEXT
	)
	about.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	into.add_child(about)
	if UIKit.s(hero, "portraitUri") != "":
		var head := TextureRect.new()
		head.custom_minimum_size = Vector2(96, 112)
		head.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		head.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		head.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		head.mouse_filter = Control.MOUSE_FILTER_IGNORE
		UIKit.load_texture(head, UIKit.s(hero, "portraitUri"), func(_tex: Texture2D) -> void: pass)
		into.add_child(head)
	into.add_child(CharacterSheet.stat_grid(UIKit.arr(ch, "combat"), "bag.combat"))
	var room := Control.new()
	room.size_flags_vertical = Control.SIZE_EXPAND_FILL
	into.add_child(room)
	var tip := UIKit.label("点物品看详情", 12, UIKit.COL_MUTED)
	tip.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	into.add_child(tip)

## The five quick items under the bag: a tap picks one up, or puts the held
## item there.
func _quick_row(quick: Array, rerender: Callable) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	row.add_child(UIKit.label("药栏", 13, UIKit.COL_GOLD))
	for n in range(quick.size()):
		var it := {}
		if typeof(quick[n]) == TYPE_DICTIONARY:
			it = quick[n]
		var text := "%d 空" % (n + 1)
		if not it.is_empty():
			text = "%s×%d" % [UIKit.s(it, "name").substr(0, 3), UIKit.i(it, "qty", 1)]
		var qb := UIKit.btn(text, "bag.quick.%d" % n, "active" if pick.is_at("quick", n) else "default", 13, 42.0)
		qb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		qb.clip_text = true
		qb.disabled = it.is_empty() and not pick.holding()
		qb.pressed.connect(func() -> void:
			pick.tap("quick", n, it)
			rerender.call()
		)
		row.add_child(qb)
	return row

## Takes the place of the item details while an item is in the hand.
func _pick_panel(into: VBoxContainer, rerender: Callable) -> void:
	into.add_child(pick.help())
	var room := Control.new()
	room.size_flags_vertical = Control.SIZE_EXPAND_FILL
	into.add_child(room)
	if pick.from == "quick":
		var slot := pick.slot
		var off_b := UIKit.btn("取下，放回背包", "bag.unbind_quick.%d" % slot, "gold", 15, 48.0)
		off_b.pressed.connect(func() -> void:
			UIKit.act("unbind_quick_item", "", slot)
			pick.drop()
			rerender.call()
		)
		into.add_child(off_b)
	else:
		# 坐骑商人, 月老 and others look into this box while they talk.
		var from_slot := pick.slot
		var box_b := UIKit.btn("放进生活技能格", "bag.move_box", "gold", 15, 48.0)
		box_b.pressed.connect(func() -> void:
			UIKit.act("craft_add_bag", "", from_slot)
			pick.drop()
			rerender.call()
		)
		into.add_child(box_b)
	var cancel_b := UIKit.btn("不移动了", "bag.move_cancel", "default", 15, 48.0)
	cancel_b.pressed.connect(func() -> void:
		pick.drop()
		rerender.call()
	)
	into.add_child(cancel_b)

func _move_and_sell_row(it: Dictionary, shop_kind: String, rerender: Callable) -> HBoxContainer:
	var slot := UIKit.i(it, "slot")
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	var move_b := UIKit.btn("移动…", "bag.move_btn", "default", 13, 38.0)
	move_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	move_b.pressed.connect(func() -> void:
		pick.take("bag", slot, it)
		rerender.call()
	)
	row.add_child(move_b)
	var selling := shop_kind == "Normal"
	var sell_text := "全部出售" if UIKit.i(it, "qty", 1) > 1 else "出售"
	var sell_b := UIKit.btn(sell_text if selling else "出售（先打开商店）", "bag.sell_btn", "default", 13, 38.0)
	sell_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sell_b.disabled = not selling
	sell_b.pressed.connect(func() -> void: UIKit.act("sell_bag", "", slot))
	row.add_child(sell_b)
	return row

## 展示: the thing's name goes into the chat line, and whoever reads the line
## can look at the thing.
static func _show_key(place: String, height: float, leave: Callable) -> Button:
	var key := UIKit.btn("展示", "bag.show", "default", 13, height)
	key.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	key.pressed.connect(func() -> void:
		UIKit.act("chat_show", place)
		leave.call("chat")
	)
	return key

# Physical pages in 全部 and move mode. Filtering compacts only the visible list.
# Slot numbers are never relative to the current page.
func _page_items(items: Array, capacity: int, moving: bool) -> Dictionary:
	var physical := moving or (cat == "all" and query.is_empty())
	var matches: Array = []
	if not moving:
		for item: Dictionary in items:
			if (cat == "all" or UIKit.s(item, "category") == cat) and (query.is_empty() or UIKit.s(item, "name").containsn(query)):
				matches.append(item)
	var count := capacity if physical else matches.size()
	var pages := maxi(1, ceili(float(count) / PAGE_SIZE))
	page = clampi(page, 0, pages - 1)
	var start := page * PAGE_SIZE
	var shown: Array = []
	if moving:
		var by_slot := SlotPick.by_slot(items)
		for slot in range(start, mini(start + PAGE_SIZE, capacity)):
			shown.append(by_slot.get(slot, {"slot": slot}))
	elif physical:
		for item: Dictionary in matches:
			var slot := UIKit.i(item, "slot")
			if slot >= start and slot < start + PAGE_SIZE:
				shown.append(item)
	else:
		shown = matches.slice(start, start + PAGE_SIZE)
	return {"items": shown, "pages": pages}

func _pager(pages: int, rerender: Callable) -> HBoxContainer:
	var bar := HBoxContainer.new()
	if not pick.holding():
		var search := UIKit.line_edit(query, "搜索物品", "bag.search", false, 40.0)
		search.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var apply := func(text: String) -> void:
			query = text.strip_edges()
			page = 0
			sel_slot = -1
			rerender.call()
		search.text_submitted.connect(apply)
		var go := UIKit.btn("搜索", "bag.search.go", "default", 13, 40.0)
		go.pressed.connect(func() -> void: apply.call(search.text))
		bar.add_child(search)
		bar.add_child(go)
	var prev := UIKit.btn("‹", "bag.prev", "default", 18, 40.0)
	var next := UIKit.btn("›", "bag.next", "default", 18, 40.0)
	var jump := OptionButton.new()
	for n in range(pages):
		jump.add_item("%d/%d" % [n + 1, pages])
	jump.select(page)
	var choose := func(n: int) -> void:
		page = n
		sel_slot = -1
		rerender.call()
	jump.item_selected.connect(choose)
	prev.disabled = page == 0
	next.disabled = page + 1 >= pages
	prev.pressed.connect(func() -> void: choose.call(page - 1))
	next.pressed.connect(func() -> void: choose.call(page + 1))
	bar.add_child(prev)
	bar.add_child(jump)
	bar.add_child(next)
	return bar

func build(host: Control, snap: Dictionary, tabs: Array, on_close: Callable, on_open_sheet: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var hero := UIKit.dict(snap, "hero")
	var equip := UIKit.arr(snap, "equip")
	var bag := UIKit.dict(snap, "bag")
	var bag_items := UIKit.arr(bag, "items")
	var locked := UIKit.b(bag, "locked")
	var quick := UIKit.arr(snap, "quickItems")
	pick.check(quick if pick.from == "quick" else bag_items)

	# Opened from a shop to sell: the bag goes back to it, or closes it.
	var in_shop := UIKit.has_dict(snap, "shop")
	var leave := func(sheet_id: String) -> void:
		if in_shop and sheet_id != "shop":
			UIKit.act("shop_close")
		on_open_sheet.call(sheet_id)

	var sh := UIKit.make_sheet(
		"sheet.bag",
		"角色",
		tabs,
		"go.bag",
		func(tid: String) -> void: leave.call(tid.trim_prefix("go.")),
		(func() -> void: leave.call("shop")) if in_shop else on_close
	)
	host.add_child(sh["root"])
	var hr: HBoxContainer = sh["header_right"]
	if in_shop:
		var back_b := UIKit.btn("◀ 返回商店", "bag.back_to_shop", "jade", 14, 40.0)
		back_b.pressed.connect(func() -> void: leave.call("shop"))
		hr.add_child(back_b)
	hr.add_child(UIKit.label("钱 %d" % UIKit.i(hero, "gold"), 13, UIKit.COL_GOLD))
	var result := _page_items(bag_items, UIKit.i(bag, "capacity"), pick.holding())
	var filtered: Array = result["items"]

	# Resolve active selection
	var active_item: Variant = null
	if sel_slot >= 0:
		if sel_from == "bag":
			for it in bag_items:
				if UIKit.i(it, "slot", -1) == sel_slot:
					active_item = it
					break
		else:
			for eq in equip:
				if UIKit.i(eq, "slotIdx", -1) == sel_slot and UIKit.has_dict(eq, "item"):
					active_item = UIKit.dict(eq, "item")
					break
	if active_item == null:
		sel_slot = -1

	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", 12)
	cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(cols)

	# What is worn, around the hero; the picked item takes the hero's place.
	var worn := HBoxContainer.new()
	worn.add_theme_constant_override("separation", 8)
	cols.add_child(worn)
	var sides: Array[VBoxContainer] = [VBoxContainer.new(), VBoxContainer.new()]
	for side in sides:
		side.add_theme_constant_override("separation", 7)
	var rv := VBoxContainer.new()
	rv.custom_minimum_size = Vector2(316, 0)
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 7)
	for part: Control in [sides[0], rv, sides[1]]:
		worn.add_child(part)

	for at in range(equip.size()):
		var eq: Dictionary = equip[at]
		var sidx := UIKit.i(eq, "slotIdx")
		var has_it := UIKit.has_dict(eq, "item")
		var it_d := UIKit.dict(eq, "item")
		var is_sel := (sel_from == "equip" and sel_slot == sidx and has_it)
		var enc := UIKit.i(it_d, "enchant", 0)
		var eb := _item_cell(
			it_d,
			UIKit.s(it_d, "name").substr(0, 4) if has_it else UIKit.s(eq, "label"),
			"+%d" % enc if enc > 0 else "",
			"bag.equip.%d" % sidx,
			is_sel
		)
		eb.size_flags_vertical = Control.SIZE_EXPAND_FILL
		eb.pressed.connect(func() -> void:
			if has_it:
				sel_from = "equip"
				sel_slot = -1 if is_sel else sidx
				rerender.call()
		)
		sides[at * 2 / equip.size()].add_child(eb)

	# Everything in the bag
	var mid_v := VBoxContainer.new()
	mid_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	mid_v.add_theme_constant_override("separation", 8)
	cols.add_child(mid_v)
	mid_v.add_child(_pager(result["pages"], rerender))
	var mid_sc := PageKit.scroll("grid %s %d" % [cat, page])
	mid_v.add_child(mid_sc)

	var bag_grid := GridContainer.new()
	bag_grid.columns = 5
	bag_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bag_grid.add_theme_constant_override("h_separation", 6)
	bag_grid.add_theme_constant_override("v_separation", 6)
	mid_sc.add_child(bag_grid)

	if filtered.is_empty():
		bag_grid.add_child(UIKit.label("这一类没有物品", 13, UIKit.COL_MUTED))
	for it_v in filtered:
		var it: Dictionary = it_v
		var sl := UIKit.i(it, "slot")
		var is_sel := pick.is_at("bag", sl) if pick.holding() else (sel_from == "bag" and sel_slot == sl)
		var qty := UIKit.i(it, "qty", 1)
		var enc := UIKit.i(it, "enchant", 0)
		var ib := _item_cell(
			it,
			UIKit.s(it, "name").substr(0, 4),
			"+%d" % enc if enc > 0 else ("×%d" % qty if qty > 1 else ""),
			"bag.slot.%d" % sl,
			is_sel
		)
		ib.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ib.pressed.connect(func() -> void:
			if pick.holding():
				pick.put("bag", sl)
				rerender.call()
				return
			sel_from = "bag"
			sel_slot = sl
			rerender.call()
		)
		bag_grid.add_child(ib)

	mid_v.add_child(_quick_row(quick, rerender))
	var box_row: Control = null if box_scroll.asks(sel_slot) else BoxScroll.box_row(snap)
	if box_row != null:
		mid_v.add_child(box_row)

	var util_r := HBoxContainer.new()
	util_r.add_theme_constant_override("separation", 8)
	mid_v.add_child(util_r)
	var count_lbl := UIKit.label(
		"背包 %d/%d" % [bag_items.size(), UIKit.i(bag, "capacity")],
		12, UIKit.COL_GOLD, "bag.capacity"
	)
	count_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	util_r.add_child(count_lbl)
	var filt_b := UIKit.btn("滤装", "bag.filter", "default", 14, 44.0)
	filt_b.pressed.connect(func() -> void: leave.call("filter"))
	util_r.add_child(filt_b)
	var rec_b := UIKit.btn("批量回收", "bag.recycle", "default", 14, 44.0)
	rec_b.pressed.connect(func() -> void:
		UIKit.act("bag_recycle_all")
	)
	util_r.add_child(rec_b)
	var sort_b := UIKit.btn("整理", "bag.sort", "default", 14, 44.0)
	sort_b.custom_minimum_size = Vector2(72, 44)
	sort_b.pressed.connect(func() -> void: UIKit.act("sort_bag"))
	util_r.add_child(sort_b)
	var lk_btn := UIKit.btn("解锁" if locked else "加锁", "bag.lock_toggle", "default", 14, 44.0)
	lk_btn.custom_minimum_size = Vector2(72, 44)
	lk_btn.pressed.connect(func() -> void: UIKit.act("toggle_bag_lock"))
	util_r.add_child(lk_btn)

	# What to show, down the right edge
	cols.add_child(UIKit.tab_rail("sheet.bag", [
		{"id": "all", "label": "全部"},
		{"id": "equip", "label": "装备"},
		{"id": "usable", "label": "消耗品"},
		{"id": "material", "label": "材料宝石"},
		{"id": "task", "label": "任务"},
	], cat, func(cid: String) -> void:
		cat = cid
		page = 0
		query = ""
		sel_slot = -1
		rerender.call()
	))

	if pick.holding():
		_pick_panel(rv, rerender)
	elif box_scroll.asks(sel_slot):
		box_scroll.build(rv, snap, rerender)
	elif active_item == null:
		_hero_card(rv, snap)
	else:
		_build_detail(rv, snap, active_item, leave, rerender)

func _build_detail(rv: VBoxContainer, snap: Dictionary, it: Dictionary, leave: Callable, rerender: Callable) -> void:
	var sl := sel_slot
	var disp_name := UIKit.s(it, "petName")
	if disp_name == "":
		disp_name = UIKit.s(it, "name")
	var enc := UIKit.i(it, "enchant", 0)
	var it_head := HBoxContainer.new()
	it_head.add_theme_constant_override("separation", 10)
	it_head.add_child(UIKit.async_icon(UIKit.s(it, "icon"), disp_name, Vector2(44, 44), UIKit.i(it, "light")))
	var title_v := VBoxContainer.new()
	title_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	title_v.add_theme_constant_override("separation", 3)
	var hint := UIKit.arr(it, "hint")
	title_v.add_child(UIKit.label("%s%s" % [disp_name, (" +%d" % enc) if enc > 0 else ""], 16, HintCard.title_color(hint)))
	it_head.add_child(title_v)
	rv.add_child(it_head)

	var desc := PageKit.list("%s %d" % [sel_from, sl], 5)
	rv.add_child(desc[0])
	var dv: VBoxContainer = desc[1]

	# Equipment stat comparison tooltip card (bag equippable vs currently equipped)
	if sel_from == "bag" and UIKit.b(it, "equippable") and UIKit.has_dict(it, "compare"):
		var cmp := UIKit.dict(it, "compare")
		var cmp_card := UIKit.card_panel(Color(0.06, 0.09, 0.12, 0.92), UIKit.COL_GOLD_DIM, 8, 8, 6, "bag.compare_card")
		var cmp_v := VBoxContainer.new()
		cmp_v.add_theme_constant_override("separation", 3)
		var has_eq := UIKit.b(cmp, "hasEquipped")
		var eq_nm := UIKit.s(cmp, "equippedName")
		cmp_v.add_child(UIKit.label(
			("⚖ 对比已穿戴：%s" % eq_nm) if has_eq else "⚖ 当前部位未穿戴 · 穿戴净增",
			12,
			UIKit.COL_GOLD
		))
		var deltas := UIKit.arr(cmp, "deltas")
		if deltas.is_empty():
			cmp_v.add_child(UIKit.label("与当前装备核心属性持平", 12, UIKit.COL_MUTED))
		else:
			for dl_v in deltas:
				var dl: Dictionary = dl_v
				var diff_n := UIKit.i(dl, "diff", 0)
				var arrow := "▲" if diff_n > 0 else "▼"
				var sign_s := ("+%d" % diff_n) if diff_n > 0 else str(diff_n)
				cmp_v.add_child(UIKit.label(
					"%s %s %s" % [UIKit.s(dl, "label"), sign_s, arrow],
					12,
					UIKit.COL_JADE if diff_n > 0 else UIKit.COL_DANGER
				))
		cmp_card.add_child(cmp_v)
		dv.add_child(cmp_card)

	HintCard.add_lines(dv, hint, 12, 1)

	if UIKit.i(it, "petLevel", 0) > 0:
		# Only a pet in the bag takes a name.
		var worn_pet := sel_from == "equip"
		var prb := UIKit.btn("✎ 灵宠改名（先卸下）" if worn_pet else "✎ 灵宠改名…", "bag.pet_rename", "default", 13, 38.0)
		prb.disabled = worn_pet
		prb.pressed.connect(func() -> void: UIKit.act("pet_rename", "", sl))
		rv.add_child(prb)

	if sel_from == "bag" and UIKit.b(it, "usable"):
		var qr := HBoxContainer.new()
		qr.add_theme_constant_override("separation", 6)
		qr.add_child(UIKit.label("放到药栏:", 12, UIKit.COL_GOLD))
		for qs in range(5):
			var qb := UIKit.btn("%d" % (qs + 1), "bag.bind_quick.%d" % qs, "default", 13, 38.0)
			qb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			var cap_qs := qs
			qb.pressed.connect(func() -> void: UIKit.act("bind_quick_item", "", sl, cap_qs))
			qr.add_child(qb)
		rv.add_child(qr)

	if sel_from == "equip":
		var eq_act := HBoxContainer.new()
		eq_act.add_theme_constant_override("separation", 8)
		var ge := UIKit.btn("⚒ 前往强化", "bag.go_enhance", "jade", 15, 48.0)
		ge.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ge.pressed.connect(func() -> void:
			# The gear stays on: 工坊 takes it out only beside 欧冶子.
			leave.call("craft")
		)
		var ueq := UIKit.btn("卸下装备", "bag.unequip", "gold", 15, 48.0)
		ueq.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ueq.pressed.connect(func() -> void: UIKit.act("unequip", "", sl))
		eq_act.add_child(ge)
		eq_act.add_child(_show_key("equip:%d" % sl, 48.0, leave))
		eq_act.add_child(ueq)
		rv.add_child(eq_act)
		return

	rv.add_child(_move_and_sell_row(it, UIKit.s(UIKit.dict(snap, "shop"), "kind"), rerender))

	# Secondary row: the rest of the desktop's item menu. 销毁 asks first.
	var sec_r := HBoxContainer.new()
	sec_r.add_theme_constant_override("separation", 6)
	if UIKit.i(it, "qty", 1) > 1:
		var spb := UIKit.btn("拆分…", "bag.split_btn", "default", 13, 38.0)
		spb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		spb.pressed.connect(func() -> void: UIKit.act("split_bag", "", sl))
		sec_r.add_child(spb)
	if not UIKit.b(it, "bound"):
		var bnb := UIKit.btn("认主…", "bag.bind_btn", "default", 13, 38.0)
		bnb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		bnb.pressed.connect(func() -> void: UIKit.act("bind_item", "", sl))
		sec_r.add_child(bnb)
	sec_r.add_child(_show_key("bag:%d" % sl, 38.0, leave))
	var dsb := UIKit.btn("销毁", "bag.destroy_btn", "danger", 13, 38.0)
	dsb.custom_minimum_size = Vector2(78, 38)
	var destroy_guard := UIKit.s(it, "guard")
	dsb.pressed.connect(func() -> void: UIKit.act("destroy_bag", destroy_guard, sl))
	sec_r.add_child(dsb)
	rv.add_child(sec_r)

	# Large, unmistakable Primary Action Button(s) at bottom thumb zone!
	var is_eq := UIKit.b(it, "equippable")
	var is_us := UIKit.b(it, "usable")
	var stack := UIKit.i(it, "qty", 1)
	var can_batch := is_us and not is_eq and stack > 1 and not BoxScroll.is_scroll(it)
	if can_batch and batch_slot == sl:
		var bt_r := HBoxContainer.new()
		bt_r.add_theme_constant_override("separation", 6)
		var bt_in := UIKit.line_edit(batch_text, "使用多少个？（共%d个）" % stack, "bag.batch_input", false, 44.0)
		bt_in.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
		bt_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		bt_in.text_changed.connect(func(v: String) -> void: batch_text = v)
		var bt_all := UIKit.btn("全部", "bag.batch_all", "default", 14, 44.0)
		bt_all.pressed.connect(func() -> void:
			batch_text = str(stack)
			rerender.call()
		)
		var bt_ok := UIKit.btn("使用", "bag.batch_submit", "gold", 14, 44.0)
		bt_ok.pressed.connect(func() -> void:
			var typed := (bt_in.text if is_instance_valid(bt_in) else batch_text).strip_edges()
			if typed.is_valid_int() and int(typed) > 0:
				UIKit.act("use_bag_many", "", sl, mini(int(typed), stack))
				batch_slot = -1
				batch_text = ""
				rerender.call()
		)
		bt_r.add_child(bt_in)
		bt_r.add_child(bt_all)
		bt_r.add_child(bt_ok)
		rv.add_child(bt_r)
	if is_eq or is_us:
		var pri_r := HBoxContainer.new()
		pri_r.add_theme_constant_override("separation", 8)
		if is_eq:
			var eqb := UIKit.btn("🛡 穿戴装备", "bag.equip_btn", "gold", 17, 50.0)
			eqb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			eqb.pressed.connect(func() -> void: UIKit.act("equip_bag", "", sl))
			pri_r.add_child(eqb)
		if is_us:
			var usb := UIKit.btn("✦ 使用物品", "bag.use_btn", "gold", 17, 50.0)
			usb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			usb.pressed.connect(func() -> void:
				if BoxScroll.is_scroll(it):
					box_scroll.ask(it)
					rerender.call()
				else:
					UIKit.act("use_bag", "", sl)
			)
			pri_r.add_child(usb)
		if can_batch:
			var bub := UIKit.btn("批量使用", "bag.batch_btn", "jade", 15, 50.0)
			bub.pressed.connect(func() -> void:
				batch_slot = -1 if batch_slot == sl else sl
				batch_text = ""
				rerender.call()
			)
			pri_r.add_child(bub)
		rv.add_child(pri_r)
