class_name DialogueSheet
extends RefCounted

## NPC dialogue card: bust portrait, scrollable speech text, input box, choice table, or continue key.

## Dialogue head: the 128x160 source bust at twice its size, in a card wide
## enough to keep about 26 characters of text per line, as in the source.
const PORTRAIT_SIZE := Vector2(256, 320)
const PORTRAIT_GAP := 16
const DIALOGUE_HALF_W := 490.0
const DIALOGUE_PORTRAIT_HALF_W := 540.0

var dialogue_key: String = ""
var dialogue_input_val: String = ""
## The last shown head. Kept so the next line of the same speaker shows it in
## its first frame, even if the texture cache has dropped it meanwhile.
var portrait_uri: String = ""
var portrait_tex: Texture2D = null

## The speaker's head, its bust standing on the card's bottom edge. The slot
## has its size before the image is decoded, so the text does not move.
func _dialogue_portrait(uri: String) -> Control:
	var tr := TextureRect.new()
	tr.custom_minimum_size = PORTRAIT_SIZE
	tr.size_flags_vertical = Control.SIZE_SHRINK_END
	tr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	tr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	tr.mouse_filter = Control.MOUSE_FILTER_IGNORE
	UIKit.tag_hud(tr, "dialogue.portrait")
	if uri == portrait_uri and portrait_tex != null:
		tr.texture = portrait_tex
		return tr
	portrait_uri = uri
	portrait_tex = null
	UIKit.load_texture(tr, uri, func(tex: Texture2D) -> void:
		if uri == portrait_uri:
			portrait_tex = tex
		if tex == null and is_instance_valid(tr):
			tr.visible = false
	)
	return tr

## Half the card's width: inside the screen and clear of a cutout on either side.
func _dialogue_half_width(host: Control, wanted: float) -> float:
	var vp_w := host.get_viewport_rect().size.x
	var win_w := float(DisplayServer.window_get_size().x)
	var inset := 0.0
	var safe := DisplayServer.get_display_safe_area()
	if win_w > 0.0 and safe.size.x > 0:
		inset = maxf(safe.position.x, win_w - safe.end.x) * vp_w / win_w
	return minf(wanted, maxf(320.0, vp_w * 0.5 - maxf(inset, 0.0) - 8.0))

