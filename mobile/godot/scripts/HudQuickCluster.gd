class_name HudQuickCluster
extends RefCounted

## Bottom-right HUD cluster owned by `OuterHud`: skill wheel, quick-item slots,
## the 12-entry `more_popover` window grid, and contextual pickup/talk keys.

const QUICK_ITEMS := 5
const KEY_D := 62.0

var wheel: SkillWheel = null
var more_btn: RoundButton = null
var more_popover: Control = null
var item_btn: RoundButton = null
var autoplay_btn: RoundButton = null
var pickup_btn: Button = null
var talk_btn: Button = null
var talk_cycle_btn: Button = null
var pot_btns: Array[Button] = []

var has_quick_item := false
var talk_idx: int = 0
var active_pickup_id: String = ""
var active_talk_id: String = ""
var active_pot_slots: Array[int] = [0, 1, 2, 3, 4]

func build(hud: OuterHud, aim: AimPad) -> void:
	wheel = SkillWheel.new()
	wheel.anchor_left = 1.0
	wheel.anchor_right = 1.0
	wheel.anchor_top = 1.0
	wheel.anchor_bottom = 1.0
	wheel.offset_left = -14 - SkillWheel.WHEEL_SIZE.x
	wheel.offset_right = -14
	wheel.offset_top = -20 - SkillWheel.WHEEL_SIZE.y
	wheel.offset_bottom = -20
	hud.add_child(wheel)
	wheel.build()
	wheel.open_skills_requested.connect(func() -> void: hud.request_sheet.emit("skills"))
	aim.build(wheel, hud)
	hud._register_movable("jump", aim.jump_btn)
	hud._register_movable("companion", aim.companion_btn)
	var wheel_keys := wheel.movables()
	for k in wheel_keys.keys():
		hud._register_movable(k, wheel_keys[k])

	# Four keys above the wheel: 背包 | 切换, 手动/自动 | the first quick item
	var bag_btn := hud._window_key("bag", "背包", "menu.inventory", "bag", KEY_D)
	bag_btn.set_center(Vector2(319, 17))
	wheel.add_child(bag_btn)
	hud._register_movable("bag", bag_btn)
	more_btn = RoundButton.new().setup(KEY_D, "", "menu.more", false, 14).with_glyph("clover")
	more_btn.set_center(Vector2(394, 17))
	more_btn.pressed.connect(func() -> void: hud.toggle_more_requested.emit())
	wheel.add_child(more_btn)
	hud._register_movable("switch", more_btn)
	autoplay_btn = RoundButton.new().setup(KEY_D, "手动", "hud.autoplay", false, 14).with_glyph("hand")
	autoplay_btn.set_center(Vector2(319, 90))
	autoplay_btn.pressed.connect(func() -> void: UIKit.act("autoplay"))
	wheel.add_child(autoplay_btn)
	hud._register_movable("autoplay", autoplay_btn)

	# 切换 puts these in the place of 攻击 and the skills
	more_popover = Control.new()
	more_popover.position = Vector2(150, 132)
	more_popover.size = Vector2(278, 202)
	more_popover.mouse_filter = Control.MOUSE_FILTER_IGNORE
	more_popover.visible = false
	UIKit.tag_hud(more_popover, "hud.more_popover")
	wheel.add_child(more_popover)
	var entries := [
		["character", "角色", "menu.character", "person"],
		["skills", "武学", "menu.skill", "book"],
		["tasks", "任务", "menu.task", "scroll"],
		["assistant", "助手", "more.assistant", "gourd"],
		["guild", "帮派", "more.guild", "flag"],
		["social", "社交", "more.social", "people"],
		["craft", "工坊", "more.craft", "hammer"],
		["vault", "百宝囊", "more.vault", "bag", "bag-many"],
		["farm", "打宝", "more.farm", "swords", "chest"],
		["altar", "仙坛", "more.altar", "paw", "altar"],
		["log", "日志", "more.log", "list"],
		["settings", "设置", "more.settings", "gear"],
	]
	for k in range(entries.size()):
		var e: Array = entries[k]
		var ek := hud._window_key(e[0], e[1], e[2], e[3], KEY_D)
		if e.size() > 4:
			ek.picture = e[4]
		ek.set_center(Vector2(34 + 70 * (k % 4), 33 + 68 * (k / 4)))
		more_popover.add_child(ek)

	# Quick items after the first (top-left of the wheel box)
	var pots_row := GridContainer.new()
	pots_row.columns = 3
	pots_row.position = Vector2(6, 10)
	pots_row.add_theme_constant_override("h_separation", 6)
	pots_row.add_theme_constant_override("v_separation", 6)
	pots_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	wheel.add_child(pots_row)
	hud._register_movable("items", pots_row)

	pot_btns.clear()
	for pi in range(QUICK_ITEMS):
		if pi == 0:
			item_btn = RoundButton.new().setup(KEY_D, "", "hud.item.0", false, 13).with_glyph("potion")
			item_btn.set_center(Vector2(394, 90))
			item_btn.pressed.connect(func() -> void:
				if has_quick_item:
					UIKit.act("quick_item", "", active_pot_slots[0])
				else:
					hud.request_sheet.emit("bag")
			)
			wheel.add_child(item_btn)
			hud._register_movable("item", item_btn)
			pot_btns.append(item_btn)
			continue
		var pb := UIKit.btn("", "hud.item.%d" % pi, "default", 13, 48.0)
		pb.custom_minimum_size = Vector2(58, 48)
		pb.visible = false
		var ptr := TextureRect.new()
		ptr.name = "SlotIcon"
		ptr.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
		ptr.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		ptr.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		ptr.mouse_filter = Control.MOUSE_FILTER_IGNORE
		ptr.modulate = Color(1.0, 1.0, 1.0, 0.42)
		pb.add_child(ptr)
		var cap_pi := pi
		pb.pressed.connect(func() -> void:
			UIKit.act("quick_item", "", active_pot_slots[cap_pi])
		)
		pots_row.add_child(pb)
		pot_btns.append(pb)

	# Contextual Pickup & Talk (left of the wheel, clear of the arcs)
	var ctx_col := VBoxContainer.new()
	ctx_col.position = Vector2(-176, 74)
	ctx_col.add_theme_constant_override("separation", 6)
	ctx_col.mouse_filter = Control.MOUSE_FILTER_IGNORE
	wheel.add_child(ctx_col)
	hud._register_movable("context", ctx_col)

	pickup_btn = UIKit.btn("✨ 拾取", "hud.pickup", "gold", 15, 48.0)
	pickup_btn.visible = false
	pickup_btn.pressed.connect(func() -> void:
		if active_pickup_id != "":
			UIKit.act("interact", active_pickup_id)
	)
	ctx_col.add_child(pickup_btn)

	var talk_row := HBoxContainer.new()
	talk_row.add_theme_constant_override("separation", 6)
	talk_row.mouse_filter = Control.MOUSE_FILTER_IGNORE
	ctx_col.add_child(talk_row)

	talk_btn = UIKit.btn("💬 对话", "hud.talk", "jade", 15, 48.0)
	talk_btn.visible = false
	talk_btn.pressed.connect(func() -> void:
		if active_talk_id != "":
			UIKit.act("interact", active_talk_id)
	)
	talk_row.add_child(talk_btn)

	talk_cycle_btn = UIKit.btn("换", "hud.talk_cycle", "default", 14, 48.0)
	talk_cycle_btn.custom_minimum_size = Vector2(48, 48)
	talk_cycle_btn.visible = false
	talk_cycle_btn.pressed.connect(func() -> void:
		talk_idx += 1
		if not hud.last_snap.is_empty():
			hud.sync_hud(hud.last_snap, hud.active_sheet_name)
		UIKit.mark_dirty()
	)
	talk_row.add_child(talk_cycle_btn)

