class_name PageKit
extends RefCounted

## Small parts the social pages share: text boxes that stop where the game's
## own boxes stop, rows and lists.

const ROW_H := 40.0
const BAG_PAGE_SIZE := 40

## Select a page without replacing the original slot IDs on the rows.
class BagPages:
	var current := 0

	func add_picker(parent: Control, count: int, rerender: Callable) -> void:
		var pages := maxi(1, ceili(float(count) / PageKit.BAG_PAGE_SIZE))
		current = clampi(current, 0, pages - 1)
		if pages == 1:
			return
		var jump := OptionButton.new()
		jump.custom_minimum_size.y = 40.0
		for index in range(pages):
			jump.add_item("背包 %d/%d" % [index + 1, pages])
		jump.select(current)
		jump.item_selected.connect(func(index: int) -> void:
			current = index
			rerender.call()
		)
		parent.add_child(jump)

	func rows(parent: Control, items: Array, rerender: Callable) -> Array:
		add_picker(parent, items.size(), rerender)
		var start := current * PageKit.BAG_PAGE_SIZE
		return items.slice(start, start + PageKit.BAG_PAGE_SIZE)


## Bytes as the game counts them: a Chinese character is two.
static func byte_len(text: String) -> int:
	var n := 0
	for k in range(text.length()):
		n += 1 if text.unicode_at(k) < 0x80 else 2
	return n

static func cut(text: String, max_bytes: int) -> String:
	var n := 0
	for k in range(text.length()):
		n += 1 if text.unicode_at(k) < 0x80 else 2
		if n > max_bytes:
			return text.substr(0, k)
	return text

static func digits(text: String, count: int) -> String:
	var out := ""
	for k in range(text.length()):
		var c := text.unicode_at(k)
		if c >= 0x30 and c <= 0x39 and out.length() < count:
			out += text[k]
	return out

## Hold `le` to what `fit` leaves of the text, and tell `on_text` the result.
static func limit(le: LineEdit, fit: Callable, on_text: Callable) -> void:
	le.text_changed.connect(func(v: String) -> void:
		var fitted: String = fit.call(v)
		if fitted != v:
			var caret := le.caret_column
			le.text = fitted
			le.caret_column = mini(caret, fitted.length())
		on_text.call(fitted)
	)

## A vertical scroll box. `UIKit.kept_scrolls` finds it by `key` when the page
## is built again; pass `width > 0` for a fixed-width column beside another pane.
static func scroll(key: String = "", width: float = 0.0) -> ScrollContainer:
	var sc := ScrollContainer.new()
	if key != "":
		sc.set_meta("scroll_key", key)
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	if width > 0.0:
		sc.custom_minimum_size = Vector2(width, 0)
	else:
		sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	enable_touch_drag(sc)
	return sc

## Allow touch-dragging directly on top of item tiles, cards, and buttons inside
## `sc` to scroll it smoothly, while cancelling the active button press once
## scrolling starts so finger lift never triggers an accidental tap.
static func enable_touch_drag(sc: ScrollContainer) -> void:
	if sc.has_meta("_touch_drag_wired"):
		return
	sc.set_meta("_touch_drag_wired", true)
	sc.child_entered_tree.connect(func(ch: Node) -> void:
		_wire_touch_scroll_node(sc, ch)
	)
	sc.tree_entered.connect(func() -> void:
		for ch in sc.get_children():
			_wire_touch_scroll_node(sc, ch)
	)
	sc.scroll_started.connect(func() -> void:
		var pressed_v: Variant = sc.get_meta("_pressed_btn", null)
		if pressed_v is BaseButton and is_instance_valid(pressed_v):
			var btn := pressed_v as BaseButton
			if not btn.disabled:
				btn.disabled = true
				btn.set_deferred("disabled", false)
		sc.set_meta("_pressed_btn", null)
	)

static func _wire_touch_scroll_node(sc: ScrollContainer, node: Node) -> void:
	if node == sc or node is ScrollContainer or node is ScrollBar or node is Slider or node is LineEdit or node is TextEdit or node is SpinBox:
		return
	if node is Control:
		var ctrl := node as Control
		if ctrl.mouse_filter == Control.MOUSE_FILTER_STOP:
			ctrl.mouse_filter = Control.MOUSE_FILTER_PASS
	if node is BaseButton and not node.has_meta("_scroll_press_guard"):
		node.set_meta("_scroll_press_guard", true)
		var btn := node as BaseButton
		btn.button_down.connect(func() -> void:
			if is_instance_valid(sc):
				sc.set_meta("_pressed_btn", btn)
		)
		btn.button_up.connect(func() -> void:
			if is_instance_valid(sc) and sc.get_meta("_pressed_btn", null) == btn:
				sc.set_meta("_pressed_btn", null)
		)
	if not node.has_meta("_scroll_tree_wired"):
		node.set_meta("_scroll_tree_wired", true)
		node.child_entered_tree.connect(func(ch: Node) -> void:
			if is_instance_valid(sc):
				_wire_touch_scroll_node(sc, ch)
		)
	for ch in node.get_children():
		_wire_touch_scroll_node(sc, ch)

## A list that fills the page: the scroll box and the column for its rows.
## `UIKit.kept_scrolls` finds it by `key` when the page is built again.
static func list(key: String = "", separation: int = 5, width: float = 0.0) -> Array:
	var sc := scroll(key, width)
	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", separation)
	sc.add_child(lv)
	return [sc, lv]

static func row(separation: int = 6) -> HBoxContainer:
	var hb := HBoxContainer.new()
	hb.add_theme_constant_override("separation", separation)
	return hb

## A row of a list that can be tapped; dragging it scrolls the list.
static func row_button(text: String, hud_id: String, picked: bool, color: Color) -> Button:
	var b := UIKit.btn(text, hud_id, "active" if picked else "default", 12, ROW_H)
	b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	b.clip_text = true
	b.mouse_filter = Control.MOUSE_FILTER_PASS
	b.add_theme_color_override("font_color", color)
	return b

## The same for an item.
static func item_button(item: Dictionary, text: String, hud_id: String) -> Button:
	return HintCard.item_button(item, text, hud_id, "default", 13, ROW_H)
