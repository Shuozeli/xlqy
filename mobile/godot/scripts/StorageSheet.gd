class_name StorageSheet
extends RefCounted

var batch := StorageBatch.new()
var bag_page := StorageBatch.Page.new()
var store_page := StorageBatch.Page.new()

## 珍藏钱庄 · 仓库 sheet: bag <-> storage transfer, slot-pick move mode, and gold deposit/withdraw.

var gold_amt: String = "100"
## 选格移动: taps pick up and put down instead of storing and taking out.
var moving: bool = false
var pick := SlotPick.new()

func open() -> void:
	bag_page = StorageBatch.Page.new()
	store_page = StorageBatch.Page.new()
	batch = StorageBatch.new()
	moving = false
	pick.drop()

static func _fit_item_button(btn: Button) -> void:
	btn.clip_text = true
	btn.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS

## One side of the warehouse window. Normally a tap stores an item or takes it
## out; in 选格移动 every slot shows and taps pick up and put down.
func _cells(grid: GridContainer, side: String, items: Array, capacity: int, rerender: Callable) -> void:
	var in_bag := side == "bag"
	var page := bag_page if in_bag else store_page
	var first := page.index * PageKit.BAG_PAGE_SIZE
	var shown := page.rows(items, capacity, moving)
	for n in range(shown.size()):
		var it: Dictionary = shown[n]
		var sl := UIKit.i(it, "slot", first + n)
		var text := "空"
		if not it.is_empty():
			text = "%s\n×%d" % [HintCard.item_title(it), UIKit.i(it, "qty", 1)]
			if batch.side == side:
				text = ("✓ " if batch.chosen.has(sl) else "○ ") + text
			elif not moving and batch.side == "":
				text += " (存入)" if in_bag else " (取出)"
		var look := "default" if in_bag or it.is_empty() else "jade"
		if pick.is_at(side, sl) or (batch.side == side and batch.chosen.has(sl)):
			look = "active"
		var cell := UIKit.btn(text, ("storage.bag.%d" if in_bag else "storage.slot.%d") % sl, look, 13, 56.0)
		UIKit.attach_slot_icon(cell, UIKit.s(it, "icon"), Vector2(26, 26), UIKit.i(it, "light"))
		cell.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cell.disabled = (it.is_empty() and not pick.holding()) or (batch.side != "" and batch.side != side)
		cell.pressed.connect(func() -> void:
			if batch.side == side:
				batch.toggle([it])
				rerender.call()
			elif moving:
				pick.tap(side, sl, it)
				rerender.call()
			else:
				UIKit.act("to_storage" if in_bag else "from_storage", "", sl)
		)
		_fit_item_button(cell)
		HintCard.attach_item(cell, it)
		grid.add_child(cell)

func build(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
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
	pick.check(st_items if pick.from == "store" else bag_items)
	var mv_b := UIKit.btn("选格移动：%s" % ("开" if moving else "关"), "storage.move_toggle", "active" if moving else "default", 14, 40.0)
	mv_b.pressed.connect(func() -> void:
		moving = not moving
		batch.reset("")
		bag_page.reset()
		store_page.reset()
		pick.drop()
		rerender.call()
	)
	(sh["header_right"] as HBoxContainer).add_child(mv_b)
	(sh["header_right"] as HBoxContainer).add_child(UIKit.label("背包 %d/%d  仓库 %d/%d   身上:%d  庄内:%d" % [
		bag_items.size(), UIKit.i(UIKit.dict(snap, "bag"), "capacity"),
		st_items.size(), UIKit.i(st, "capacity", 2000),
		UIKit.i(hero, "gold"), UIKit.i(st, "storeGold"),
	], 12, UIKit.COL_GOLD))

	var bag_cap := UIKit.i(UIKit.dict(snap, "bag"), "capacity", 1000)
	var store_cap := UIKit.i(st, "capacity", 2000)
	if not moving:
		var putting := batch.side == "bag"
		var source := bag_items if putting else st_items
		var page := bag_page if putting else store_page
		var visible := page.rows(source, bag_cap if putting else store_cap, false)
		var free := store_cap - st_items.size() if putting else bag_cap - bag_items.size()
		batch.controls(sh["body"], source, visible, free, rerender)

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(split)

	var left := VBoxContainer.new()
	left.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	split.add_child(left)
	bag_page.picker(left, "bag", bag_items, bag_cap, moving, rerender)
	var bag_sc := PageKit.scroll("storage.bag.%d" % bag_page.index)
	left.add_child(bag_sc)
	var bag_g := GridContainer.new()
	bag_g.columns = 3
	bag_g.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bag_g.add_theme_constant_override("h_separation", 6)
	bag_g.add_theme_constant_override("v_separation", 6)
	bag_sc.add_child(bag_g)
	_cells(bag_g, "bag", bag_items, UIKit.i(UIKit.dict(snap, "bag"), "capacity"), rerender)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 8)
	split.add_child(rv)

	store_page.picker(rv, "store", st_items, store_cap, moving, rerender)
	var st_sc := PageKit.scroll("storage.store.%d" % store_page.index)
	rv.add_child(st_sc)
	var st_g := GridContainer.new()
	st_g.columns = 3
	st_g.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	st_g.add_theme_constant_override("h_separation", 8)
	st_g.add_theme_constant_override("v_separation", 8)
	st_sc.add_child(st_g)
	_cells(st_g, "store", st_items, UIKit.i(st, "capacity", 2000), rerender)
	if moving:
		rv.add_child(pick.help() if pick.holding() else UIKit.wrap_label("先点要移动的物品，再点目标格子。", 13, UIKit.COL_GOLD, "pick.help"))

	if batch.side != "":
		return
	var gr := HBoxContainer.new()
	gr.add_theme_constant_override("separation", 8)
	var gin := UIKit.line_edit(gold_amt, "钱数", "storage.gold_input", false, 44.0)
	gin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	gin.text_changed.connect(func(v: String) -> void: gold_amt = v)
	var dep := UIKit.btn("存银", "storage.deposit_gold", "default", 14, 44.0)
	dep.pressed.connect(func() -> void:
		var amt := (gin.text if is_instance_valid(gin) else gold_amt).to_int()
		UIKit.act("storage_gold", "", 1, amt)
	)
	var wit := UIKit.btn("取银", "storage.withdraw_gold", "gold", 14, 44.0)
	wit.pressed.connect(func() -> void:
		var amt := (gin.text if is_instance_valid(gin) else gold_amt).to_int()
		UIKit.act("storage_gold", "", -1, amt)
	)
	gr.add_child(gin)
	gr.add_child(dep)
	gr.add_child(wit)
	rv.add_child(gr)
