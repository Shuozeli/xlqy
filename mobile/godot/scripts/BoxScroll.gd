class_name BoxScroll
extends RefCounted

## 坐骑炼神符, 驯兽卷轴 and the like work on the one thing in the box of
## 生活技能. The phone shows that box only in 工坊 and empties it on leaving, so
## 使用 in the bag asks what the scroll is for, puts that into the box, uses the
## scroll and takes the thing back. The server decides as it does for the desktop.

const GEAR := [0, 8]
const NO_PET := [0, 7]
const MOUNT := 7
const PET := 8

## Item → the first and last kind (`equipSlot`) its script takes, then the only
## names it changes, if it names them.
const SCROLLS := {
	"坐骑炼神符": [MOUNT, MOUNT],
	"70级坐骑升级符": [MOUNT, MOUNT, "锦簇", "青黛", "御天"],
	"驯兽卷轴": [PET, PET],
	"炼兽卷轴": [PET, PET],
	"神兽卷轴": [PET, PET],
	"宠物经验丹": [PET, PET],
	"五行驯化符": [PET, PET],
	"五行升华符": [PET, PET],
	"雪刃虎卷轴": [PET, PET, "冥光狼", "噬炎鸟"],
	"冬之幻灵提升符": [PET, PET, "冬之幻灵"],
	"启娴幻灵提升符": [PET, PET, "启娴幻灵"],
	"幻月兔提升卷轴": [PET, PET, "幻月兔"],
	"红斗篷提升符": [PET, PET, "红斗篷"],
	"高乐提升符": [PET, PET, "高乐"],
	"五行炼化符": NO_PET,
	"属性增强卷轴": NO_PET,
	"认主符": GEAR,
	"五行金之符": GEAR,
	"五行木之符": GEAR,
	"五行水之符": GEAR,
	"五行火之符": GEAR,
	"五行土之符": GEAR,
	"五行随机符": GEAR,
	"五行反转符": GEAR,
	"五行归元符": GEAR,
	"极品卷轴": GEAR,
	"元素攻击卷轴": GEAR,
	"元素防御卷轴": GEAR,
	"能力提高卷轴": GEAR,
	"回复卷轴": GEAR,
	"摄取卷轴": GEAR,
}

## The longest wait for one answer; a slow line needs seconds.
const WAIT_MS := 10_000
## The server says nothing when a scroll is not taken, beside its own message.
const ANSWER_MS := 3_000
## 符 is prepared for 4 s first, and a step of the hero ends that.
const PREPARED_MS := 9_000

var _slot := -1
var _name := ""
var _said := ""
var _busy := false

static func is_scroll(item: Dictionary) -> bool:
	return SCROLLS.has(UIKit.s(item, "name"))

static func in_box(snap: Dictionary) -> Array:
	return UIKit.arr(UIKit.dict(snap, "craft"), "slots")

static func suits(scroll: String, item: Dictionary) -> bool:
	var rule: Array = SCROLLS.get(scroll, [])
	var kind := UIKit.i(item, "equipSlot", -1)
	if rule.is_empty() or not UIKit.b(item, "equippable") or kind < int(rule[0]) or kind > int(rule[1]):
		return false
	return rule.size() == 2 or UIKit.s(item, "name") in rule.slice(2)

func ask(item: Dictionary) -> void:
	_slot = UIKit.i(item, "slot")
	_name = UIKit.s(item, "name")
	_said = ""

func drop() -> void:
	if not _busy:
		_slot = -1

## Whether the question is open while bag slot `slot` is selected. The last
## scroll leaves no selection (-1), and its answer is still to be read.
func asks(slot: int) -> bool:
	return _slot >= 0 and (_busy or _slot == slot or (slot < 0 and _said != ""))

func build(rv: VBoxContainer, snap: Dictionary, rerender: Callable) -> void:
	var left := _left(snap)
	rv.add_child(UIKit.wrap_label("「%s」×%d 用在哪一件上？" % [_name, left], 15, UIKit.COL_GOLD, "bag.scroll.title"))
	var sc := ScrollContainer.new()
	sc.set_meta("scroll_key", "scroll %s" % _name)
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	rv.add_child(sc)
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	list.add_theme_constant_override("separation", 5)
	sc.add_child(list)
	for thing in in_box(snap):
		_offer(list, thing, "[技能格] ", Callable(), "bag.scroll.box.%d" % UIKit.i(thing, "slot"), left, rerender)
	for eq in UIKit.arr(snap, "equip"):
		if UIKit.has_dict(eq, "item"):
			var worn := "[%s] " % UIKit.s(eq, "label")
			var at := UIKit.i(eq, "slotIdx")
			var put := func() -> void: UIKit.act("craft_stage_equip", "", at)
			_offer(list, UIKit.dict(eq, "item"), worn, put, "bag.scroll.worn.%d" % at, left, rerender)
	for thing in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
		var slot := UIKit.i(thing, "slot")
		var put := func() -> void: UIKit.act("craft_add_bag", "", slot)
		_offer(list, thing, "", put, "bag.scroll.item.%d" % slot, left, rerender)
	if list.get_child_count() == 0:
		list.add_child(UIKit.wrap_label("身上和背包里没有它能用的东西", 13, UIKit.COL_MUTED, "bag.scroll.none"))
	if _said != "":
		rv.add_child(UIKit.wrap_label(_said, 13, UIKit.COL_JADE, "bag.scroll.said"))
	var back := UIKit.btn("返回", "bag.scroll.back", "default", 15, 46.0)
	back.disabled = _busy
	back.pressed.connect(func() -> void:
		drop()
		rerender.call()
	)
	rv.add_child(back)

