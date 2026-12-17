class_name CraftMakePage
extends RefCounted

## 工坊 → 制造: the 21 operations of 生活技能. Left the operations, in the
## middle the recipes or the bag, right the box, its result and 开始.

## Bag and worn items are the middle list for operations without a recipe.
var show_bag: bool = false
var quantity: int = 1
var _scrolls: Dictionary = {}

const OP_DECOMPOSE := 10
const OP_PURIFY := 11
const OP_INLAY := 12
const OP_REVIVE := 16
const OP_TAME := 17
const OP_REPAIR := 18
const OP_IDENTIFY := 19
const PET_SLOT_KIND := 8
const GEAR_KIND_MAX := 6

func open() -> void:
	show_bag = false
	quantity = 1
	_scrolls = {}

## Keeps a list where the finger left it: the page is built anew each time the
## box or the bag changes.
func _scroll_list(parent: Control, key: String, width: float) -> VBoxContainer:
	var sc := ScrollContainer.new()
	sc.custom_minimum_size = Vector2(width, 0)
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	parent.add_child(sc)
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	list.add_theme_constant_override("separation", 5)
	sc.add_child(list)
	var bar := sc.get_v_scroll_bar()
	var wanted := int(_scrolls.get(key, 0))
	if wanted > 0:
		bar.changed.connect(func() -> void: sc.set_deferred("scroll_vertical", wanted), CONNECT_ONE_SHOT)
	bar.value_changed.connect(func(at: float) -> void: _scrolls[key] = int(at))
	return list

## One item as a wide button: icon, name with +N and what tells stacks apart.
func _item_button(item: Dictionary, prefix: String, hud_id: String) -> Button:
	var text := "%s%s" % [prefix, HintCard.item_title(item)]
	if UIKit.i(item, "qty", 1) > 1:
		text += " ×%d" % UIKit.i(item, "qty", 1)
	if UIKit.b(item, "unidentified"):
		text += "（未鉴定）"
	return HintCard.item_button(item, text, hud_id, "default", 13, 42.0)

## Whether an item is what operation `op` is for. It only orders the list: the
## server decides, and every item can be put in.
func _suits(op: int, item: Dictionary) -> bool:
	var kind := UIKit.i(item, "equipSlot", -1)
	match op:
		OP_DECOMPOSE:
			return kind >= 0 and kind <= GEAR_KIND_MAX
		OP_PURIFY:
			return UIKit.s(item, "category") == "material"
		OP_REVIVE, OP_TAME:
			return kind == PET_SLOT_KIND
		OP_REPAIR:
			return HintCard.is_damaged(item)
		OP_IDENTIFY:
			return UIKit.b(item, "unidentified")
	return true

func _fill_items(list: VBoxContainer, op: int, snap: Dictionary) -> void:
	list.add_child(UIKit.wrap_label("点一下放进右边的格子，长按看说明", 12, UIKit.COL_GOLD))
	var rows: Array = []
	for it_v in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
		var slot := UIKit.i(it_v, "slot")
		rows.append({
			"item": it_v, "prefix": "", "hud_id": "craft.put.%d" % slot,
			"put": func() -> void: UIKit.act("craft_add_bag", "", slot),
		})
	for eq_v in UIKit.arr(snap, "equip"):
		if UIKit.has_dict(eq_v, "item"):
			var slot := UIKit.i(eq_v, "slotIdx")
			rows.append({
				"item": UIKit.dict(eq_v, "item"), "prefix": "[%s] " % UIKit.s(eq_v, "label"), "hud_id": "craft.put_worn.%d" % slot,
				"put": func() -> void: UIKit.act("craft_stage_equip", "", slot),
			})
	if rows.is_empty():
		list.add_child(UIKit.wrap_label("背包里没有东西", 13, UIKit.COL_MUTED))
	for suited in [true, false]:
		for row in rows:
			if _suits(op, row["item"]) != suited:
				continue
			var button := _item_button(row["item"], row["prefix"], row["hud_id"])
			button.pressed.connect(row["put"])
			list.add_child(button)

