class_name UIKit
extends RefCounted

const COL_BG_DARK := Color(0.055, 0.070, 0.095, 0.94)
const COL_BG_CARD := Color(0.085, 0.110, 0.145, 0.94)
const COL_BG_SLOT := Color(0.11, 0.14, 0.18, 0.92)
const COL_GOLD := Color(0.925, 0.776, 0.455, 1.0)
const COL_GOLD_DIM := Color(0.925, 0.776, 0.455, 0.34)
const COL_JADE := Color(0.32, 0.88, 0.65, 1.0)
const COL_DANGER := Color(0.92, 0.34, 0.30, 1.0)
const COL_TEXT := Color(0.96, 0.94, 0.89, 1.0)
const COL_MUTED := Color(0.64, 0.68, 0.73, 1.0)
const COL_SCROLL_TRACK := Color(0.035, 0.048, 0.068, 0.88)
const COL_SCROLL_GRAB := Color(0.68, 0.54, 0.28, 0.94)
const COL_SCROLL_HOVER := Color(0.88, 0.73, 0.41, 0.98)

## Touch-friendly scrollbar dimensions in logical viewport coordinates (1280x576).
const SCROLLBAR_V_W := 26
const SCROLLBAR_H_H := 22
const SCROLLBAR_THUMB_MIN := 40

static var bridge: Node = null
static var _app_theme: Theme = null
static var hud_controls: Dictionary = {}
static var input_controls: Dictionary = {}
static var async_tex_nodes: Array = []
static var prev_hud_rects: Dictionary = {}
static var prev_hud_texts: Dictionary = {}
static var layout_dirty: bool = true

## Phone text scale: the UI is laid out at 1280x576 and stretched, so the
## design sizes (10-15) came out at ~8-9 dp on a 6" phone. Every font size goes
## through `fs()`: 1.3x, never below 14.
const TEXT_SCALE := 1.3
const MIN_TEXT := 14

static func fs(n: int) -> int:
	return maxi(int(round(n * TEXT_SCALE)), MIN_TEXT)

static func mark_dirty() -> void:
	layout_dirty = true

# ── Null-safe JSON Dictionary Readers (handles JSON `null` & float numbers) ──
static func s(d: Variant, key: String, fallback: String = "") -> String:
	if typeof(d) != TYPE_DICTIONARY:
		return fallback
	var v: Variant = d.get(key, null)
	if v == null:
		return fallback
	if typeof(v) == TYPE_FLOAT and absf(v) < 1e15 and is_equal_approx(v, roundf(v)):
		return str(int(round(v)))
	return str(v)

static func i(d: Variant, key: String, fallback: int = 0) -> int:
	if typeof(d) != TYPE_DICTIONARY:
		return fallback
	var v: Variant = d.get(key, null)
	if v == null:
		return fallback
	if typeof(v) == TYPE_INT:
		return v
	if typeof(v) == TYPE_FLOAT:
		return int(round(v))
	if typeof(v) == TYPE_BOOL:
		return 1 if v else 0
	if typeof(v) == TYPE_STRING and v.is_valid_int():
		return v.to_int()
	if typeof(v) == TYPE_STRING and v.is_valid_float():
		return int(round(v.to_float()))
	return fallback

static func f(d: Variant, key: String, fallback: float = 0.0) -> float:
	if typeof(d) != TYPE_DICTIONARY:
		return fallback
	var v: Variant = d.get(key, null)
	if v == null:
		return fallback
	if typeof(v) == TYPE_FLOAT or typeof(v) == TYPE_INT:
		return float(v)
	if typeof(v) == TYPE_STRING and v.is_valid_float():
		return v.to_float()
	return fallback

static func b(d: Variant, key: String, fallback: bool = false) -> bool:
	if typeof(d) != TYPE_DICTIONARY:
		return fallback
	var v: Variant = d.get(key, null)
	if v == null:
		return fallback
	return bool(v)

## The snapshot whose large window sections are fetched when first read, and
## the names of those that changed since (`LAZY_SECTIONS` in Rust).
static var lazy_snap: Dictionary = {}
static var stale_sections: Dictionary = {}

static func _section(d: Dictionary, key: String) -> Variant:
	var v: Variant = d.get(key, null)
	if v != null or not stale_sections.has(key) or not is_same(d, lazy_snap):
		return v
	stale_sections.erase(key)
	v = JSON.parse_string(str(bridge.section_json(key)))
	d[key] = v
	return v

