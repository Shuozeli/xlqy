class_name HudStatus
extends VBoxContainer
## Top-left column of the in-game HUD: the hero card (portrait, level, life,
## mana, stamina and rage with their numbers), running effects with a
## countdown, the current goal (`HudTracker`), the carried pet and the team.
## The experience bar is built here too, and lies along the bottom of the
## screen. Data: `hero` and `hud` snapshot sections.

signal request_sheet(sheet_name: Variant)

const WIDTH := 250.0
const BAR_H := 16.0
const PORTRAIT := Vector2(54, 64)
## The painted frame lies around the portrait.
const PORTRAIT_RIM := 3
const BAR_TEXT := 13
const BUFF_SIZE := 30.0
## Further ones start a new row; the strip runs past the column on the right.
const BUFFS_PER_ROW := 14
const TEAM_ROWS := 5

var bridge: Node = null
var bars: Dictionary = {}
var name_lbl: Label = null
var lv_lbl: Label = null
var pk_lbl: Label = null
var power_btn: Button = null
var revert_body_btn: Button = null
var state_lbl: Label = null
var buff_row: Control = null
var buff_grid: GridContainer = null
var buff_cells: Array[Control] = []
var buff_hint: PanelContainer = null
var buff_hint_lbl: Label = null
var pet_card: PanelContainer = null
var pet_lbl: Label = null
var pet_transmog_lbl: Label = null
var team_box: GridContainer = null
var portrait: TextureRect = null
var portrait_uri := ""
var tracker: HudTracker = null
var team_rows: Array[Button] = []
var hint_open := false

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_theme_constant_override("separation", 5)
	custom_minimum_size = Vector2(WIDTH, 0)

## A bar with its numbers written on it, as on the desktop.
func _bar(key: String, col: Color, liquid: String) -> ProgressBar:
	var pb := UIKit.progress_bar(0, col, BAR_H)
	FrameArt.dress_bar(pb, liquid)
	var lbl := Label.new()
	lbl.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	lbl.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	# The line is higher than the bar: over it on both sides, not only below.
	lbl.grow_vertical = Control.GROW_DIRECTION_BOTH
	lbl.add_theme_font_size_override("font_size", BAR_TEXT)
	lbl.add_theme_color_override("font_color", Color.WHITE)
	lbl.add_theme_color_override("font_outline_color", Color(0, 0, 0, 0.9))
	lbl.add_theme_constant_override("outline_size", 4)
	lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	UIKit.tag_hud(lbl, "hud.hero.%s" % key)
	pb.add_child(lbl)
	bars[key] = {"bar": pb, "lbl": lbl}
	return pb

func _set_bar(key: String, text: String, fraction: float) -> void:
	var entry: Dictionary = bars[key]
	(entry["bar"] as ProgressBar).value = clampf(fraction * 100.0, 0.0, 100.0)
	(entry["lbl"] as Label).text = text

func _set_pair(key: String, title: String, pair: Array) -> void:
	if pair.size() < 2:
		return
	var total := float(pair[1])
	_set_bar(
		key,
		"%s %d/%d" % [title, int(pair[0]), int(pair[1])],
		float(pair[0]) / total if total > 0.0 else 0.0
	)

