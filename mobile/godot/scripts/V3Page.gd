class_name V3Page
extends RefCounted

## Draws a page of XLQY 3.0 as the shared core describes it
## (`v3_pages/page.rs`): lines, rows of choices, a list to pick from and cards
## with keys. Every key brings the command it sends; no rule lives here.

const TONES := {
	"text": UIKit.COL_TEXT,
	"muted": UIKit.COL_MUTED,
	"gold": UIKit.COL_GOLD,
	"good": UIKit.COL_JADE,
	"warn": Color(1.0, 0.72, 0.45),
	"bad": Color(1.0, 0.48, 0.42),
	# 凡 法 宝 仙 神
	"tier0": Color(0.82, 0.84, 0.86),
	"tier1": Color(0.48, 0.88, 0.50),
	"tier2": Color(0.45, 0.72, 1.0),
	"tier3": Color(0.82, 0.58, 1.0),
	"tier4": Color(1.0, 0.74, 0.30),
}
const KEY_H := 42.0
const LIST_W := 372.0
const ICON := Vector2(40, 40)
const STAGE := Vector2(420, 132)

var _close: Callable
var _open: Callable

static func tone(name: String) -> Color:
	return TONES.get(name, UIKit.COL_TEXT)

## The window with the page of `snap` in it, once it is there. `tabs` stand in
## the rail instead of the page's own when there are any.
func build(
	host: Control, snap: Dictionary, sheet_id: String, on_close: Callable, on_open_sheet: Callable,
	tabs: Array = [], active_tab: String = "", on_tab: Callable = Callable()
) -> Dictionary:
	UIKit.clear_children(host)
	_close = on_close
	_open = on_open_sheet
	var page := UIKit.dict(snap, "v3Page")
	# The page of the window before is still there for a moment.
	if UIKit.s(page, "sheet") != sheet_id:
		page = {}
	var own := tabs.is_empty()
	var sh := UIKit.make_sheet(
		"sheet.%s" % sheet_id,
		UIKit.s(page, "title", "正在读取…"),
		UIKit.arr(page, "tabs") if own else tabs,
		UIKit.s(page, "tab") if own else active_tab,
		(func(id: String) -> void: UIKit.act("v3_tab", id)) if own else on_tab,
		on_close
	)
	host.add_child(sh["root"])
	sh["page"] = page
	return sh

func fill(body: VBoxContainer, page: Dictionary) -> void:
	if page.get("stage") != null:
		body.add_child(_stage(UIKit.dict(page, "stage")))
	if page.get("wardrobeStage") != null:
		body.add_child(_wardrobe_stage(UIKit.dict(page, "wardrobeStage")))
	if page.get("wheel") != null:
		body.add_child(_wheel(page))
		return
	var picks: Variant = page.get("picks")
	if picks is Array:
		_choices(body, page)
		var split := PageKit.row(12)
		split.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(split)
		if not (picks as Array).is_empty():
			split.add_child(_pick_list(picks))
		var right := PageKit.list("v3.cards", 8)
		split.add_child(right[0])
		_lines(right[1], page)
		_cards(right[1], page)
	else:
		var all := PageKit.list("v3.page", 8)
		body.add_child(all[0])
		_lines(all[1], page)
		_choices(all[1], page)
		_cards(all[1], page)
	_cast(body, page)
	var foot := UIKit.arr(page, "foot")
	if not foot.is_empty():
		var row := _flow()
		row.alignment = FlowContainer.ALIGNMENT_END
		body.add_child(row)
		_keys(row, foot)

## A title as it looks when it is worn, with its lines beside it.
func _stage(stage: Dictionary) -> Control:
	var row := PageKit.row(12)
	UIKit.tag_hud(row, "v3.stage")
	row.add_child(TitleStage.new(UIKit.s(stage, "title"), UIKit.i(stage, "tier"), STAGE))
	var side := VBoxContainer.new()
	side.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	side.alignment = BoxContainer.ALIGNMENT_CENTER
	row.add_child(side)
	_lines(side, stage)
	return row

## Live animated sprite & aura preview stage for 「外观衣橱」 with ← / → rotation & confirm.
func _wardrobe_stage(stage: Dictionary) -> Control:
	var row := PageKit.row(12)
	UIKit.tag_hud(row, "v3.wardrobe_stage")
	var left := VBoxContainer.new()
	left.add_theme_constant_override("separation", 4)
	row.add_child(left)
	left.add_child(WardrobeStage.new(stage, Vector2(180, 134)))
	var rot_row := HBoxContainer.new()
	rot_row.alignment = BoxContainer.ALIGNMENT_CENTER
	rot_row.add_theme_constant_override("separation", 8)
	left.add_child(rot_row)
	var rot_keys := []
	if stage.get("rotLeft") is Dictionary:
		rot_keys.append(stage["rotLeft"])
	if stage.get("rotRight") is Dictionary:
		rot_keys.append(stage["rotRight"])
	_keys(rot_row, rot_keys)

	var side := VBoxContainer.new()
	side.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	side.alignment = BoxContainer.ALIGNMENT_CENTER
	side.add_theme_constant_override("separation", 6)
	row.add_child(side)
	_lines(side, stage)
	var action_keys := UIKit.arr(stage, "keys")
	if not action_keys.is_empty():
		var flow := _flow()
		side.add_child(flow)
		_keys(flow, action_keys)
	return row