static func arr(d: Variant, key: String) -> Array:
	if typeof(d) != TYPE_DICTIONARY:
		return []
	var v: Variant = _section(d, key)
	if typeof(v) == TYPE_ARRAY:
		return v
	return []

static func dict(d: Variant, key: String) -> Dictionary:
	if typeof(d) != TYPE_DICTIONARY:
		return {}
	var v: Variant = _section(d, key)
	if typeof(v) == TYPE_DICTIONARY:
		return v
	return {}

static func has_dict(d: Variant, key: String) -> bool:
	if typeof(d) != TYPE_DICTIONARY:
		return false
	return typeof(_section(d, key)) == TYPE_DICTIONARY

## A colour that stays the same must not lay the control out again.
static func tint(c: Control, key: String, col: Color) -> void:
	if not c.has_theme_color_override(key) or c.get_theme_color(key) != col:
		c.add_theme_color_override(key, col)

static func act(verb: String, arg: String = "", a: int = 0, b_val: int = 0) -> void:
	if bridge != null:
		bridge.act(verb, arg, a, b_val)

static func play_ui_click() -> void:
	if bridge != null:
		bridge.play_ui_sfx("assets/ui/items/button.wav", 0.36)

# ── HUD ID Registration & Screen-Space Export ────────────────────────────────
static func tag_hud(ctrl: Control, hud_id: String) -> Control:
	if hud_id == "":
		return ctrl
	ctrl.set_meta("hud_id", hud_id)
	ctrl.set_meta("tagged_frame", Engine.get_process_frames())
	hud_controls[hud_id] = ctrl
	if ctrl is LineEdit or ctrl is TextEdit:
		input_controls[hud_id] = ctrl
	layout_dirty = true
	return ctrl

static func _untag_subtree(node: Node, removed: PackedStringArray, clear_prev_cache: bool) -> PackedStringArray:
	if node is Control and node.has_meta("hud_id"):
		var hid := str(node.get_meta("hud_id"))
		if hud_controls.get(hid, null) == node:
			hud_controls.erase(hid)
			if clear_prev_cache:
				prev_hud_rects.erase(hid)
				prev_hud_texts.erase(hid)
			removed.append(hid)
		if input_controls.get(hid, null) == node:
			input_controls.erase(hid)
	for ch in node.get_children():
		removed = _untag_subtree(ch, removed, clear_prev_cache)
	return removed

static func clear_children(node: Node, immediate_bridge_remove: bool = false) -> void:
	var removed := PackedStringArray()
	for c in node.get_children():
		removed = _untag_subtree(c, removed, immediate_bridge_remove)
		node.remove_child(c)
		c.queue_free()
	if immediate_bridge_remove and bridge != null and not removed.is_empty():
		bridge.remove_hud_keys(removed)
	layout_dirty = true

# ── Scroll positions across a rebuild ───────────────────────────────────────
## A window is built anew on every change of its data, also while the player
## reads a list: somebody walks by, an item arrives. `kept_scrolls` before the
## build and `restore_scrolls` after it leave the lists where they were, as long
## as it is the same page. A list whose content belongs to a choice, or that is
## not always there, has a meta "scroll_key": it starts at the top for another key.
static func kept_scrolls(host: Control) -> Dictionary:
	var kept := {"page": _page_of(host)}
	for sc in _scrolls_in(host):
		if sc[1].scroll_vertical > 0:
			kept[sc[0]] = sc[1].scroll_vertical
	return kept

static func restore_scrolls(host: Control, kept: Dictionary) -> void:
	if kept.size() < 2 or kept["page"] != _page_of(host):
		return
	for sc in _scrolls_in(host):
		if kept.has(sc[0]):
			hold_scroll(sc[1], int(kept[sc[0]]))

static func _page_of(host: Control) -> String:
	return str(host.get_child(0).get_meta("page", "")) if host.get_child_count() > 0 else ""

## Every list under `host` with its key, or its number among those without one.
static func _scrolls_in(host: Control) -> Array:
	var found: Array = []
	var unnamed := 0
	for node in host.find_children("*", "ScrollContainer", true, false):
		var key := str(node.get_meta("scroll_key", ""))
		if key == "":
			key = "#%d" % unnamed
			unnamed += 1
		found.append([key, node])
	return found

