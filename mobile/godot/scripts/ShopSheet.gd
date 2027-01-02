class_name ShopSheet
extends RefCounted

var bag_pages := PageKit.BagPages.new()

## NPC 商铺 & 藏珍阁 sheet: buy grid, sell/partial-sell, and repair services.

var tab: String = "buy"
## The bag slot whose 出售数量 row is open, and the number typed into it.
var part_slot: int = -1
var part_text: String = ""

func open() -> void:
	bag_pages.current = 0
	tab = "buy"
	part_slot = -1

func build(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable, on_open_sheet: Callable) -> void:
	UIKit.clear_children(host)
	var shop := UIKit.dict(snap, "shop")
	var hero := UIKit.dict(snap, "hero")
	# 藏珍阁 only sells.
	var full_shop := UIKit.s(shop, "kind") == "Normal"
	if not full_shop:
		tab = "buy"
	var sh := UIKit.make_sheet(
		"sheet.shop",
		UIKit.s(shop, "npcName", "商铺"),
		[
			{"id": "buy", "label": "购买商品"},
			{"id": "sell", "label": "出售/修理"},
		] if full_shop else [],
		tab,
		func(tid: String) -> void:
			tab = tid
			rerender.call(),
		func() -> void:
			UIKit.act("shop_close")
			on_close.call()
	)
	host.add_child(sh["root"])
	var hr: HBoxContainer = sh["header_right"]
	hr.add_child(UIKit.label("长按看属性   钱:%d" % UIKit.i(hero, "gold"), 12, UIKit.COL_GOLD))
	if full_shop:
		var bag_b := UIKit.btn("背包", "shop.open_bag", "default", 14, 40.0)
		bag_b.pressed.connect(func() -> void: on_open_sheet.call("bag"))
		hr.add_child(bag_b)

	if tab == "buy":
		var sc := PageKit.scroll()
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
					UIKit.s(it, "name"), UIKit.i(it, "price"), UIKit.s(it, "currency", "钱"),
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
		_services(sh["body"], snap, rerender)

func _services(body: VBoxContainer, snap: Dictionary, rerender: Callable) -> void:
	var bag_items := UIKit.arr(UIKit.dict(snap, "bag"), "items")
	var worn_damaged: Array = UIKit.arr(snap, "equip").filter(
		func(eq: Dictionary) -> bool: return HintCard.is_damaged(UIKit.dict(eq, "item"))
	)
	var all_r := HBoxContainer.new()
	all_r.add_theme_constant_override("separation", 10)
	body.add_child(all_r)
	var damaged := not worn_damaged.is_empty() or bag_items.any(HintCard.is_damaged)
	var rep_all := UIKit.btn("全部修理" if damaged else "全部修理（没有要修理的）", "shop.repair_all", "jade", 14, 42.0)
	rep_all.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rep_all.disabled = not damaged
	rep_all.pressed.connect(func() -> void: UIKit.act("shop_repair_all"))
	all_r.add_child(rep_all)

	var parts := PageKit.list("", 8)
	body.add_child(parts[0])
	var lv: VBoxContainer = parts[1]
	for eq_v in worn_damaged:
		var eq: Dictionary = eq_v
		var it := UIKit.dict(eq, "item")
		var sidx := UIKit.i(eq, "slotIdx")
		var wr := _goods_row(it, "身上 %s · 耐久 %d/%d" % [HintCard.item_title(it), UIKit.i(it, "wear"), UIKit.i(it, "wearMax")])
		wr.add_child(_row_btn("修理", "shop.repair_worn.%d" % sidx, "default", func() -> void: UIKit.act("shop_service_item", "repair", sidx, 1)))
		lv.add_child(wr)
	for it_v in bag_pages.rows(lv, bag_items, rerender):
		var it: Dictionary = it_v
		var sl := UIKit.i(it, "slot")
		var stack := UIKit.i(it, "qty", 1)
		var hb := _goods_row(it, "%s ×%d (每个卖 %d 两)" % [HintCard.item_title(it), stack, UIKit.i(it, "sellPrice")])
		if HintCard.is_damaged(it):
			hb.add_child(_row_btn("修理", "shop.repair_bag.%d" % sl, "default", func() -> void: UIKit.act("shop_service_item", "repair", sl, 0)))
		if stack > 1:
			hb.add_child(_row_btn("出售部分", "shop.sell_part.%d" % sl, "default", func() -> void:
				part_slot = -1 if part_slot == sl else sl
				part_text = ""
				rerender.call()
			))
		hb.add_child(_row_btn("全部出售" if stack > 1 else "出售", "shop.sell.%d" % sl, "gold", func() -> void: UIKit.act("shop_sell", "", sl, 0)))
		lv.add_child(hb)
		if stack > 1 and part_slot == sl:
			lv.add_child(_sell_part_row(sl, stack, rerender))

static func _row_btn(text: String, hud_id: String, style: String, on_tap: Callable) -> Button:
	var b := UIKit.btn(text, hud_id, style, 14, 42.0)
	b.custom_minimum_size = Vector2(72, 42)
	b.pressed.connect(on_tap)
	return b

static func _goods_row(it: Dictionary, text: String) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.add_child(UIKit.async_icon(UIKit.s(it, "icon"), UIKit.s(it, "name"), Vector2(32, 32), UIKit.i(it, "light")))
	var lb := UIKit.label(text, 14, HintCard.title_color(UIKit.arr(it, "hint")))
	HintCard.attach_item(lb, it)
	lb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(lb)
	return row

func _sell_part_row(slot: int, stack: int, rerender: Callable) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	var qty_in := UIKit.line_edit(part_text, "出售多少个？（共%d个）" % stack, "shop.sell_part_input", false, 42.0)
	qty_in.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
	qty_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(qty_in)
	var ok := _row_btn("出售", "shop.sell_part_ok", "gold", func() -> void:
		UIKit.act("shop_sell", "", slot, mini(part_text.to_int(), stack))
		part_slot = -1
		rerender.call()
	)
	ok.disabled = part_text.to_int() <= 0
	qty_in.text_changed.connect(func(v: String) -> void:
		part_text = v
		ok.disabled = v.to_int() <= 0
	)
	row.add_child(ok)
	return row