## The ring of 万兽仙坛, with its lines and keys beside it.
func _wheel(page: Dictionary) -> Control:
	var row := PageKit.row(12)
	row.size_flags_vertical = Control.SIZE_EXPAND_FILL
	var ring := WheelStage.new(UIKit.dict(page, "wheel"))
	UIKit.tag_hud(ring, "v3.wheel")
	row.add_child(ring)
	var side := VBoxContainer.new()
	side.add_theme_constant_override("separation", 8)
	side.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(side)
	_lines(side, page)
	_keys(side, UIKit.arr(page, "foot"))
	return row

func _flow() -> HFlowContainer:
	var flow := HFlowContainer.new()
	flow.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	flow.add_theme_constant_override("h_separation", 6)
	flow.add_theme_constant_override("v_separation", 6)
	return flow

func _lines(to: Control, from: Dictionary) -> void:
	for line in UIKit.arr(from, "lines"):
		to.add_child(UIKit.wrap_label(UIKit.s(line, "text"), 13, tone(UIKit.s(line, "tone"))))

func _choices(to: Control, page: Dictionary) -> void:
	for choice in UIKit.arr(page, "choices"):
		var flow := _flow()
		var name := UIKit.s(choice, "label")
		if name != "":
			var lbl := UIKit.label(name, 13, UIKit.COL_MUTED)
			lbl.custom_minimum_size = Vector2(112, KEY_H)
			lbl.vertical_alignment = VERTICAL_ALIGNMENT_CENTER
			flow.add_child(lbl)
		_keys(flow, UIKit.arr(choice, "keys"))
		to.add_child(flow)

func _pick_list(picks: Array) -> Control:
	var list := PageKit.list("v3.picks", 5, LIST_W)
	var sc: ScrollContainer = list[0]
	for pick in picks:
		var data := UIKit.dict(pick, "key")
		var b := PageKit.row_button(
			"%s  %s" % [UIKit.s(data, "label"), UIKit.s(pick, "note")],
			UIKit.s(data, "id"), UIKit.s(data, "style") == "active", tone(UIKit.s(pick, "tone"))
		)
		if UIKit.s(pick, "icon") != "":
			UIKit.attach_btn_icon(b, UIKit.s(pick, "icon"), Vector2(26, 26), 38, UIKit.i(pick, "light"))
		b.pressed.connect(_press.bind(data))
		(list[1] as Control).add_child(b)
	return sc

func _cards(to: Control, page: Dictionary) -> void:
	var cards := UIKit.arr(page, "cards")
	if cards.is_empty():
		if UIKit.s(page, "empty") != "":
			to.add_child(UIKit.wrap_label(UIKit.s(page, "empty"), 14, UIKit.COL_MUTED, "v3.empty"))
		return
	var grid := GridContainer.new()
	grid.columns = UIKit.i(page, "columns", 1)
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 8)
	to.add_child(grid)
	for k in range(cards.size()):
		grid.add_child(_card(cards[k], k))

func _card(card: Dictionary, k: int) -> Control:
	var panel := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 10, 10, 8, "v3.card.%d" % k)
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	panel.mouse_filter = Control.MOUSE_FILTER_PASS
	var column := VBoxContainer.new()
	column.add_theme_constant_override("separation", 5)
	panel.add_child(column)
	var head := PageKit.row(8)
	column.add_child(head)
	if UIKit.s(card, "icon") != "":
		head.add_child(UIKit.async_icon(UIKit.s(card, "icon"), "", ICON, UIKit.i(card, "light")))
	head.add_child(UIKit.wrap_label(UIKit.s(card, "title"), 15, tone(UIKit.s(card, "tone"))))
	if UIKit.s(card, "badge") != "":
		head.add_child(UIKit.label(UIKit.s(card, "badge"), 13, tone(UIKit.s(card, "badgeTone"))))
	_lines(column, card)
	if card.get("bar") != null:
		column.add_child(UIKit.progress_bar(UIKit.f(card, "bar"), UIKit.COL_JADE))
	var keys := UIKit.arr(card, "keys")
	if not keys.is_empty():
		var flow := _flow()
		column.add_child(flow)
		_keys(flow, keys)
	return panel

## A bar that fills by itself while the core waits.
func _cast(to: Control, page: Dictionary) -> void:
	if page.get("castSecs") == null:
		return
	to.add_child(UIKit.label(UIKit.s(page, "castText"), 13, UIKit.COL_GOLD, "v3.cast"))
	var bar := UIKit.progress_bar(0.0, UIKit.COL_GOLD, 12.0)
	to.add_child(bar)
	bar.create_tween().tween_property(bar, "value", 100.0, UIKit.f(page, "castSecs"))

