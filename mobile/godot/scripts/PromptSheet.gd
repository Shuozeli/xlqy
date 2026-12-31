class_name PromptSheet
extends RefCounted

## Modal confirmation, text/number input, notice, and server invitation prompts.

var draft: String = ""
var last_sig: String = ""

## The question is gone: the same one asked again starts with an empty box.
func forget() -> void:
	last_sig = ""
	draft = ""

func build(host: Control, prompt: Dictionary) -> void:
	UIKit.clear_children(host, true)
	var p_kind := UIKit.s(prompt, "kind")
	var p_sig := "%s|%s|%s" % [p_kind, UIKit.s(prompt, "title"), UIKit.s(prompt, "msg")]
	if p_sig != last_sig:
		last_sig = p_sig
		draft = UIKit.s(prompt, "draft", "")

	var backdrop := ColorRect.new()
	backdrop.color = Color(0, 0, 0, 0.62)
	backdrop.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	backdrop.mouse_filter = Control.MOUSE_FILTER_STOP
	host.add_child(backdrop)

	var center := CenterContainer.new()
	center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	backdrop.add_child(center)

	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 20, 16, "sheet.prompt")
	FrameArt.dress(card, "window")
	card.custom_minimum_size = Vector2(430, 0)
	center.add_child(card)

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 12)
	card.add_child(v)

	v.add_child(UIKit.label(UIKit.s(prompt, "title", "江湖提示"), 17, UIKit.COL_GOLD))
	v.add_child(UIKit.wrap_label(UIKit.s(prompt, "msg"), 14, UIKit.COL_TEXT))

	var goods := PromptFacts.goods(prompt)
	if goods != "":
		v.add_child(UIKit.wrap_label(goods, 15, UIKit.COL_GOLD, "prompt.goods"))
	var total := UIKit.label("", 14, UIKit.COL_TEXT, "prompt.total")
	var hint := UIKit.wrap_label(PromptFacts.hint(prompt), 12, UIKit.COL_MUTED, "prompt.hint")
	var sync_total := func() -> void:
		PromptFacts.show_total(total, prompt, draft)
		hint.visible = hint.text != ""
		UIKit.mark_dirty()
	v.add_child(total)

	var inp_edit: LineEdit = null
	if p_kind == "input":
		inp_edit = UIKit.line_edit(draft, PromptFacts.placeholder(prompt), "prompt.input", UIKit.b(prompt, "secret"), 44.0)
		if UIKit.b(prompt, "numeric"):
			inp_edit.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
		PageKit.limit(inp_edit, func(val: String) -> String: return PromptFacts.fit(prompt, val), func(val: String) -> void:
			draft = val
			sync_total.call()
		)
		inp_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var in_row := PageKit.row(10)
		in_row.add_child(inp_edit)
		var deal := UIKit.dict(prompt, "deal")
		if UIKit.b(deal, "stock"):
			var all_b := UIKit.btn("全部", "prompt.all", "default", 14, 44.0)
			all_b.pressed.connect(func() -> void:
				draft = str(UIKit.i(deal, "max"))
				inp_edit.text = draft
				sync_total.call()
			)
			in_row.add_child(all_b)
		v.add_child(in_row)
	v.add_child(hint)
	sync_total.call()

	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 10)
	v.add_child(row)

	if p_kind == "server_invite":
		var sub_k := UIKit.s(prompt, "subKind")
		var tgt := UIKit.s(prompt, "target")
		var rej := UIKit.btn("婉拒", "prompt.reject", "default", 15, 46.0)
		rej.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rej.pressed.connect(func() -> void: UIKit.act("prompt_decide", "%s:%s" % [sub_k, tgt], 0))
		var acc := UIKit.btn("同意", "prompt.accept", "gold", 15, 46.0)
		acc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		acc.pressed.connect(func() -> void: UIKit.act("prompt_decide", "%s:%s" % [sub_k, tgt], 1))
		row.add_child(rej)
		row.add_child(acc)
	else:
		var can := UIKit.btn("取消", "prompt.cancel", "default", 15, 46.0)
		can.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		can.pressed.connect(func() -> void: UIKit.act("modal_cancel"))
		var cfm := UIKit.btn("确定", "prompt.confirm", "gold", 15, 46.0)
		cfm.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cfm.pressed.connect(func() -> void:
			if p_kind == "input":
				var val := inp_edit.text if (inp_edit != null and is_instance_valid(inp_edit)) else draft
				var problem := PromptFacts.problem(prompt, val)
				if problem != "":
					hint.text = problem
					hint.add_theme_color_override("font_color", UIKit.COL_DANGER)
					sync_total.call()
					return
				UIKit.act("modal_input", val)
			else:
				UIKit.act("modal_confirm")
		)
		# A plain notice asks nothing, so there is nothing to refuse.
		if p_kind != "notice":
			row.add_child(can)
		else:
			can.free()
		row.add_child(cfm)
