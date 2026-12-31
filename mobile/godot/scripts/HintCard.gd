class_name HintCard
extends RefCounted

## Item and skill detail text, as the desktop hover hint shows it. A phone has
## no hover: a long press on an item or skill button opens the same lines.

const HOLD_SECS := 0.4
## A finger that moves further than this is scrolling the list.
const MOVE_LIMIT := 18.0

static var _layer: CanvasLayer = null

## `[[text, "#rrggbb"], …]` as labels. `skip` drops leading lines the page
## already shows as its title.
static func add_lines(parent: Control, lines: Array, font_sz: int = 12, skip: int = 0) -> void:
	for k in range(maxi(skip, 0), lines.size()):
		if not (lines[k] is Array):
			continue
		var line: Array = lines[k]
		if line.is_empty():
			continue
		var color := Color.html(str(line[1])) if line.size() > 1 else UIKit.COL_TEXT
		parent.add_child(UIKit.wrap_label(str(line[0]), font_sz, color))

static func title_color(lines: Array) -> Color:
	if lines.is_empty() or not (lines[0] is Array):
		return UIKit.COL_GOLD
	var first: Array = lines[0]
	return Color.html(str(first[1])) if first.size() > 1 else UIKit.COL_GOLD

static func item_title(item: Dictionary) -> String:
	var enc := UIKit.i(item, "enchant")
	return "%s%s" % [UIKit.s(item, "name"), (" +%d" % enc) if enc > 0 else ""]

static func is_damaged(item: Dictionary) -> bool:
	return UIKit.i(item, "wearMax") > 0 and UIKit.i(item, "wear") < UIKit.i(item, "wearMax")

## An item as a wide button of a list: icon, text in the colour of its class,
## the hint on a long press. Dragging it scrolls the list.
static func item_button(item: Dictionary, text: String, hud_id: String, look: String, font_sz: int, height: float) -> Button:
	var button := UIKit.btn(text, hud_id, look, font_sz, height)
	button.alignment = HORIZONTAL_ALIGNMENT_LEFT
	button.clip_text = true
	button.mouse_filter = Control.MOUSE_FILTER_PASS
	button.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS
	button.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	button.add_theme_color_override("font_color", title_color(UIKit.arr(item, "hint")))
	UIKit.attach_btn_icon(button, UIKit.s(item, "icon"), Vector2(26, 26), 40, UIKit.i(item, "light"))
	attach_item(button, item)
	return button

## Opens the card after a long press on `target`; the press then no longer
## counts as a tap.
static func attach(target: Control, lines: Array, icon: String = "") -> void:
	if lines.is_empty():
		return
	if target is Label:
		target.mouse_filter = Control.MOUSE_FILTER_STOP
	var hold := {"serial": 0, "at": Vector2.ZERO, "muted": false}
	target.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.button_index == MOUSE_BUTTON_LEFT:
			hold["serial"] += 1
			if not ev.pressed:
				if hold["muted"]:
					hold["muted"] = false
					(target as BaseButton).set_deferred("disabled", false)
				return
			hold["at"] = ev.global_position
			var serial: int = hold["serial"]
			var timer := target.get_tree().create_timer(HOLD_SECS)
			timer.timeout.connect(func() -> void:
				if not is_instance_valid(target) or hold["serial"] != serial:
					return
				if target is BaseButton and not target.disabled:
					hold["muted"] = true
					target.disabled = true
				show_card(target, lines, icon)
			)
		elif ev is InputEventMouseMotion and ev.global_position.distance_to(hold["at"]) > MOVE_LIMIT:
			hold["serial"] += 1
	)

static func attach_item(target: Control, item: Dictionary) -> void:
	attach(target, UIKit.arr(item, "hint"), UIKit.s(item, "icon"))

static func close_card() -> void:
	if is_instance_valid(_layer):
		UIKit.clear_children(_layer, true)
		_layer.queue_free()
	_layer = null

static func show_card(from: Control, lines: Array, icon: String = "") -> void:
	close_card()
	if lines.is_empty() or not (lines[0] is Array) or (lines[0] as Array).is_empty():
		return
	_layer = CanvasLayer.new()
	_layer.layer = 90
	from.get_tree().current_scene.add_child(_layer)
	var shade := ColorRect.new()
	shade.color = Color(0, 0, 0, 0.45)
	shade.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shade.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.pressed:
			shade.accept_event()
			close_card()
	)
	_layer.add_child(shade)
	UIKit.tag_hud(shade, "hint.shade")

	var view := from.get_viewport_rect().size
	var card := UIKit.card_panel(Color(0.03, 0.045, 0.065, 0.97), UIKit.COL_GOLD, 12, 18, 12, "hint.card")
	FrameArt.dress(card, "window")
	card.custom_minimum_size = Vector2(440, 0)
	_layer.add_child(card)
	var col := VBoxContainer.new()
	col.add_theme_constant_override("separation", 6)
	card.add_child(col)
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 10)
	if icon != "":
		head.add_child(UIKit.async_icon(icon, str((lines[0] as Array)[0]), Vector2(44, 44)))
	head.add_child(UIKit.wrap_label(str((lines[0] as Array)[0]), 16, title_color(lines)))
	col.add_child(head)
	var sc := ScrollContainer.new()
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	col.add_child(sc)
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	list.add_theme_constant_override("separation", 2)
	sc.add_child(list)
	add_lines(list, lines, 12, 1)
	col.add_child(UIKit.label("点旁边关闭", 11, UIKit.COL_MUTED))
	# Labels wrap only once they have a width, so the height is known a frame later.
	var fit := func() -> void:
		if not is_instance_valid(sc) or not is_instance_valid(card):
			return
		sc.custom_minimum_size.y = minf(list.get_combined_minimum_size().y, view.y - 190.0)
		card.reset_size()
		card.position = ((view - card.size) * 0.5).floor()
		UIKit.mark_dirty()
	card.position = Vector2((view.x - 440.0) * 0.5, 60.0)
	card.get_tree().process_frame.connect(fit, CONNECT_ONE_SHOT)
	card.get_tree().create_timer(0.06).timeout.connect(fit)
