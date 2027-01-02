class_name VendingSheet
extends RefCounted

var bag_pages := PageKit.BagPages.new()

## 摆摊市集: the player's own stall, another player's stall and the message
## board of either. Price, quantity and the purchase itself are asked by the
## desktop's questions (`UtilitySheets.build_prompt`).

const AD_CHARS := 16
const WORD_BYTES := 28

var tab: String = ""
var ad_text: String = ""
var word_text: String = ""

## Set by SecondarySheets: open the chat page on 私聊 with a name.
var whisper: Callable = Callable()

func build(host: Control, snap: Dictionary, on_open_sheet: Callable, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var vd := UIKit.dict(snap, "vending")
	var has_buyer := UIKit.has_dict(vd, "buyer")
	var buyer := UIKit.dict(vd, "buyer")
	var words := UIKit.dict(vd, "words")
	var on_sale := UIKit.b(vd, "onSale")

	if tab == "":
		tab = "buyer" if has_buyer else "seller"
	elif has_buyer and tab == "seller" and not on_sale and UIKit.arr(vd, "saleItems").is_empty():
		tab = "buyer"
	if ad_text == "":
		ad_text = UIKit.s(vd, "saleAd", "奇珍异宝欢迎选购")

	var seller_id := UIKit.s(buyer, "sellerId")
	if seller_id == "":
		seller_id = UIKit.s(words, "sellerId", UIKit.s(vd, "selfSellerId"))

	var tabs_arr: Array = [{"id": "seller", "label": "我的摊位 (营业中)" if on_sale else "我的摊位"}]
	if has_buyer:
		tabs_arr.append({"id": "buyer", "label": "%s的摊位" % UIKit.s(buyer, "sellerName")})
	tabs_arr.append({"id": "words", "label": "摊位留言板"})

	var sh := UIKit.make_sheet(
		"sheet.vending",
		"长安百货 · 摆摊市集",
		tabs_arr,
		tab,
		func(tid: String) -> void:
			if tid == "words":
				UIKit.act("vending_words_open", seller_id)
			tab = tid
			rerender.call(),
		func() -> void:
			UIKit.act("vending_close")
			tab = ""
			on_close.call()
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]
	match tab:
		"seller":
			_build_seller(body, snap, vd, on_sale, rerender)
		"buyer":
			_build_buyer(body, buyer)
		"words":
			_build_words(body, snap, words, seller_id, on_open_sheet)

func _build_seller(body: Control, snap: Dictionary, vd: Dictionary, on_sale: bool, rerender: Callable) -> void:
	var split := PageKit.row(12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)

	var bag := PageKit.list("bag")
	(bag[0] as Control).custom_minimum_size = Vector2(340, 0)
	(bag[0] as Control).size_flags_horizontal = Control.SIZE_FILL
	split.add_child(bag[0])
	(bag[1] as Control).add_child(UIKit.label("收摊后才能上架" if on_sale else "背包（点一下上架，长按看属性）", 12, UIKit.COL_GOLD))
	var goods := UIKit.arr(UIKit.dict(snap, "bag"), "items").filter(
		func(it: Dictionary) -> bool: return not UIKit.b(it, "bound")
	)
	for it_v in bag_pages.rows(bag[1], goods, rerender):
		var it: Dictionary = it_v
		var sl := UIKit.i(it, "slot")
		var vb := PageKit.item_button(it, "%s ×%d  上架 ▸" % [HintCard.item_title(it), UIKit.i(it, "qty", 1)], "vending.bag.%d" % sl)
		vb.disabled = on_sale
		vb.pressed.connect(func() -> void: UIKit.act("vending_stage_bag", "", sl))
		(bag[1] as Control).add_child(vb)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 6)
	split.add_child(rv)

	var top := PageKit.row()
	var ad_in := UIKit.line_edit(ad_text, "摊位招牌…", "vending.ad_input", false, PageKit.ROW_H)
	ad_in.max_length = AD_CHARS
	ad_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ad_in.text_changed.connect(func(v: String) -> void: ad_text = v)
	var ad_set := UIKit.btn("设招牌", "vending.ad_set", "default", 12, PageKit.ROW_H)
	ad_set.pressed.connect(func() -> void: UIKit.act("vending_set_ad", ad_in.text if is_instance_valid(ad_in) else ad_text))
	top.add_child(ad_in)
	top.add_child(ad_set)
	rv.add_child(top)

	var sale := PageKit.list("sale")
	rv.add_child(sale[0])
	for it_v in UIKit.arr(vd, "saleItems"):
		var it: Dictionary = it_v
		var sl := UIKit.i(it, "slot")
		var row := PageKit.row()
		var price := UIKit.i(it, "salePrice")
		var lbl := UIKit.label(
			"%s ×%d · %s" % [HintCard.item_title(it), UIKit.i(it, "qty", 1), ("单价 %d 两" % price) if price > 0 else "还没定价"],
			12, UIKit.COL_TEXT if price > 0 else UIKit.COL_DANGER, "vending.sale.%d" % sl
		)
		lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		HintCard.attach_item(lbl, it)
		row.add_child(lbl)
		if not on_sale:
			var pr := UIKit.btn("改价" if price > 0 else "定价", "vending.set_price.%d" % sl, "jade", 12, PageKit.ROW_H)
			pr.pressed.connect(func() -> void: UIKit.act("vending_set_price", "", sl))
			row.add_child(pr)
			var un := UIKit.btn("下架", "vending.unstage.%d" % sl, "default", 12, PageKit.ROW_H)
			un.pressed.connect(func() -> void: UIKit.act("vending_unstage", "", sl))
			row.add_child(un)
		(sale[1] as Control).add_child(row)

	var tog := UIKit.btn("收摊歇业" if on_sale else "开始摆摊营业", "vending.toggle", "danger" if on_sale else "gold", 13, PageKit.ROW_H)
	tog.pressed.connect(func() -> void: UIKit.act("vending_toggle"))
	rv.add_child(tog)