func set_more_open(v: bool) -> void:
	if more_popover != null:
		more_popover.visible = v
		wheel.set_menu_open(v)
		more_btn.gold = v
		more_btn.queue_redraw()

## A key with words: its painted picture, or `sign` without one.
static func _name_key(key: Button, picture: String, sign: String, words: String) -> void:
	key.icon = KeyPicture.find(picture)
	key.add_theme_constant_override("icon_max_width", 34)
	key.text = words if key.icon != null else "%s %s" % [sign, words]

func sync_interact(snap: Dictionary) -> void:
	var inter := UIKit.dict(snap, "interact")
	var pick_d := UIKit.dict(inter, "pickup")
	var has_pick := not pick_d.is_empty()
	if pickup_btn.visible != has_pick:
		pickup_btn.visible = has_pick
		UIKit.mark_dirty()
	if has_pick:
		active_pickup_id = UIKit.s(pick_d, "id")
		_name_key(pickup_btn, "pickup", "✨", "拾取 %s" % UIKit.s(pick_d, "name").substr(0, 4))
	else:
		active_pickup_id = ""

	var talks := UIKit.arr(inter, "talk")
	var has_talk := not talks.is_empty()
	if talk_btn.visible != has_talk:
		talk_btn.visible = has_talk
		UIKit.mark_dirty()
	talk_cycle_btn.visible = talks.size() > 1
	if has_talk:
		var t_entry: Dictionary = talks[talk_idx % talks.size()]
		active_talk_id = UIKit.s(t_entry, "id")
		_name_key(talk_btn, "talk", "💬", "%s·%s" % [UIKit.s(t_entry, "label", "对话"), UIKit.s(t_entry, "name").substr(0, 4)])
	else:
		active_talk_id = ""