func build() -> void:
	var card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 10, 8, 6, "hud.hero")
	FrameArt.dress(card, "panel")
	card.gui_input.connect(_open_on_tap.bind(card, "character"))
	add_child(card)
	var sides := HBoxContainer.new()
	sides.add_theme_constant_override("separation", 7)
	sides.mouse_filter = Control.MOUSE_FILTER_IGNORE
	card.add_child(sides)
	sides.add_child(_portrait())
	var rows := VBoxContainer.new()
	rows.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rows.add_theme_constant_override("separation", 2)
	rows.mouse_filter = Control.MOUSE_FILTER_IGNORE
	sides.add_child(rows)

	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 6)
	head.mouse_filter = Control.MOUSE_FILTER_IGNORE
	name_lbl = UIKit.label("侠客", 12, UIKit.COL_TEXT)
	name_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	name_lbl.clip_text = true
	state_lbl = UIKit.label("", 11, UIKit.COL_DANGER, "hud.hero.state")
	pk_lbl = UIKit.label("和平", 11, UIKit.COL_GOLD)
	for lbl in [name_lbl, state_lbl, pk_lbl]:
		lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
		head.add_child(lbl)
	rows.add_child(head)
	rows.add_child(_bar("hp", Color(0.80, 0.20, 0.18), "red"))
	rows.add_child(_bar("mp", Color(0.18, 0.44, 0.84), "blue"))
	var half := HBoxContainer.new()
	half.add_theme_constant_override("separation", 4)
	half.mouse_filter = Control.MOUSE_FILTER_IGNORE
	half.add_child(_bar("thew", Color(0.20, 0.56, 0.26), "green"))
	half.add_child(_bar("dander", Color(0.78, 0.42, 0.10), "orange"))
	rows.add_child(half)

	# 综合战力, and the way to 打宝指南 as the emblem on the desktop.
	power_btn = UIKit.btn("", "hud.power", "subtle", 13, 38.0)
	power_btn.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	power_btn.add_theme_color_override("font_color", UIKit.COL_GOLD)
	power_btn.visible = false
	power_btn.pressed.connect(func() -> void: request_sheet.emit("farm"))
	add_child(power_btn)

	revert_body_btn = UIKit.btn("解除变身", "hud.revert_body", "subtle", 13, 34.0)
	revert_body_btn.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	revert_body_btn.add_theme_color_override("font_color", UIKit.COL_GOLD)
	revert_body_btn.visible = false
	revert_body_btn.pressed.connect(func() -> void: UIKit.act("revert_body"))
	add_child(revert_body_btn)

	# The column only gets the strip's height, so that it keeps its width.
	buff_row = Control.new()
	buff_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	buff_row.visible = false
	buff_grid = GridContainer.new()
	buff_grid.columns = BUFFS_PER_ROW
	buff_grid.add_theme_constant_override("h_separation", 4)
	buff_grid.add_theme_constant_override("v_separation", 4)
	UIKit.tag_hud(buff_grid, "hud.buffs")
	buff_row.add_child(buff_grid)
	buff_grid.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			hint_open = not hint_open
			buff_hint.visible = hint_open
			buff_grid.accept_event()
			UIKit.mark_dirty()
	)
	add_child(buff_row)

	tracker = HudTracker.new()
	tracker.request_sheet.connect(func(v: Variant) -> void: request_sheet.emit(v))
	add_child(tracker)

	pet_card = UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 8, 8, 4, "hud.pet")
	FrameArt.dress(pet_card, "panel")
	pet_card.visible = false
	pet_card.gui_input.connect(_open_on_tap.bind(pet_card, "bag"))
	add_child(pet_card)
	var pet_rows := VBoxContainer.new()
	pet_rows.add_theme_constant_override("separation", 2)
	pet_rows.mouse_filter = Control.MOUSE_FILTER_IGNORE
	pet_card.add_child(pet_rows)
	pet_lbl = UIKit.label("", 11, UIKit.COL_TEXT)
	pet_lbl.clip_text = true
	pet_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	pet_rows.add_child(pet_lbl)
	pet_transmog_lbl = UIKit.label("", 10, Color(0.93, 0.78, 1.0), "hud.pet.transmog")
	pet_transmog_lbl.clip_text = true
	pet_transmog_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	pet_transmog_lbl.visible = false
	pet_rows.add_child(pet_transmog_lbl)
	pet_rows.add_child(_bar("pet", Color(0.72, 0.24, 0.40), "pink"))

	team_box = GridContainer.new()
	team_box.columns = 2
	team_box.add_theme_constant_override("h_separation", 4)
	team_box.add_theme_constant_override("v_separation", 3)
	team_box.mouse_filter = Control.MOUSE_FILTER_IGNORE
	team_box.visible = false
	add_child(team_box)
	for i in range(TEAM_ROWS):
		team_rows.append(_team_row(i))

	# Floats beside the column, so opening it moves nothing.
	buff_hint = UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 8, 10, 8, "hud.buffs.hint")
	buff_hint.top_level = true
	buff_hint.visible = false
	buff_hint.mouse_filter = Control.MOUSE_FILTER_IGNORE
	buff_hint_lbl = UIKit.label("", 11)
	buff_hint.add_child(buff_hint_lbl)
	add_child(buff_hint)

func _portrait() -> Control:
	var frame := Control.new()
	frame.custom_minimum_size = PORTRAIT
	frame.mouse_filter = Control.MOUSE_FILTER_IGNORE
	portrait = TextureRect.new()
	portrait.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	portrait.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	portrait.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	portrait.mouse_filter = Control.MOUSE_FILTER_IGNORE
	frame.add_child(portrait)
	var rim := TextureRect.new()
	rim.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT, Control.PRESET_MODE_MINSIZE, -PORTRAIT_RIM)
	rim.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	rim.mouse_filter = Control.MOUSE_FILTER_IGNORE
	frame.add_child(rim)
	FrameArt.when_ready("portrait", func(picture: Texture2D) -> void: rim.texture = picture)
	lv_lbl = UIKit.label("1级", 11, UIKit.COL_GOLD)
	lv_lbl.set_anchors_and_offsets_preset(Control.PRESET_BOTTOM_WIDE)
	lv_lbl.grow_vertical = Control.GROW_DIRECTION_BEGIN
	lv_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	lv_lbl.add_theme_color_override("font_outline_color", Color.BLACK)
	lv_lbl.add_theme_constant_override("outline_size", 5)
	lv_lbl.mouse_filter = Control.MOUSE_FILTER_IGNORE
	frame.add_child(lv_lbl)
	return frame