## The list does not know its length before its rows are laid out, which is
## later in this frame: follow the scroll bar until then.
static func hold_scroll(sc: ScrollContainer, offset: int) -> void:
	var bar := sc.get_v_scroll_bar()
	var hold := func() -> void: sc.scroll_vertical = offset
	bar.changed.connect(hold)
	var tree := sc.get_tree()
	await tree.process_frame
	await tree.process_frame
	if is_instance_valid(sc) and bar.changed.is_connected(hold):
		bar.changed.disconnect(hold)
		mark_dirty()

static func scroll_to_hud(hud_id: String) -> bool:
	var c: Variant = hud_controls.get(hud_id, null)
	if c == null or not is_instance_valid(c):
		return false
	var ctrl: Control = c
	if not ctrl.is_inside_tree() or not ctrl.is_visible_in_tree():
		return false
	var tagged_frame := int(ctrl.get_meta("tagged_frame", 0))
	if Engine.get_process_frames() - tagged_frame < 2:
		return false
	var scrolled := false
	var cur: Node = ctrl.get_parent()
	while cur != null:
		if cur is ScrollContainer:
			var sc := cur as ScrollContainer
			# Read both before the list moves: the places follow a frame later.
			var from := sc.scroll_vertical
			var rel_y := ctrl.get_global_rect().position.y - sc.get_global_rect().position.y
			sc.ensure_control_visible(ctrl)
			if rel_y < 0.0 or rel_y + ctrl.size.y > sc.size.y:
				sc.scroll_vertical = maxi(0, int(round(float(from) + rel_y - sc.size.y * 0.35)))
			scrolled = true
		cur = cur.get_parent()
	if scrolled:
		layout_dirty = true
	return true

static func style_box(
	bg: Color,
	border_col: Color = COL_GOLD_DIM,
	radius: int = 8,
	border_w: int = 1,
	pad_x: int = 8,
	pad_y: int = 6
) -> StyleBoxFlat:
	var sb := StyleBoxFlat.new()
	sb.bg_color = bg
	sb.border_color = border_col
	sb.set_border_width_all(border_w)
	sb.set_corner_radius_all(radius)
	sb.content_margin_left = pad_x
	sb.content_margin_right = pad_x
	sb.content_margin_top = pad_y
	sb.content_margin_bottom = pad_y
	return sb

static func _configure_scrollbar_theme(t: Theme, type_name: String, vertical: bool) -> void:
	var half_thick := (SCROLLBAR_V_W / 2) if vertical else (SCROLLBAR_H_H / 2)
	var half_thumb := SCROLLBAR_THUMB_MIN / 2
	var radius := 10 if vertical else 9
	var track_pad_x := half_thick if vertical else 4
	var track_pad_y := 4 if vertical else half_thick
	var thumb_pad_x := half_thick if vertical else half_thumb
	var thumb_pad_y := half_thumb if vertical else half_thick
	var track := style_box(COL_SCROLL_TRACK, Color(COL_GOLD.r, COL_GOLD.g, COL_GOLD.b, 0.24), radius, 1, track_pad_x, track_pad_y)
	var track_focus := style_box(COL_SCROLL_TRACK, Color(COL_GOLD.r, COL_GOLD.g, COL_GOLD.b, 0.42), radius, 1, track_pad_x, track_pad_y)
	# Inset grabber pill with a 3px track-colored border so the touch hit area stays full width.
	var grab := style_box(COL_SCROLL_GRAB, COL_SCROLL_TRACK, radius, 3, thumb_pad_x, thumb_pad_y)
	var grab_hover := style_box(COL_SCROLL_HOVER, COL_SCROLL_TRACK, radius, 3, thumb_pad_x, thumb_pad_y)
	var grab_pressed := style_box(COL_JADE, COL_SCROLL_TRACK, radius, 3, thumb_pad_x, thumb_pad_y)
	t.set_stylebox("scroll", type_name, track)
	t.set_stylebox("scroll_focus", type_name, track_focus)
	t.set_stylebox("grabber", type_name, grab)
	t.set_stylebox("grabber_highlight", type_name, grab_hover)
	t.set_stylebox("grabber_pressed", type_name, grab_pressed)