func _fill_recipes(list: VBoxContainer, craft: Dictionary) -> void:
	var recipes := UIKit.arr(craft, "recipes")
	var selected := UIKit.i(craft, "selectedRecipe")
	if recipes.is_empty():
		list.add_child(UIKit.wrap_label("这一类还没有能做的配方：先学会对应的生活技能，或提高技能等级。", 12, UIKit.COL_MUTED))
	for recipe in recipes:
		var idx := UIKit.i(recipe, "idx")
		var skill := UIKit.s(recipe, "reqSkill")
		var button := UIKit.btn(
			UIKit.s(recipe, "outName") + (" (%s Lv.%d)" % [skill, UIKit.i(recipe, "reqLevel")] if skill != "" else ""),
			"craft.recipe.%d" % idx, "active" if selected == idx else "default", 12, 42.0
		)
		button.alignment = HORIZONTAL_ALIGNMENT_LEFT
		button.clip_text = true
		UIKit.attach_btn_icon(button, UIKit.s(recipe, "outIcon"), Vector2(24, 24), 36)
		button.pressed.connect(func() -> void:
			quantity = 1
			UIKit.act("craft_recipe", "", idx)
		)
		list.add_child(button)

func _quantity_row(craft: Dictionary, rerender: Callable) -> Control:
	var most := maxi(1, UIKit.i(craft, "maxPieces"))
	quantity = clampi(quantity, 1, most)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	var step := func(text: String, hud_id: String, next: int) -> void:
		var button := UIKit.btn(text, hud_id, "default", 14, 44.0)
		button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		button.disabled = clampi(next, 1, most) == quantity
		button.pressed.connect(func() -> void:
			quantity = clampi(next, 1, most)
			rerender.call()
		)
		row.add_child(button)
	step.call("−10", "craft.qty.minus10", quantity - 10)
	step.call("−", "craft.qty.minus", quantity - 1)
	var shown := UIKit.label("做 %d 份" % quantity, 14, UIKit.COL_GOLD, "craft.qty")
	shown.custom_minimum_size = Vector2(84, 0)
	shown.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	row.add_child(shown)
	step.call("+", "craft.qty.plus", quantity + 1)
	step.call("+10", "craft.qty.plus10", quantity + 10)
	step.call("最多 %d" % most, "craft.qty.max", most)
	return row

## `on_inlay` shows the 镶嵌 tab, where that operation's gem list is.
func build(body: VBoxContainer, snap: Dictionary, on_inlay: Callable, rerender: Callable) -> void:
	var craft := UIKit.dict(snap, "craft")
	var op := UIKit.i(craft, "selectedOp")
	var needs_recipe := UIKit.b(craft, "needsRecipe")
	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", 10)
	cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(cols)

	var ops := _scroll_list(cols, "ops", 170)
	for op_item in UIKit.arr(craft, "operations"):
		var act_id := UIKit.i(op_item, "action")
		var ob := UIKit.btn(UIKit.s(op_item, "label"), "craft.op.%d" % act_id, "gold" if op == act_id else "default", 12, 42.0)
		ob.pressed.connect(func() -> void:
			quantity = 1
			show_bag = false
			_scrolls.erase("list")
			UIKit.act("craft_op", "", act_id)
		)
		ops.add_child(ob)

	var middle := VBoxContainer.new()
	middle.custom_minimum_size = Vector2(380, 0)
	middle.size_flags_vertical = Control.SIZE_EXPAND_FILL
	middle.add_theme_constant_override("separation", 6)
	cols.add_child(middle)
	if needs_recipe:
		var views := HBoxContainer.new()
		views.add_theme_constant_override("separation", 6)
		middle.add_child(views)
		for bag_view in [false, true]:
			var vb := UIKit.btn(
				"自己放材料" if bag_view else "配方",
				"craft.view.bag" if bag_view else "craft.view.recipes",
				"active" if show_bag == bag_view else "default", 13, 40.0
			)
			vb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			vb.pressed.connect(func() -> void:
				show_bag = bag_view
				_scrolls.erase("list")
				rerender.call()
			)
			views.add_child(vb)
	var list := _scroll_list(middle, "list", 380)
	if needs_recipe and not show_bag:
		_fill_recipes(list, craft)
	else:
		_fill_items(list, op, snap)

	var right := VBoxContainer.new()
	right.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right.size_flags_vertical = Control.SIZE_EXPAND_FILL
	right.add_theme_constant_override("separation", 6)
	cols.add_child(right)
	_fill_box(right, craft, needs_recipe)

	if UIKit.b(craft, "repeats") and UIKit.i(craft, "maxPieces") > 0:
		right.add_child(_quantity_row(craft, rerender))
	else:
		quantity = 1
	var blocked := UIKit.s(craft, "blocked")
	if blocked != "":
		right.add_child(UIKit.wrap_label(blocked, 13, Color(1.0, 0.72, 0.45), "craft.blocked"))
	var start := UIKit.btn(_start_text(craft, op), "craft.start", "gold", 15, 46.0)
	start.disabled = blocked != ""
	start.pressed.connect(func() -> void:
		UIKit.act("craft_start", "", quantity)
		if op == OP_INLAY:
			on_inlay.call()
	)
	right.add_child(start)