func _sync_portrait(uri: String) -> void:
	if uri == portrait_uri:
		return
	portrait_uri = uri
	portrait.texture = null
	if uri != "":
		UIKit.load_texture(portrait, uri, func(_tex: Texture2D) -> void: pass)

func build_exp_bar() -> Control:
	var bar := _bar("exp", Color(0.62, 0.48, 0.16), "gold")
	bar.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return bar

func _open_on_tap(ev: InputEvent, from: Control, sheet: String) -> void:
	if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
		request_sheet.emit(sheet)
		from.accept_event()

func _buff_cell() -> Control:
	var cell := TextureRect.new()
	cell.custom_minimum_size = Vector2(BUFF_SIZE, BUFF_SIZE)
	cell.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	cell.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	cell.mouse_filter = Control.MOUSE_FILTER_IGNORE
	var secs := Label.new()
	secs.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	secs.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	secs.vertical_alignment = VERTICAL_ALIGNMENT_BOTTOM
	secs.add_theme_font_size_override("font_size", BAR_TEXT)
	secs.add_theme_color_override("font_color", Color(0.45, 1.0, 0.45))
	secs.add_theme_color_override("font_outline_color", Color.BLACK)
	secs.add_theme_constant_override("outline_size", 4)
	secs.mouse_filter = Control.MOUSE_FILTER_IGNORE
	cell.add_child(secs)
	cell.visible = false
	buff_grid.add_child(cell)
	return cell

## `95`, `12分`, `3时`: the cell is three digits wide.
static func short_time(secs: int) -> String:
	if secs < 100:
		return str(secs)
	if secs < 3600:
		return "%d分" % int(secs / 60.0)
	return "%d时" % int(secs / 3600.0)

func _team_row(index: int) -> Button:
	var row := UIKit.btn("", "hud.team.%d" % index, "subtle", 13, 36.0)
	row.custom_minimum_size = Vector2((WIDTH - 4.0) * 0.5, 26)
	row.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
	row.clip_text = true
	row.alignment = HORIZONTAL_ALIGNMENT_LEFT
	row.add_theme_font_size_override("font_size", 14)
	for st in ["normal", "hover", "pressed", "focus"]:
		var sb := (row.get_theme_stylebox(st) as StyleBoxFlat).duplicate() as StyleBoxFlat
		sb.content_margin_top = 1
		sb.content_margin_bottom = 7
		row.add_theme_stylebox_override(st, sb)
	row.pressed.connect(func() -> void:
		var at := row.get_global_rect()
		# In window pixels, like the place of a tap on the world.
		var beside := Vector2(at.end.x, at.get_center().y) * row.get_window().content_scale_factor
		UIKit.act("player_menu_team", row.text, int(beside.x), int(beside.y))
	)
	var life := UIKit.progress_bar(100, Color(0.88, 0.24, 0.22), 5.0)
	FrameArt.fill_bar(life, "red")
	life.name = "Life"
	life.anchor_top = 1.0
	life.anchor_bottom = 1.0
	life.anchor_right = 1.0
	life.offset_left = 6
	life.offset_right = -6
	life.offset_top = -7
	life.offset_bottom = -2
	row.add_child(life)
	# The desktop shows the profession as a portrait behind the row.
	var prof := UIKit.label("", 12, UIKit.COL_MUTED)
	prof.name = "Prof"
	prof.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	prof.offset_right = -7
	prof.offset_bottom = -7
	prof.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
	prof.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
	prof.mouse_filter = Control.MOUSE_FILTER_IGNORE
	row.add_child(prof)
	row.visible = false
	team_box.add_child(row)
	return row

func sync_power(v3: Dictionary) -> void:
	var power := UIKit.s(v3, "power")
	if power_btn.visible != (power != ""):
		power_btn.visible = power != ""
		UIKit.mark_dirty()
	if power != "":
		power_btn.text = "战力 %s · %s" % [power, UIKit.s(v3, "realm")]

