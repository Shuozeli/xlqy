class_name TradePage
extends RefCounted

var bag_pages := PageKit.BagPages.new()

## 当面交易. Leaving the page cancels the trade, as closing the desktop's window
## does (`Main.set_active_sheet`); only the chat page may stand in front of it.

var gold_text: String = ""

## Set by SecondarySheets: open the chat page on 私聊 with a name.
var whisper: Callable = Callable()

func build(body: Control, snap: Dictionary, on_open_sheet: Callable, rerender: Callable) -> void:
	var trade := UIKit.dict(UIKit.dict(snap, "social"), "trade")
	var partner := UIKit.s(trade, "partner")
	var mine_locked := UIKit.b(trade, "mineLocked")
	var theirs_locked := UIKit.b(trade, "theirsLocked")

	var top := PageKit.row(8)
	body.add_child(top)
	var tl := UIKit.label("正在与「%s」当面交易" % partner, 14, UIKit.COL_GOLD)
	tl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	top.add_child(tl)
	var say := UIKit.btn("私聊对方", "trade.chat", "default", 12, PageKit.ROW_H)
	say.pressed.connect(func() -> void: whisper.call(partner, on_open_sheet))
	top.add_child(say)
	var gin := UIKit.line_edit(gold_text, "钱数", "trade.gold_input", false, PageKit.ROW_H)
	gin.custom_minimum_size = Vector2(120, PageKit.ROW_H)
	gin.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
	PageKit.limit(gin, func(v: String) -> String: return PageKit.digits(v, 9), func(v: String) -> void: gold_text = v)
	top.add_child(gin)
	var gset := UIKit.btn("放钱", "trade.gold_set", "default", 12, PageKit.ROW_H)
	gset.disabled = mine_locked
	gset.pressed.connect(func() -> void:
		# An empty box changes nothing, as on the desktop.
		if gold_text == "":
			gin.grab_focus()
		else:
			UIKit.act("trade_gold", "", gold_text.to_int())
	)
	top.add_child(gset)

	var cols := PageKit.row(10)
	cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(cols)

	var bag := PageKit.list("bag")
	cols.add_child(bag[0])
	(bag[1] as Control).add_child(UIKit.label("背包（点一下放上，长按看属性）", 12, UIKit.COL_GOLD))
	for it_v in bag_pages.rows(bag[1], UIKit.arr(UIKit.dict(snap, "bag"), "items"), rerender):
		var it: Dictionary = it_v
		var sl := UIKit.i(it, "slot")
		var bound := UIKit.b(it, "bound")
		var tb := PageKit.item_button(
			it, "%s ×%d%s" % [HintCard.item_title(it), UIKit.i(it, "qty", 1), "  已绑定" if bound else ""], "trade.add_bag.%d" % sl
		)
		tb.disabled = mine_locked or bound
		tb.pressed.connect(func() -> void: UIKit.act("trade_add", "", sl, -1))
		(bag[1] as Control).add_child(tb)

	var mine := PageKit.list("mine")
	cols.add_child(mine[0])
	(mine[1] as Control).add_child(UIKit.label("我方：%d 两 %s" % [UIKit.i(trade, "mineGold"), "🔒" if mine_locked else ""], 13, UIKit.COL_TEXT))
	var offered := UIKit.arr(trade, "mineItems")
	if not offered.is_empty():
		(mine[1] as Control).add_child(UIKit.label("先解除锁定才能取回" if mine_locked else "点一下取回背包", 12, UIKit.COL_GOLD))
	for k in range(offered.size()):
		var it: Dictionary = offered[k]
		var sl := UIKit.i(it, "slot")
		var mb := PageKit.item_button(it, "%s ×%d  取回" % [HintCard.item_title(it), UIKit.i(it, "qty", 1)], "trade.mine.%d" % k)
		mb.disabled = mine_locked
		mb.pressed.connect(func() -> void: UIKit.act("trade_remove", "", sl))
		(mine[1] as Control).add_child(mb)

	var theirs := PageKit.list("theirs")
	cols.add_child(theirs[0])
	(theirs[1] as Control).add_child(UIKit.label("对方：%d 两 %s" % [UIKit.i(trade, "theirsGold"), "🔒" if theirs_locked else ""], 13, UIKit.COL_TEXT))
	var given := UIKit.arr(trade, "theirsItems")
	for k in range(given.size()):
		(theirs[1] as Control).add_child(_their_item(given[k], "trade.theirs.%d" % k))

	var bot := PageKit.row(8)
	bot.alignment = BoxContainer.ALIGNMENT_END
	body.add_child(bot)
	var note := UIKit.label(
		"关掉这一页就会取消交易。%s" % ("" if mine_locked and theirs_locked else "双方都锁定后才能成交。"),
		12, UIKit.COL_MUTED, "trade.note"
	)
	note.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bot.add_child(note)
	var cancel := UIKit.btn("取消交易", "trade.cancel", "danger", 12, PageKit.ROW_H)
	cancel.pressed.connect(func() -> void: UIKit.act("trade_cancel"))
	bot.add_child(cancel)
	var lock := UIKit.btn("解除锁定" if mine_locked else "锁定物品", "trade.lock", "default", 12, PageKit.ROW_H)
	lock.pressed.connect(func() -> void: UIKit.act("trade_unlock" if mine_locked else "trade_lock"))
	bot.add_child(lock)
	var ok := UIKit.btn("确认成交", "trade.confirm", "gold", 13, PageKit.ROW_H)
	ok.disabled = not (mine_locked and theirs_locked)
	ok.pressed.connect(func() -> void: UIKit.act("trade_confirm"))
	bot.add_child(ok)

## One item of the partner: icon, name with +N in its class colour; hold it for
## details.
static func _their_item(item: Dictionary, hud_id: String) -> Control:
	var hb := PageKit.row()
	hb.add_child(UIKit.async_icon(UIKit.s(item, "icon"), UIKit.s(item, "name"), Vector2(30, 30), UIKit.i(item, "light")))
	var lbl := UIKit.label("%s ×%d" % [HintCard.item_title(item), UIKit.i(item, "qty", 1)], 13, HintCard.title_color(UIKit.arr(item, "hint")), hud_id)
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	HintCard.attach_item(lbl, item)
	hb.add_child(lbl)
	return hb