## `put` moves the thing into the box; it is null for a thing already there.
func _offer(list: VBoxContainer, thing: Dictionary, prefix: String, put: Callable, hud_id: String, left: int, rerender: Callable) -> void:
	if not suits(_name, thing):
		return
	var button := HintCard.item_button(thing, prefix + HintCard.item_title(thing), hud_id, "default", 13, 46.0)
	button.disabled = _busy or left == 0
	button.pressed.connect(func() -> void: _use_on(put, UIKit.s(thing, "name"), button.get_tree(), rerender))
	list.add_child(button)

func _use_on(put: Callable, thing: String, tree: SceneTree, rerender: Callable) -> void:
	if _busy:
		return
	_busy = true
	_said = "正在使用，请站着别动……"
	rerender.call()
	_said = await _work(put, thing, tree)
	_busy = false
	rerender.call()

func _work(put: Callable, thing: String, tree: SceneTree) -> String:
	var hero := _hero()
	var here := func() -> Array: return in_box(UIKit.lazy_snap)
	# The script wants exactly one thing in the box.
	if put.is_valid() and not here.call().is_empty():
		UIKit.act("craft_return_all")
		await _until(tree, hero, func() -> bool: return here.call().is_empty())
		if not here.call().is_empty():
			return "技能格里还有别的东西，请先取回"
	if put.is_valid():
		put.call()
		await _until(tree, hero, func() -> bool: return not here.call().is_empty())
	var box: Array = here.call()
	if _hero() != hero or box.size() != 1 or UIKit.s(box[0], "name") != thing:
		return "没有放进技能格，请再试一次"
	var before := _left(UIKit.lazy_snap)
	var scroll := _scroll_slot(UIKit.lazy_snap)
	if scroll < 0:
		return "「%s」没有了" % _name
	UIKit.act("use_bag", "", scroll)
	var answer_ms := PREPARED_MS if "符" in _name else ANSWER_MS
	await _until(tree, hero, func() -> bool: return _left(UIKit.lazy_snap) != before, answer_ms)
	var used := _left(UIKit.lazy_snap) < before
	# On the same line behind the scroll, so a late answer changes nothing.
	UIKit.act("craft_return_all")
	await _until(tree, hero, func() -> bool: return here.call().is_empty())
	if not here.call().is_empty():
		return "「%s」还在技能格里，背包有空位后点取回" % thing
	return "用好了" if used else "没有用掉"

func _until(tree: SceneTree, hero: String, met: Callable, most_ms: int = WAIT_MS) -> void:
	var end := Time.get_ticks_msec() + most_ms
	while not met.call() and _hero() == hero and Time.get_ticks_msec() < end:
		await tree.create_timer(0.05).timeout

func _hero() -> String:
	return UIKit.s(UIKit.dict(UIKit.lazy_snap, "hero"), "name")

## The chosen stack, or another one once that is used up.
func _scroll_slot(snap: Dictionary) -> int:
	var found := -1
	for item in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
		if UIKit.s(item, "name") == _name and (found < 0 or UIKit.i(item, "slot") == _slot):
			found = UIKit.i(item, "slot")
	return found

func _left(snap: Dictionary) -> int:
	var sum := 0
	for item in UIKit.arr(UIKit.dict(snap, "bag"), "items"):
		if UIKit.s(item, "name") == _name:
			sum += UIKit.i(item, "qty")
	return sum

## What a broken line or a full bag left in the box, with the way to take it back.
static func box_row(snap: Dictionary) -> Control:
	var names: Array = in_box(snap).map(func(item: Dictionary) -> String: return HintCard.item_title(item))
	if names.is_empty():
		return null
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	var text := UIKit.wrap_label("生活技能格里有：%s" % "、".join(names), 13, UIKit.COL_GOLD, "bag.box")
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(text)
	var back := UIKit.btn("取回", "bag.box.return", "jade", 14, 40.0)
	back.pressed.connect(func() -> void: UIKit.act("craft_return_all"))
	row.add_child(back)
	return row