func sync(hero: Dictionary, hud: Dictionary) -> void:
	if not hero.is_empty():
		lv_lbl.text = "%d级" % UIKit.i(hero, "level", 1)
		_sync_portrait(UIKit.s(hero, "portraitUri"))
		name_lbl.text = UIKit.s(hero, "name", "侠客")
		var pk := UIKit.i(hero, "pkMode", 0)
		var feud_lock_ms := UIKit.i(hero, "feudLockMs", 0)
		if pk == 2 and feud_lock_ms > 0:
			var total_mins := int((feud_lock_ms + 59999) / 60000)
			var hrs := int(total_mins / 60)
			var mins := total_mins % 60
			pk_lbl.text = "仇杀(%d:%02d)" % [hrs, mins]
		else:
			pk_lbl.text = "切磋" if pk == 1 else ("仇杀" if pk == 2 else "和平")
		UIKit.tint(pk_lbl, "font_color", UIKit.COL_GOLD if pk == 0 else UIKit.COL_DANGER)
		_set_pair("hp", "生命", UIKit.arr(hero, "hp"))
		_set_pair("mp", "内力", UIKit.arr(hero, "mp"))
		_set_pair("thew", "体", UIKit.arr(hero, "thew"))
		_set_pair("dander", "怒", UIKit.arr(hero, "dander"))
		var control := UIKit.s(hud, "control")
		if control == "" and UIKit.b(hero, "dead"):
			control = "死亡"
		state_lbl.text = control
		var transformed := UIKit.b(hero, "bodyTransformed", false)
		if revert_body_btn.visible != transformed:
			revert_body_btn.visible = transformed
			UIKit.mark_dirty()
	if hud.is_empty():
		return

	var ex := UIKit.arr(hud, "exp")
	if ex.size() >= 2:
		_set_bar(
			"exp",
			"经验 %d/%d  %s" % [int(ex[0]), int(ex[1]), UIKit.s(hero, "expLabel")],
			UIKit.f(hero, "expPct") / 100.0
		)
	_sync_buffs(UIKit.arr(hud, "buffs"))
	_sync_pet(UIKit.dict(hud, "pet"))
	_sync_team(UIKit.arr(hud, "team"))
	# The leader's name is gold in the team list; the own row is this card.
	UIKit.tint(name_lbl, "font_color", UIKit.COL_GOLD if UIKit.b(hud, "leads") else UIKit.COL_TEXT)

func _sync_buffs(buffs: Array) -> void:
	_show(buff_row, not buffs.is_empty())
	while buff_cells.size() < buffs.size():
		buff_cells.append(_buff_cell())
	var rows := ceili(float(buffs.size()) / BUFFS_PER_ROW)
	buff_row.custom_minimum_size.y = maxf(0.0, rows * (BUFF_SIZE + 4.0) - 4.0)
	for i in range(buff_cells.size()):
		var cell := buff_cells[i] as TextureRect
		cell.visible = i < buffs.size()
		if not cell.visible:
			continue
		var buff: Dictionary = buffs[i]
		cell.texture = bridge.get_texture(UIKit.s(buff, "id")) if bridge != null else null
		(cell.get_child(0) as Label).text = short_time(UIKit.i(buff, "secs"))
	buff_grid.reset_size()
	if buffs.is_empty():
		hint_open = false
	buff_hint.visible = hint_open
	if hint_open:
		var text := PackedStringArray()
		for buff in buffs:
			text.append("%s（剩 %d 秒）" % ["\n".join(UIKit.arr(buff, "hint")), UIKit.i(buff, "secs")])
		buff_hint_lbl.text = "\n\n".join(text)
		buff_hint.reset_size()
		buff_hint.global_position = buff_row.global_position + Vector2(WIDTH + 8.0, buff_row.size.y + 4.0)

func _sync_pet(pet: Dictionary) -> void:
	_show(pet_card, not pet.is_empty())
	if pet.is_empty():
		return
	# Loyalty is not for the screen while fighting: the pet's details show it.
	pet_lbl.text = "%s  %d级" % [UIKit.s(pet, "name"), UIKit.i(pet, "level")]
	var transmog_tag := UIKit.s(pet, "transmogTag")
	pet_transmog_lbl.text = transmog_tag
	_show(pet_transmog_lbl, transmog_tag != "")
	_set_pair("pet", "生命", UIKit.arr(pet, "life"))

func _sync_team(team: Array) -> void:
	# The open daily list needs the room down to the stick.
	_show(team_box, not team.is_empty() and not tracker.daily_open())
	for i in range(TEAM_ROWS):
		var row := team_rows[i]
		_show(row, i < team.size())
		if not row.visible:
			continue
		var mate: Dictionary = team[i]
		row.text = UIKit.s(mate, "name")
		(row.get_node("Prof") as Label).text = UIKit.s(mate, "prof")
		var color := UIKit.COL_GOLD if UIKit.b(mate, "leader") else UIKit.COL_TEXT
		UIKit.tint(row, "font_color", UIKit.COL_MUTED if UIKit.b(mate, "offline") else color)
		(row.get_node("Life") as ProgressBar).value = UIKit.f(mate, "hpPct", 100.0)

func _show(ctrl: Control, v: bool) -> void:
	if ctrl.visible != v:
		ctrl.visible = v
		UIKit.mark_dirty()