## Global mobile UI Theme: widens every VScrollBar (26 px) and HScrollBar (22 px)
## so phone players can grab scrollbars reliably across every sheet and drawer.
static func theme() -> Theme:
	if _app_theme == null:
		var t := Theme.new()
		_configure_scrollbar_theme(t, "VScrollBar", true)
		_configure_scrollbar_theme(t, "HScrollBar", false)
		_app_theme = t
	return _app_theme

static func label(
	text_val: String,
	font_sz: int = 13,
	col: Color = COL_TEXT,
	hud_id: String = ""
) -> Label:
	var lbl := Label.new()
	lbl.text = text_val
	lbl.add_theme_font_size_override("font_size", fs(font_sz))
	lbl.add_theme_color_override("font_color", col)
	if hud_id != "":
		tag_hud(lbl, hud_id)
	return lbl

static func wrap_label(
	text_val: String,
	font_sz: int = 12,
	col: Color = COL_TEXT,
	hud_id: String = ""
) -> Label:
	var lbl := label(text_val, font_sz, col, hud_id)
	lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	return lbl

## Text whose links can be tapped. `lines` holds lines of
## `[text, "#rrggbb" or "", link or -1]`; `on_link` gets the link's number.
static func link_text(
	lines: Array,
	font_sz: int,
	col: Color,
	hud_id: String,
	on_link: Callable
) -> RichTextLabel:
	var rich := RichTextLabel.new()
	rich.fit_content = true
	rich.scroll_active = false
	rich.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	rich.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	# A finger that starts on the text still scrolls the sheet.
	rich.mouse_filter = Control.MOUSE_FILTER_PASS
	rich.add_theme_font_size_override("normal_font_size", fs(font_sz))
	rich.add_theme_color_override("default_color", col)
	rich.meta_underlined = true
	for n in range(lines.size()):
		if n > 0:
			rich.newline()
		for run: Array in lines[n]:
			var link := int(run[2])
			var own := str(run[1])
			if link >= 0:
				rich.push_meta(link)
				rich.push_color(Color.html(own) if own != "" else COL_JADE)
			elif own != "":
				rich.push_color(Color.html(own))
			rich.add_text(str(run[0]))
			if link >= 0 or own != "":
				rich.pop()
			if link >= 0:
				rich.pop()
	# A finger that moved was scrolling, not tapping.
	var down := [Vector2.ZERO]
	rich.gui_input.connect(func(event: InputEvent) -> void:
		if event is InputEventMouseButton and event.pressed:
			down[0] = rich.get_global_mouse_position()
	)
	rich.meta_clicked.connect(func(meta: Variant) -> void:
		if rich.get_global_mouse_position().distance_to(down[0]) < fs(font_sz):
			on_link.call(int(meta))
	)
	tag_hud(rich, hud_id)
	return rich

static func apply_btn_style(
	btn_node: Button,
	bg: Color,
	border_col: Color,
	text_col: Color,
	radius: int = 10,
	pad_x: int = 14,
	pad_y: int = 7
) -> void:
	var normal := style_box(bg, border_col, radius, 1, pad_x, pad_y)
	normal.border_width_bottom = 3
	var hover := style_box(bg.lightened(0.12), border_col.lightened(0.22), radius, 1, pad_x, pad_y)
	hover.border_width_bottom = 3
	var pressed := style_box(bg.darkened(0.16), COL_GOLD, radius, 2, pad_x, pad_y)
	pressed.content_margin_top = pad_y + 1
	pressed.content_margin_bottom = maxi(2, pad_y - 1)
	var disabled_sb := style_box(
		Color(bg.r, bg.g, bg.b, 0.36),
		Color(border_col.r, border_col.g, border_col.b, 0.20),
		radius,
		1,
		pad_x,
		pad_y
	)
	btn_node.add_theme_stylebox_override("normal", normal)
	btn_node.add_theme_stylebox_override("hover", hover)
	btn_node.add_theme_stylebox_override("pressed", pressed)
	btn_node.add_theme_stylebox_override("focus", hover)
	btn_node.add_theme_stylebox_override("disabled", disabled_sb)
	btn_node.add_theme_color_override("font_color", text_col)
	btn_node.add_theme_color_override("font_hover_color", text_col.lightened(0.1))
	btn_node.add_theme_color_override("font_pressed_color", COL_GOLD)
	btn_node.add_theme_color_override("font_disabled_color", Color(0.55, 0.58, 0.62, 0.68))