func sync_quick_keys(snap: Dictionary, bridge: Node) -> void:
	# Quick Items (`hud.item.<slot>`)
	var q_items := UIKit.arr(snap, "quickItems")
	var occ: Array = []
	for idx in range(q_items.size()):
		if typeof(q_items[idx]) == TYPE_DICTIONARY:
			occ.append({"slot": idx, "it": q_items[idx]})
	has_quick_item = not occ.is_empty()
	if has_quick_item:
		active_pot_slots[0] = occ[0]["slot"]
		var first: Dictionary = occ[0]["it"]
		UIKit.tag_hud(item_btn, "hud.item.%d" % active_pot_slots[0])
		item_btn.text = "×%d" % UIKit.i(first, "qty", 1)
		item_btn.show_icon(UIKit.s(first, "icon"))
	else:
		UIKit.tag_hud(item_btn, "hud.item.none")
		item_btn.text = ""
		item_btn.show_icon("")
	item_btn.queue_redraw()
	for pi in range(1, QUICK_ITEMS):
		var pb := pot_btns[pi]
		var ptr := pb.get_node_or_null("SlotIcon") as TextureRect
		if pi < occ.size():
			var sl: int = occ[pi]["slot"]
			var it_d: Dictionary = occ[pi]["it"]
			active_pot_slots[pi] = sl
			UIKit.tag_hud(pb, "hud.item.%d" % sl)
			pb.text = "%s\n×%d" % [UIKit.s(it_d, "name").substr(0, 2), UIKit.i(it_d, "qty", 1)]
			if ptr != null and bridge != null:
				var ic_ref := UIKit.s(it_d, "icon")
				ptr.texture = bridge.get_texture(ic_ref) if ic_ref != "" else null
				if ptr.texture == null and ic_ref != "":
					UIKit.load_texture(ptr, ic_ref, func(_tex: Texture2D) -> void: pass)
			if not pb.visible:
				pb.visible = true
				UIKit.mark_dirty()
		else:
			if ptr != null:
				ptr.texture = null
			if pb.visible:
				pb.visible = false
				UIKit.mark_dirty()

	# Quick Skills (`hud.skill.0..3`, round keys with cooldown sweeps)
	wheel.sync_skills(UIKit.arr(snap, "quickSkills"))