func build(host: Control, convo: Dictionary) -> void:
	UIKit.clear_children(host, true)
	var cur_key := "%s|%s" % [UIKit.s(convo, "speaker"), UIKit.s(convo, "text").substr(0, 24)]
	if cur_key != dialogue_key:
		dialogue_key = cur_key
		dialogue_input_val = ""

	var is_input := UIKit.i(convo, "inputMax", 0) > 0
	var choices := UIKit.arr(convo, "choices")
	var head_uri := UIKit.s(convo, "portraitUri")
	var has_head: bool = head_uri != "" and not UIKit.bridge.texture_failed(head_uri)

	var wrap := Control.new()
	wrap.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	wrap.mouse_filter = Control.MOUSE_FILTER_IGNORE
	host.add_child(wrap)

	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 18, 12, "sheet.dialogue")
	FrameArt.dress(card, "window")
	card.anchor_left = 0.5
	card.anchor_right = 0.5
	card.anchor_top = 1.0
	card.anchor_bottom = 1.0
	var half_w := _dialogue_half_width(host, DIALOGUE_PORTRAIT_HALF_W if has_head else DIALOGUE_HALF_W)
	card.offset_left = -half_w
	card.offset_right = half_w
	var card_top := -556 if choices.size() > 2 else (-440 if choices.size() > 0 or is_input else -330)
	if has_head:
		card_top = mini(card_top, -(int(PORTRAIT_SIZE.y) + 40))
	card.offset_top = card_top
	card.offset_bottom = -12
	# Text that needs more room pushes the top up, never the bottom off-screen,
	# and a text longer than the screen scrolls (`_fit_dialogue_text`).
	card.grow_vertical = Control.GROW_DIRECTION_BEGIN
	card.mouse_filter = Control.MOUSE_FILTER_STOP
	card.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			if not is_input and choices.is_empty():
				UIKit.act("dialogue_continue")
			card.accept_event()
	)
	wrap.add_child(card)

	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", PORTRAIT_GAP)
	card.add_child(cols)
	if has_head:
		cols.add_child(_dialogue_portrait(head_uri))

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 8)
	v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	cols.add_child(v)

	var head := HBoxContainer.new()
	head.add_child(UIKit.label(UIKit.s(convo, "speaker", "江湖人物"), 21, UIKit.COL_GOLD, "dialogue.speaker"))
	var sp := Control.new()
	sp.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(sp)
	var cls := UIKit.btn("✕ 关闭", "dialogue.close", "danger", 14, 38.0)
	cls.custom_minimum_size = Vector2(66, 38)
	cls.pressed.connect(func() -> void: UIKit.act("dialogue_close"))
	# A plain choice has no answer that closes it: the server waits for one.
	if UIKit.b(convo, "canClose", true):
		head.add_child(cls)
	else:
		cls.free()
		head.add_child(UIKit.label("请选一项", 14, UIKit.COL_MUTED, "dialogue.must_choose"))
	v.add_child(head)

	# NPC speech is the text players read most: well above the sheet sizes.
	var body := UIKit.wrap_label(UIKit.s(convo, "text"), 22, UIKit.COL_TEXT, "dialogue.text")
	body.add_theme_constant_override("line_spacing", 4)
	var body_sc := PageKit.scroll()
	body_sc.size_flags_vertical = Control.SIZE_FILL
	# A tap on the text goes on to the card: it continues the line.
	body_sc.mouse_filter = Control.MOUSE_FILTER_PASS
	body_sc.add_child(body)
	v.add_child(body_sc)
	body.minimum_size_changed.connect(_fit_dialogue_text.bind(host, card, body_sc, body))
	_fit_dialogue_text.call_deferred(host, card, body_sc, body)

	if is_input:
		var ir := HBoxContainer.new()
		ir.add_theme_constant_override("separation", 10)
		var din := UIKit.line_edit(dialogue_input_val, "请输入内容…", "dialogue.input", UIKit.b(convo, "password"), 44.0)
		din.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		PageKit.limit(din, func(val: String) -> String: return PageKit.cut(val, UIKit.i(convo, "inputMax")), func(val: String) -> void: dialogue_input_val = val)
		var dsub := UIKit.btn("确定", "dialogue.submit", "gold", 15, 44.0)
		dsub.custom_minimum_size = Vector2(88, 44)
		dsub.pressed.connect(func() -> void:
			var val := din.text if is_instance_valid(din) else dialogue_input_val
			UIKit.act("dialogue_submit", val)
		)
		ir.add_child(din)
		ir.add_child(dsub)
		v.add_child(ir)
	elif not choices.is_empty():
		var c_sc := PageKit.scroll()
		c_sc.custom_minimum_size = Vector2(0, 230 if choices.size() > 2 else 120)
		v.add_child(c_sc)
		var cg := GridContainer.new()
		cg.columns = 1
		cg.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cg.add_theme_constant_override("h_separation", 8)
		cg.add_theme_constant_override("v_separation", 7)
		c_sc.add_child(cg)
		for ch_v in choices:
			var ch: Dictionary = ch_v
			var cidx := UIKit.i(ch, "idx")
			var cb := UIKit.btn("▸ %s" % UIKit.s(ch, "label"), "dialogue.choice.%d" % cidx, "jade", 19, 52.0)
			cb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			cb.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			cb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			cb.pressed.connect(func() -> void: UIKit.act("dialogue_choose", "", cidx))
			var cells := UIKit.arr(ch, "columns")
			if not cells.is_empty():
				cb.text = ""
				cb.add_child(_dialogue_cells(cells))
			cg.add_child(cb)
	else:
		var br := HBoxContainer.new()
		br.alignment = BoxContainer.ALIGNMENT_END
		if has_head:
			# Beside a head the button stays put however long the line is.
			br.size_flags_vertical = Control.SIZE_EXPAND | Control.SIZE_SHRINK_END
		var cont := UIKit.btn("继续对话 ▸", "dialogue.continue", "gold", 18, 52.0)
		cont.custom_minimum_size = Vector2(170, 52)
		cont.pressed.connect(func() -> void: UIKit.act("dialogue_continue"))
		br.add_child(cont)
		v.add_child(br)

## Gives the text its full height while the card fits on the screen. Without
## this a long text (今日日常 with ten targets) pushed ✕ 关闭 over the top edge.
static func _fit_dialogue_text(host: Control, card: Control, scroll: ScrollContainer, body: Label) -> void:
	if not (is_instance_valid(card) and is_instance_valid(body) and card.is_inside_tree()):
		return
	var others := card.get_combined_minimum_size().y - scroll.custom_minimum_size.y
	var room := maxf(60.0, host.size.y - 24.0 - others)
	scroll.custom_minimum_size.y = minf(body.get_combined_minimum_size().y, room)

## One row of a choice table: its cells side by side, each at the same place in
## every row, as in the desktop's table.
static func _dialogue_cells(cells: Array) -> Control:
	var row := HBoxContainer.new()
	row.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT, Control.PRESET_MODE_MINSIZE, 12)
	row.add_theme_constant_override("separation", 12)
	row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	for cell in cells:
		var l := UIKit.label(str(cell), 17, UIKit.COL_TEXT)
		l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		l.size_flags_vertical = Control.SIZE_EXPAND_FILL
		l.size_flags_stretch_ratio = 1.0
		l.custom_minimum_size = Vector2(1, 0)
		l.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
		l.clip_text = true
		l.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
		row.add_child(l)
	return row
