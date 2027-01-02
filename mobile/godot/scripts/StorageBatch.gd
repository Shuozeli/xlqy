class_name StorageBatch
extends RefCounted

## Keep global slots and the original decimal guard even after the sheet refreshes.
const LIMIT := 40
var side := ""
var chosen := {}
var reviewing := false

class Page:
	var index := 0
	var query := ""

	func reset() -> void:
		index = 0
		query = ""

	func matches(items: Array) -> Array:
		return items.filter(func(it: Dictionary) -> bool:
			return UIKit.s(it, "name").containsn(query)
		)

	func rows(items: Array, capacity: int, moving: bool) -> Array:
		var size := PageKit.BAG_PAGE_SIZE
		var filtered := not moving and not query.is_empty()
		var found := matches(items) if filtered else items
		var count := found.size() if filtered else capacity
		index = clampi(index, 0, maxi(0, ceili(float(count) / size) - 1))
		var start := index * size
		if filtered:
			return found.slice(start, start + size)
		if moving:
			var by_slot := SlotPick.by_slot(items)
			return range(start, mini(start + size, capacity)).map(func(n: int) -> Dictionary: return by_slot.get(n, {}))
		return items.filter(func(it: Dictionary) -> bool:
			var slot := UIKit.i(it, "slot")
			return slot >= start and slot < start + size
		)

	func picker(host: Control, key: String, items: Array, capacity: int, moving: bool, rerender: Callable) -> void:
		var row := HBoxContainer.new()
		host.add_child(row)
		if not moving:
			var search := UIKit.line_edit(query, "搜索物品", "storage.search." + key, false, 40.0)
			search.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			var apply := func(value: String) -> void:
				query = value.strip_edges()
				index = 0
				rerender.call()
			search.text_submitted.connect(apply)
			row.add_child(search)
			var go := UIKit.btn("搜索", "storage.find." + key, "default", 13, 40.0)
			go.pressed.connect(func() -> void: apply.call(search.text))
			row.add_child(go)
		var count := capacity if moving or query.is_empty() else matches(items).size()
		var pages := maxi(1, ceili(float(count) / PageKit.BAG_PAGE_SIZE))
		index = clampi(index, 0, pages - 1)
		var jump := OptionButton.new()
		jump.custom_minimum_size.y = 40.0
		for n in range(pages):
			jump.add_item(("背包" if key == "bag" else "仓库") + " %d/%d" % [n + 1, pages])
		jump.select(index)
		jump.item_selected.connect(func(n: int) -> void:
			index = n
			rerender.call()
		)
		row.add_child(jump)

func reset(value: String) -> void:
	side = value
	chosen.clear()
	reviewing = false

func all_picked(items: Array) -> bool:
	return not items.is_empty() and items.all(func(it: Dictionary) -> bool: return chosen.has(UIKit.i(it, "slot")))

func toggle(items: Array) -> void:
	reviewing = false
	var remove := all_picked(items)
	for it in items:
		var slot := UIKit.i(it, "slot")
		var guard := UIKit.s(it, "guard")
		if remove:
			chosen.erase(slot)
		elif chosen.size() < LIMIT and not chosen.has(slot) and guard != "" and guard != "0":
			chosen[slot] = guard

func changed(items: Array) -> bool:
	var current := SlotPick.by_slot(items)
	for key in chosen:
		if not current.has(key) or UIKit.s(current[key], "guard") != chosen[key]:
			return true
	return false

func payload() -> String:
	var rows := PackedStringArray()
	for slot in chosen:
		rows.append("%d:%s" % [slot, chosen[slot]])
	return ",".join(rows)

func controls(host: Control, items: Array, visible: Array, free_slots: int, rerender: Callable) -> void:
	var bar := HBoxContainer.new()
	host.add_child(bar)
	if side == "":
		for key in ["bag", "store"]:
			var start := UIKit.btn("批量存入" if key == "bag" else "批量取出", "storage.batch." + key, "jade", 14, 40.0)
			start.pressed.connect(func() -> void:
				reset(key)
				rerender.call()
			)
			bar.add_child(start)
		bar.add_child(UIKit.label("点物品直接存取，长按看属性", 12, UIKit.COL_MUTED))
		return
	var cancel := UIKit.btn("取消", "storage.batch.cancel", "default", 14, 40.0)
	cancel.pressed.connect(func() -> void:
		reset("")
		rerender.call()
	)
	bar.add_child(cancel)
	var page := UIKit.btn("取消本页" if all_picked(visible) else "全选本页", "storage.batch.page", "default", 14, 40.0)
	var extra := visible.filter(func(it: Dictionary) -> bool: return not chosen.has(UIKit.i(it, "slot")))
	var overflow := chosen.size() + extra.size() > LIMIT
	page.disabled = visible.is_empty() or overflow
	page.pressed.connect(func() -> void:
		toggle(visible)
		rerender.call()
	)
	bar.add_child(page)
	var clear := UIKit.btn("清空", "storage.batch.clear", "default", 14, 40.0)
	clear.pressed.connect(func() -> void:
		reset(side)
		rerender.call()
	)
	bar.add_child(clear)
	var stale := changed(items)
	var status := "已选 %d/40 组 · 目标空格 %d" % [chosen.size(), free_slots]
	if overflow:
		status = "已选 %d/40 组 · 全选超限，请逐个选择" % chosen.size()
	if reviewing:
		status = "确认移动 %d 组？空间不足将整批取消" % chosen.size()
	if stale:
		status = "物品已变化，请清空后重选"
	bar.add_child(UIKit.label(status, 13, UIKit.COL_GOLD))
	var verb := "存入" if side == "bag" else "取出"
	var submit := UIKit.btn(("确认" if reviewing else "") + verb, "storage.batch.submit", "gold", 14, 40.0)
	submit.disabled = stale or chosen.is_empty()
	submit.pressed.connect(func() -> void:
		if reviewing:
			UIKit.act("storage_batch", payload(), 1 if side == "bag" else 0)
			reset("")
		else:
			reviewing = true
		rerender.call()
	)
	bar.add_child(submit)