static func btn(
	text_val: String,
	hud_id: String = "",
	variant: String = "default",
	font_sz: int = 15,
	min_h: float = 42.0
) -> Button:
	var b_node := Button.new()
	b_node.text = text_val
	var eff_h := maxf(min_h, 36.0)
	var eff_w := 54.0 if eff_h >= 38.0 else 46.0
	b_node.custom_minimum_size = Vector2(eff_w, eff_h)
	b_node.focus_mode = Control.FOCUS_NONE
	b_node.add_theme_font_size_override("font_size", fs(maxi(font_sz, 13)))
	match variant:
		"gold":
			apply_btn_style(b_node, Color(0.50, 0.35, 0.12, 0.98), COL_GOLD, Color(1.0, 0.96, 0.84))
		"jade":
			apply_btn_style(b_node, Color(0.11, 0.38, 0.29, 0.97), COL_JADE, Color(0.88, 1.0, 0.94))
		"danger":
			apply_btn_style(b_node, Color(0.48, 0.15, 0.15, 0.97), COL_DANGER, Color(1.0, 0.90, 0.90))
		"active":
			apply_btn_style(b_node, Color(0.38, 0.29, 0.13, 0.98), COL_GOLD, COL_GOLD)
		"subtle":
			apply_btn_style(b_node, Color(0.10, 0.13, 0.18, 0.90), Color(0.64, 0.68, 0.73, 0.32), COL_MUTED, 9, 10, 5)
		_:
			apply_btn_style(b_node, Color(0.15, 0.20, 0.27, 0.96), Color(0.925, 0.776, 0.455, 0.48), COL_TEXT)
	if hud_id != "":
		tag_hud(b_node, hud_id)
	b_node.pressed.connect(func() -> void: play_ui_click())
	return b_node

static func line_edit(
	val: String,
	placeholder: String = "",
	hud_id: String = "",
	secret: bool = false,
	min_h: float = 36.0
) -> LineEdit:
	var le := LineEdit.new()
	le.text = val
	le.placeholder_text = placeholder
	le.secret = secret
	le.custom_minimum_size = Vector2(80, min_h)
	le.add_theme_font_size_override("font_size", fs(13))
	le.add_theme_color_override("font_color", COL_TEXT)
	le.add_theme_color_override("font_placeholder_color", COL_MUTED)
	var normal := style_box(Color(0.05, 0.07, 0.10, 0.96), COL_GOLD_DIM, 7, 1, 9, 5)
	var focus := style_box(Color(0.07, 0.10, 0.14, 0.98), COL_GOLD, 7, 1, 9, 5)
	le.add_theme_stylebox_override("normal", normal)
	le.add_theme_stylebox_override("focus", focus)
	if hud_id != "":
		tag_hud(le, hud_id)
	return le

static func card_panel(
	bg: Color = COL_BG_CARD,
	border_col: Color = COL_GOLD_DIM,
	radius: int = 10,
	pad_x: int = 10,
	pad_y: int = 8,
	hud_id: String = ""
) -> PanelContainer:
	var pc := PanelContainer.new()
	pc.add_theme_stylebox_override("panel", style_box(bg, border_col, radius, 1, pad_x, pad_y))
	if hud_id != "":
		tag_hud(pc, hud_id)
	return pc

static func progress_bar(pct: float, fill_col: Color, h: float = 8.0) -> ProgressBar:
	var pb := ProgressBar.new()
	pb.min_value = 0.0
	pb.max_value = 100.0
	pb.value = clampf(pct, 0.0, 100.0)
	pb.show_percentage = false
	pb.custom_minimum_size = Vector2(40, h)
	pb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	pb.mouse_filter = Control.MOUSE_FILTER_IGNORE
	pb.add_theme_stylebox_override("background", style_box(Color(0.04, 0.05, 0.07, 0.9), Color(1, 1, 1, 0.12), int(h * 0.5), 1, 0, 0))
	pb.add_theme_stylebox_override("fill", style_box(fill_col, Color(0, 0, 0, 0), int(h * 0.5), 0, 0, 0))
	return pb