func _keys(to: Control, keys: Array) -> void:
	for data in keys:
		var b := UIKit.btn(UIKit.s(data, "label"), UIKit.s(data, "id"), UIKit.s(data, "style"), 13, KEY_H)
		b.mouse_filter = Control.MOUSE_FILTER_PASS
		b.disabled = UIKit.b(data, "off")
		b.pressed.connect(_press.bind(data))
		to.add_child(b)

func _press(data: Dictionary) -> void:
	_act_v3(UIKit.s(data, "verb"), UIKit.s(data, "arg"), UIKit.i(data, "a"))
	match UIKit.s(data, "sheet"):
		"":
			pass
		"close":
			_close.call()
		var sheet:
			_open.call(sheet)

## Static verb dispatch for keys emitted by Rust `v3_pages/*.rs`.
static func _act_v3(verb: String, arg: String, a: int) -> void:
	match verb:
		"v3_tab": UIKit.act("v3_tab", arg, a)
		"v3_open": UIKit.act("v3_open", arg, a)
		"v3_refresh": UIKit.act("v3_refresh", arg, a)
		"farm_filter": UIKit.act("farm_filter", arg, a)
		"farm_travel": UIKit.act("farm_travel", arg, a)
		"farm_tide_walk": UIKit.act("farm_tide_walk", arg, a)
		"tower_challenge": UIKit.act("tower_challenge", arg, a)
		"realm_travel": UIKit.act("realm_travel", arg, a)
		"realm_travel_timed": UIKit.act("realm_travel_timed", arg, a)
		"gacha_pull": UIKit.act("gacha_pull", arg, a)
		"gacha_pull_ten": UIKit.act("gacha_pull_ten", arg, a)
		"gacha_next": UIKit.act("gacha_next", arg, a)
		"gacha_card": UIKit.act("gacha_card", arg, a)
		"gacha_quick": UIKit.act("gacha_quick", arg, a)
		"title_filter": UIKit.act("title_filter", arg, a)
		"title_owned": UIKit.act("title_owned", arg, a)
		"title_show": UIKit.act("title_show", arg, a)
		"title_wear": UIKit.act("title_wear", arg, a)
		"title_hide": UIKit.act("title_hide", arg, a)
		"wardrobe_cat": UIKit.act("wardrobe_cat", arg, a)
		"wardrobe_pet_filter": UIKit.act("wardrobe_pet_filter", arg, a)
		"wardrobe_pet_page": UIKit.act("wardrobe_pet_page", arg, a)
		"wardrobe_preview": UIKit.act("wardrobe_preview", arg, a)
		"wardrobe_dir": UIKit.act("wardrobe_dir", arg, a)
		"wardrobe_reset_preview": UIKit.act("wardrobe_reset_preview", arg, a)
		"wardrobe_confirm": UIKit.act("wardrobe_confirm", arg, a)
		"wardrobe_apply": UIKit.act("wardrobe_apply", arg, a)
		"wardrobe_unlock": UIKit.act("wardrobe_unlock", arg, a)
		"revert_body": UIKit.act("revert_body", arg, a)
		"bag_recycle_all": UIKit.act("bag_recycle_all", arg, a)
		"bag_recycle_slot": UIKit.act("bag_recycle_slot", arg, a)
		"filter_edit": UIKit.act("filter_edit", arg, a)
		"filter_save": UIKit.act("filter_save", arg, a)
		"filter_save_recycle": UIKit.act("filter_save_recycle", arg, a)
		"forge_pick": UIKit.act("forge_pick", arg, a)
		"forge_goal": UIKit.act("forge_goal", arg, a)
		"forge_once": UIKit.act("forge_once", arg, a)
		"forge_run": UIKit.act("forge_run", arg, a)
		"forge_stop": UIKit.act("forge_stop", arg, a)
		"forge_owned": UIKit.act("forge_owned", arg, a)
		"forge_inlay": UIKit.act("forge_inlay", arg, a)
		"forge_enchant": UIKit.act("forge_enchant", arg, a)
		"forge_upgrade": UIKit.act("forge_upgrade", arg, a)
		"pet_filter": UIKit.act("pet_filter", arg, a)
		"pet_aptitude": UIKit.act("pet_aptitude", arg, a)
		"pet_spirit_revive": UIKit.act("pet_spirit_revive", arg, a)
		"pet_spring": UIKit.act("pet_spring", arg, a)
		"mount_tier": UIKit.act("mount_tier", arg, a)
		"purify_family": UIKit.act("purify_family", arg, a)
		"purify": UIKit.act("purify", arg, a)
		"alchemy_track": UIKit.act("alchemy_track", arg, a)
		"alchemy_make": UIKit.act("alchemy_make", arg, a)
		"repair_with_kits": UIKit.act("repair_with_kits", arg, a)
		"workshop_source": UIKit.act("workshop_source", arg, a)
		"chat_show": UIKit.act("chat_show", arg, a)
		_:
			push_error("V3Page: unknown verb '%s'" % verb)
