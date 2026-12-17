class_name SlotPick
extends RefCounted

## An item in the hand. The first tap picks it up, the next one puts it down:
## an empty slot takes it, the same goods join, anything else changes places.
## Containers are "bag", "store" and "quick", as the `move_item` verb has them.

var from: String = ""
var slot: int = -1
var title: String = ""

func holding() -> bool:
	return slot >= 0

func drop() -> void:
	from = ""
	slot = -1
	title = ""

func take(container: String, at: int, item: Dictionary) -> void:
	from = container
	slot = at
	title = HintCard.item_title(item)

func is_at(container: String, at: int) -> bool:
	return from == container and slot == at

## Puts the item down; on its own slot it only lets go.
func put(container: String, at: int) -> void:
	if not is_at(container, at):
		UIKit.act("move_item", "%s>%s" % [from, container], slot, at)
	drop()

## One tap on a slot: `item` is empty for an empty slot.
func tap(container: String, at: int, item: Dictionary) -> void:
	if holding():
		put(container, at)
	elif not item.is_empty():
		take(container, at, item)

## Lets go when the item left its slot meanwhile (used up, moved, sold).
func check(items: Array) -> void:
	if holding() and by_slot(items).get(slot, {}).is_empty():
		drop()

static func by_slot(items: Array) -> Dictionary:
	var found := {}
	for it in items:
		if typeof(it) == TYPE_DICTIONARY:
			found[UIKit.i(it, "slot", -1)] = it
	return found

func help() -> Label:
	var text := "正在移动「%s」：点目标格子放下。空格放入，同类合并，其他交换。" % title
	return UIKit.wrap_label(text, 13, UIKit.COL_GOLD, "pick.help")