## `light` is that of the item (`SlotLight.gd`).
static func async_icon(asset_ref: String, fallback_text: String, sz: Vector2 = Vector2(36, 36), light: int = 0) -> Control:
	var box := CenterContainer.new()
	box.custom_minimum_size = sz
	box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var tr := TextureRect.new()
	tr.custom_minimum_size = sz
	tr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	tr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	tr.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var fb := label(fallback_text.substr(0, 2), 11, COL_GOLD)
	fb.mouse_filter = Control.MOUSE_FILTER_IGNORE
	fb.visible = (fallback_text != "")
	box.add_child(fb)
	box.add_child(tr)
	SlotLight.put(box, light)
	if asset_ref != "" and bridge != null:
		var tex: Texture2D = bridge.get_texture(asset_ref)
		if tex != null:
			tr.texture = tex
			fb.visible = false
		else:
			tr.set_meta("pending_uri", asset_ref)
			tr.set_meta("fallback_lbl", fb)
			async_tex_nodes.append(tr)
	return box

## Puts `uri` on `tr` now if it is decoded, else as soon as it is. `on_done`
## gets the texture, or null when the image cannot be read.
static func load_texture(tr: TextureRect, uri: String, on_done: Callable) -> void:
	var tex: Texture2D = bridge.get_texture(uri)
	if tex != null:
		tr.texture = tex
		on_done.call(tex)
		return
	tr.set_meta("pending_uri", uri)
	tr.set_meta("on_done", on_done)
	async_tex_nodes.append(tr)

static func attach_btn_icon(btn_node: Button, asset_ref: String, icon_sz: Vector2 = Vector2(26, 26), left_pad: int = 38, light: int = 0) -> Button:
	if asset_ref == "":
		return btn_node
	for st_name in ["normal", "hover", "pressed", "focus", "disabled"]:
		var sb := btn_node.get_theme_stylebox(st_name)
		if sb is StyleBoxFlat:
			var dup := (sb as StyleBoxFlat).duplicate() as StyleBoxFlat
			dup.content_margin_left = left_pad
			btn_node.add_theme_stylebox_override(st_name, dup)
	var ic := async_icon(asset_ref, "", icon_sz, light)
	ic.anchor_top = 0.5
	ic.anchor_bottom = 0.5
	ic.offset_left = 7.0
	ic.offset_right = 7.0 + icon_sz.x
	ic.offset_top = -icon_sz.y * 0.5
	ic.offset_bottom = icon_sz.y * 0.5
	btn_node.add_child(ic)
	return btn_node

static func attach_slot_icon(btn_node: Button, asset_ref: String, icon_sz: Vector2 = Vector2(22, 22), light: int = 0) -> Button:
	if asset_ref == "":
		return btn_node
	var ic := async_icon(asset_ref, "", icon_sz, light)
	ic.anchor_left = 0.0
	ic.anchor_top = 0.5
	ic.anchor_bottom = 0.5
	ic.offset_left = 4.0
	ic.offset_right = 4.0 + icon_sz.x
	ic.offset_top = -icon_sz.y * 0.5
	ic.offset_bottom = icon_sz.y * 0.5
	for st_name in ["normal", "hover", "pressed", "focus", "disabled"]:
		var sb := btn_node.get_theme_stylebox(st_name)
		if sb is StyleBoxFlat:
			var dup := (sb as StyleBoxFlat).duplicate() as StyleBoxFlat
			dup.content_margin_left = int(icon_sz.x) + 8
			btn_node.add_theme_stylebox_override(st_name, dup)
	btn_node.add_child(ic)
	return btn_node

static func pump_async_textures() -> void:
	if bridge == null or async_tex_nodes.is_empty():
		return
	var keep: Array = []
	for item in async_tex_nodes:
		if not is_instance_valid(item):
			continue
		var tr: TextureRect = item
		var uri: String = str(tr.get_meta("pending_uri", ""))
		if uri == "":
			continue
		var tex: Texture2D = bridge.get_texture(uri)
		if tex != null:
			tr.texture = tex
			var fb: Variant = tr.get_meta("fallback_lbl") if tr.has_meta("fallback_lbl") else null
			if fb != null and is_instance_valid(fb):
				(fb as Control).visible = false
			_texture_done(tr, tex)
		elif tr.has_meta("on_done") and bridge.texture_failed(uri):
			_texture_done(tr, null)
		else:
			keep.append(tr)
	async_tex_nodes = keep

static func _texture_done(tr: TextureRect, tex: Texture2D) -> void:
	if not tr.has_meta("on_done"):
		return
	(tr.get_meta("on_done") as Callable).call(tex)
	tr.remove_meta("on_done")
	layout_dirty = true