func _build_buyer(body: Control, buyer: Dictionary) -> void:
	if UIKit.s(buyer, "ad") != "":
		body.add_child(UIKit.wrap_label("招牌：%s" % UIKit.s(buyer, "ad"), 13, UIKit.COL_GOLD, "vending.buyer.ad"))
	body.add_child(UIKit.label("点商品选数量购买，长按看属性", 12, UIKit.COL_GOLD))
	if UIKit.s(buyer, "notice") != "":
		body.add_child(UIKit.wrap_label(UIKit.s(buyer, "notice"), 12, UIKit.COL_JADE, "vending.buyer.notice"))
	var parts := PageKit.list("buyer", 6)
	body.add_child(parts[0])
	var seller_id := UIKit.s(buyer, "sellerId")
	for l_v in UIKit.arr(buyer, "listings"):
		var l: Dictionary = l_v
		var sl := UIKit.i(l, "slot")
		var it := UIKit.dict(l, "item")
		var bb := PageKit.item_button(
			it, "%s ×%d · 单价 %d 两  [购买]" % [HintCard.item_title(it), UIKit.i(it, "qty", 1), UIKit.i(l, "price")], "vending.buy.%d" % sl
		)
		bb.pressed.connect(func() -> void: UIKit.act("vending_buy", seller_id, sl))
		(parts[1] as Control).add_child(bb)

func _build_words(body: Control, snap: Dictionary, words: Dictionary, seller_id: String, on_open_sheet: Callable) -> void:
	var self_name := UIKit.s(UIKit.dict(snap, "hero"), "name")
	var mine := UIKit.b(words, "mine")
	var in_r := PageKit.row()
	body.add_child(in_r)
	var win := UIKit.line_edit(word_text, "留言（最多 14 个字）…", "vending.word_input", false, PageKit.ROW_H)
	win.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	PageKit.limit(win, func(v: String) -> String: return PageKit.cut(v, WORD_BYTES), func(v: String) -> void: word_text = v)
	in_r.add_child(win)
	var post := UIKit.btn("发布留言", "vending.word_post", "gold", 12, PageKit.ROW_H)
	post.pressed.connect(func() -> void:
		var text := (win.text if is_instance_valid(win) else word_text).strip_edges()
		if text == "":
			return
		UIKit.act("vending_word_post", "%s:%s" % [seller_id, text])
		word_text = ""
		if is_instance_valid(win):
			win.text = ""
	)
	in_r.add_child(post)

	var parts := PageKit.list("words")
	body.add_child(parts[0])
	for w_v in UIKit.arr(words, "rows"):
		var w: Dictionary = w_v
		var widx := UIKit.i(w, "idx")
		var author := UIKit.s(w, "author")
		var row := PageKit.row()
		var lbl := UIKit.wrap_label("[%s] %s" % [author, UIKit.s(w, "word")], 12, UIKit.COL_TEXT, "vending.word.%d" % widx)
		lbl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(lbl)
		if author != "" and author != self_name:
			var chat := UIKit.btn("私聊", "vending.word_chat.%d" % widx, "default", 12, 38.0)
			chat.pressed.connect(func() -> void: whisper.call(author, on_open_sheet))
			row.add_child(chat)
		if mine:
			var del := UIKit.btn("删", "vending.word_del.%d" % widx, "danger", 12, 38.0)
			del.pressed.connect(func() -> void: UIKit.act("vending_word_del", seller_id, widx))
			row.add_child(del)
		(parts[1] as Control).add_child(row)
	if not mine:
		body.add_child(UIKit.label("只有摊主能删留言", 12, UIKit.COL_MUTED))
