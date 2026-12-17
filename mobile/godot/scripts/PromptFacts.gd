class_name PromptFacts
extends RefCounted

## What a question's box takes and what a purchase or sale comes to. The numbers
## come with the prompt (`prompt_projection.rs`); without them there are no
## limits here and the shared reducer alone decides.

## The text as the box may hold it.
static func fit(prompt: Dictionary, text: String) -> String:
	var digits := UIKit.i(prompt, "digits")
	if digits > 0:
		return PageKit.digits(text, digits)
	var max_bytes := UIKit.i(prompt, "maxBytes")
	return PageKit.cut(text, max_bytes) if max_bytes > 0 else text

## The grey text of the empty box.
static func placeholder(prompt: Dictionary) -> String:
	var deal := UIKit.dict(prompt, "deal")
	if deal.is_empty():
		return "请输入…"
	var most := UIKit.i(deal, "max", 1)
	return "数量 1–%d" % most if UIKit.b(deal, "stock") else "数量 1–%d，不填算 1" % most

## What the box expects, shown under it.
static func hint(prompt: Dictionary) -> String:
	var max_bytes := UIKit.i(prompt, "maxBytes")
	if max_bytes <= 0:
		return ""
	var low := int(ceil(UIKit.i(prompt, "minBytes") / 2.0))
	var high := int(max_bytes / 2.0)
	return "%d 到 %d 个汉字" % [low, high]

## Why this text can not be sent yet; "" when it can.
static func problem(prompt: Dictionary, text: String) -> String:
	var typed := text.strip_edges()
	if UIKit.i(prompt, "digits") > 0:
		if typed.to_int() <= 0:
			return "请输入大于 0 的数字"
		if prompt.has("money") and typed.to_int() > UIKit.i(prompt, "money"):
			return "身上的银两不够"
		return ""
	if UIKit.i(prompt, "maxBytes") > 0 and PageKit.byte_len(typed) < UIKit.i(prompt, "minBytes"):
		return "字数不够，要 %s" % hint(prompt)
	return ""

## The goods the question is about, "" when it is about something else.
static func goods(prompt: Dictionary) -> String:
	var deal := UIKit.dict(prompt, "deal")
	if deal.is_empty():
		return UIKit.s(prompt, "about")
	return "%s   单价 %d %s" % [UIKit.s(deal, "name"), UIKit.i(deal, "unit"), UIKit.s(deal, "currency")]

## The sum of a purchase or sale; `typed` counts while the quantity is asked.
static func show_total(line: Label, prompt: Dictionary, typed: String) -> void:
	var deal := UIKit.dict(prompt, "deal")
	line.text = ""
	if deal.is_empty():
		if prompt.has("money"):
			line.text = "身上 %d 银两" % UIKit.i(prompt, "money")
		line.visible = line.text != ""
		return
	var asked := maxi(typed.to_int(), 1)
	if UIKit.b(deal, "stock"):
		asked = mini(asked, UIKit.i(deal, "max", 1))
	var qty := UIKit.i(deal, "qty", asked)
	var sum := qty * UIKit.i(deal, "unit")
	var coin := UIKit.s(deal, "currency")
	if UIKit.b(deal, "sale"):
		line.text = "数量 %d   约得 %d %s" % [qty, sum, coin]
		return
	var money := UIKit.i(deal, "money")
	line.text = "数量 %d   共 %d %s（身上 %d）" % [qty, sum, coin, money]
	var short := sum > money
	if short:
		line.text += "  %s不够" % coin
	UIKit.tint(line, "font_color", UIKit.COL_DANGER if short else UIKit.COL_TEXT)