const RAIL_W := 108.0
## As many tabs as fit under each other; more stand in two columns.
const RAIL_ROWS := 8

## Tabs one under the other, for the left or right edge of a window.
static func tab_rail(hud_id: String, tabs: Array, active_tab: String, on_select: Callable) -> Control:
	var two := tabs.size() > RAIL_ROWS
	var width := 80.0 if two else RAIL_W
	var rail := GridContainer.new()
	rail.columns = 2 if two else 1
	rail.add_theme_constant_override("h_separation", 6)
	rail.add_theme_constant_override("v_separation", 7)
	for t in tabs:
		var tid := str(t["id"])
		var tb := btn(str(t["label"]), "%s.tab.%s" % [hud_id, tid], "active" if tid == active_tab else "default", 14, 56.0)
		tb.custom_minimum_size = Vector2(width, 56)
		tb.autowrap_mode = TextServer.AUTOWRAP_ARBITRARY
		tb.pressed.connect(func() -> void: on_select.call(tid))
		rail.add_child(tb)
	return rail

# Builds a window over most of the screen: title and ✕ on top, tabs down the left edge, body beside them.
# Returns `{ "root": Control, "body": VBoxContainer, "header_right": HBoxContainer }`.
static func make_sheet(
	hud_id: String,
	title_text: String,
	tabs: Array,
	active_tab: String,
	on_select_tab: Callable,
	on_close: Callable,
	sheet_w: float = 1248.0,
	sheet_h: float = 560.0
) -> Dictionary:
	var backdrop := ColorRect.new()
	backdrop.color = Color(0.0, 0.0, 0.0, 0.58)
	backdrop.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	backdrop.mouse_filter = Control.MOUSE_FILTER_STOP
	# The page this is, for `kept_scrolls`.
	backdrop.set_meta("page", "%s|%s" % [hud_id, active_tab])
	var opened_frame := Engine.get_process_frames()
	backdrop.gui_input.connect(func(ev: InputEvent) -> void:
		if Engine.get_process_frames() - opened_frame <= 2:
			return
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			# First: a shade that is gone no longer stops the press, and it
			# would go on to the world behind.
			backdrop.accept_event()
			on_close.call()
	)

	var center := CenterContainer.new()
	center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	center.mouse_filter = Control.MOUSE_FILTER_PASS
	backdrop.add_child(center)

	var sheet := card_panel(Color(COL_BG_DARK, 0.985), COL_GOLD, 12, 16, 10, hud_id)
	FrameArt.dress(sheet, "window")
	sheet.custom_minimum_size = Vector2(sheet_w, sheet_h)
	sheet.mouse_filter = Control.MOUSE_FILTER_STOP
	center.add_child(sheet)

	var outer_v := VBoxContainer.new()
	outer_v.add_theme_constant_override("separation", 8)
	outer_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	outer_v.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sheet.add_child(outer_v)

	# Header
	var header := HBoxContainer.new()
	header.add_theme_constant_override("separation", 10)
	outer_v.add_child(header)

	var title_lbl := label(title_text, 17, COL_GOLD)
	header.add_child(title_lbl)

	var spacer := Control.new()
	spacer.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	spacer.mouse_filter = Control.MOUSE_FILTER_IGNORE
	header.add_child(spacer)
	# Where `MessageStrip` lies.
	backdrop.set_meta("title_gap", spacer)

	# Behind the gap: a narrow gap lends `MessageStrip` the title in front of it.
	var topic := str(bridge.guide_topic(hud_id, active_tab)) if bridge != null else ""
	if topic != "":
		header.add_child(GuidePage.key(topic, "%s.guide" % hud_id))

	var header_right := HBoxContainer.new()
	header_right.add_theme_constant_override("separation", 8)
	header.add_child(header_right)

	var close_btn := btn("✕ 关闭", "%s.close" % hud_id, "danger", 14, 40.0)
	close_btn.custom_minimum_size = Vector2(68, 40)
	close_btn.pressed.connect(on_close)
	header.add_child(close_btn)

	var sep := HSeparator.new()
	sep.modulate = Color(1, 1, 1, 0.25)
	outer_v.add_child(sep)

	var body := VBoxContainer.new()
	body.add_theme_constant_override("separation", 8)
	body.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	if tabs.is_empty():
		outer_v.add_child(body)
	else:
		var columns := HBoxContainer.new()
		columns.add_theme_constant_override("separation", 12)
		columns.size_flags_vertical = Control.SIZE_EXPAND_FILL
		outer_v.add_child(columns)
		columns.add_child(tab_rail(hud_id, tabs, active_tab, on_select_tab))
		columns.add_child(body)

	return {
		"root": backdrop,
		"sheet": sheet,
		"body": body,
		"header_right": header_right,
	}