func _start_text(craft: Dictionary, op: int) -> String:
	if UIKit.b(craft, "running"):
		var left := UIKit.i(craft, "remaining")
		return "进行中，还有 %d 份" % left if left > 1 else "进行中"
	for op_item in UIKit.arr(craft, "operations"):
		if UIKit.i(op_item, "action") == op:
			return "开始%s" % UIKit.s(op_item, "label")
	return "开始"

func _fill_box(right: VBoxContainer, craft: Dictionary, needs_recipe: bool) -> void:
	if needs_recipe:
		var selected := UIKit.i(craft, "selectedRecipe")
		for recipe in UIKit.arr(craft, "recipes"):
			if UIKit.i(recipe, "idx") != selected:
				continue
			right.add_child(UIKit.label("%s ×%d 要的材料" % [UIKit.s(recipe, "outName"), maxi(1, UIKit.i(recipe, "outQty"))], 13, UIKit.COL_GOLD))
			for req in UIKit.arr(recipe, "reqs"):
				var row := HBoxContainer.new()
				row.add_theme_constant_override("separation", 6)
				row.add_child(UIKit.async_icon(UIKit.s(req, "icon"), UIKit.s(req, "name"), Vector2(22, 22)))
				row.add_child(UIKit.label(
					"%s：有 %d，每份 %d" % [UIKit.s(req, "name"), UIKit.i(req, "owned"), UIKit.i(req, "req")],
					12, UIKit.COL_JADE if UIKit.b(req, "ok") else UIKit.COL_DANGER
				))
				right.add_child(row)
	var slots := UIKit.arr(craft, "slots")
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 8)
	right.add_child(head)
	var title := UIKit.wrap_label(
		"格子里（%d/%d），点一下取回" % [slots.size(), UIKit.i(craft, "capacity")], 13, UIKit.COL_GOLD, "craft.box"
	)
	head.add_child(title)
	var all := UIKit.btn("全部取回", "craft.return_all", "default", 13, 40.0)
	all.disabled = slots.is_empty()
	all.pressed.connect(func() -> void: UIKit.act("craft_return_all"))
	head.add_child(all)
	var box := _scroll_list(right, "box", 0)
	if slots.is_empty():
		box.add_child(UIKit.wrap_label(
			"空的。开始时会自动放入材料；想用哪一叠，先点「自己放材料」放进来。" if needs_recipe else "空的。从左边点要用的东西放进来。",
			12, UIKit.COL_MUTED
		))
	var grid := GridContainer.new()
	grid.columns = 2
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_theme_constant_override("h_separation", 6)
	grid.add_theme_constant_override("v_separation", 5)
	box.add_child(grid)
	for item in slots:
		var slot := UIKit.i(item, "slot")
		var button := _item_button(item, "✕ ", "craft.unstage.%d" % slot)
		button.pressed.connect(func() -> void: UIKit.act("craft_remove", "", slot))
		grid.add_child(button)
	var result := UIKit.dict(craft, "result")
	if not result.is_empty():
		right.add_child(UIKit.wrap_label(UIKit.s(result, "text"), 13, UIKit.COL_JADE if UIKit.b(result, "ok") else UIKit.COL_DANGER, "craft.result"))