static func extract_control_text(ctrl: Control) -> String:
	if ctrl is Button:
		return (ctrl as Button).text
	if ctrl is Label:
		return (ctrl as Label).text
	if ctrl is LineEdit:
		return (ctrl as LineEdit).text
	if ctrl is TextEdit:
		return (ctrl as TextEdit).text
	if ctrl is TextureRect:
		# E2E: which image is really on screen, "" while it loads.
		var tex := (ctrl as TextureRect).texture
		return "%dx%d" % [tex.get_width(), tex.get_height()] if tex != null else ""
	# Concatenate immediate/descendant Labels up to depth 3 for card/row containers
	var parts: PackedStringArray = []
	_collect_text(ctrl, parts, 0)
	return " ".join(parts)

static func _collect_text(node: Node, out: PackedStringArray, depth: int) -> void:
	if depth > 4:
		return
	if node is Label and (node as Control).is_visible_in_tree():
		var t := (node as Label).text.strip_edges()
		if t != "":
			out.append(t)
	elif node is Button and (node as Control).is_visible_in_tree() and depth > 0:
		var t := (node as Button).text.strip_edges()
		if t != "":
			out.append(t)
	for ch in node.get_children():
		_collect_text(ch, out, depth + 1)

static func _clip_to_scroll_ancestors(ctrl: Control, gr: Rect2) -> Rect2:
	var out := gr
	var cur: Node = ctrl.get_parent()
	while cur != null:
		if cur is ScrollContainer:
			var sc_rect := (cur as ScrollContainer).get_global_rect()
			out = out.intersection(sc_rect)
			if out.size.x <= 0.5 or out.size.y <= 0.5:
				return Rect2()
		cur = cur.get_parent()
	return out

static func export_hud_to_bridge(vp: Viewport) -> void:
	if bridge == null or vp == null:
		return
	if not bridge.is_e2e_active():
		layout_dirty = false
		return
	var cur_frame := Engine.get_process_frames()
	var final_xform: Transform2D = vp.get_final_transform()
	var rects_dict: Dictionary = {}
	var texts_dict := {}
	var dead_keys: Array = []
	var has_unsettled := false

	for k in hud_controls.keys():
		var c: Variant = hud_controls[k]
		if c == null or not is_instance_valid(c):
			dead_keys.append(k)
			continue
		var ctrl: Control = c
		if ctrl.is_queued_for_deletion():
			dead_keys.append(k)
			continue
		if not ctrl.is_inside_tree() or not ctrl.is_visible_in_tree():
			continue
		var tagged_frame := int(ctrl.get_meta("tagged_frame", 0))
		if cur_frame - tagged_frame < 1:
			has_unsettled = true
			var ks := str(k)
			if prev_hud_rects.has(k):
				rects_dict[k] = prev_hud_rects[k]
				texts_dict[ks] = extract_control_text(ctrl)
			continue
		# What hangs over the edge of the screen cannot be touched there.
		var gr: Rect2 = _clip_to_scroll_ancestors(ctrl, ctrl.get_global_rect()).intersection(vp.get_visible_rect())
		if gr.size.x < 8.0 or gr.size.y < 14.0:
			continue
		var p0: Vector2 = final_xform * gr.position
		var p1: Vector2 = final_xform * (gr.position + gr.size)
		var sx := snappedf(p0.x, 0.1)
		var sy := snappedf(p0.y, 0.1)
		var sw := snappedf(maxf(1.0, p1.x - p0.x), 0.1)
		var sh := snappedf(maxf(1.0, p1.y - p0.y), 0.1)
		rects_dict[k] = [sx, sy, sw, sh]
		texts_dict[str(k)] = extract_control_text(ctrl)

	for dk in dead_keys:
		hud_controls.erase(dk)
		input_controls.erase(dk)

	prev_hud_rects = rects_dict.duplicate()
	prev_hud_texts = texts_dict.duplicate()
	bridge.set_hud_layout(JSON.stringify(rects_dict), texts_dict)
	layout_dirty = has_unsettled
