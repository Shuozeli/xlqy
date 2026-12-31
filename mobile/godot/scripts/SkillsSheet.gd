class_name SkillsSheet
extends RefCounted

## 门派绝学 · 武功秘籍 sheet: skill pages, descriptions, quickbar F1–F10 binding, upgrade & cast.

var page: int = 0
var sel_id: String = ""

func open() -> void:
	page = 0
	sel_id = ""

static func _unlearned(level: int) -> String:
	return "%d级可学" % level if level > 0 else "没学会"

func build(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var sk_data := UIKit.dict(snap, "skills")
	var tab_names := UIKit.arr(sk_data, "tabs")
	var tabs_arr: Array = []
	for idx in range(tab_names.size()):
		var invested := UIKit.arr(sk_data, "tabPoints")
		var pts := int(invested[idx]) if idx < invested.size() else 0
		tabs_arr.append({"id": str(idx), "label": "%s(%d)" % [str(tab_names[idx]), pts]})

	var sh := UIKit.make_sheet(
		"sheet.skills",
		"门派绝学 · 武功秘籍",
		tabs_arr,
		str(page),
		func(tid: String) -> void:
			page = tid.to_int()
			rerender.call(),
		on_close
	)
	host.add_child(sh["root"])
	var hr: HBoxContainer = sh["header_right"]
	hr.add_child(UIKit.label("可用战斗点:%d  生活点:%d" % [UIKit.i(sk_data, "fightPts"), UIKit.i(sk_data, "livePts")], 12, UIKit.COL_GOLD))

	var all_list := UIKit.arr(sk_data, "list")
	var page_skills: Array = []
	var on_key := {}
	for s_v in all_list:
		var sd: Dictionary = s_v
		on_key[UIKit.i(sd, "boundSlot", -1)] = UIKit.s(sd, "name")
		if UIKit.i(sd, "page") == page:
			page_skills.append(sd)

	var sel_sk: Variant = null
	for sd in page_skills:
		if UIKit.s(sd, "id") == sel_id:
			sel_sk = sd
			break
	if sel_sk == null and not page_skills.is_empty():
		sel_sk = page_skills[0]
		sel_id = UIKit.s(sel_sk, "id")

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(split)

	var left_sc := PageKit.scroll("", 620.0)
	split.add_child(left_sc)

	var grid := GridContainer.new()
	grid.columns = 3
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 8)
	left_sc.add_child(grid)

	for sd in page_skills:
		var sid := UIKit.s(sd, "id")
		var is_sel := (sel_sk != null and UIKit.s(sel_sk, "id") == sid)
		var learned := UIKit.b(sd, "learned")
		var bslot := UIKit.i(sd, "boundSlot", -1)
		var sub := ("Lv.%d/%d" % [UIKit.i(sd, "level"), UIKit.i(sd, "maxLevel")]) if learned else _unlearned(UIKit.i(sd, "nextReqLevel"))
		if bslot >= 0:
			sub += " · F%d" % (bslot + 1)
		var cb := UIKit.btn("%s\n%s" % [UIKit.s(sd, "name"), sub], "skills.card.%s" % sid, "active" if is_sel else "default", 14, 58.0)
		cb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		UIKit.attach_btn_icon(cb, UIKit.s(sd, "icon", sid), Vector2(32, 32), 46)
		cb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cb.pressed.connect(func() -> void:
			sel_id = sid
			rerender.call()
		)
		grid.add_child(cb)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 10)
	split.add_child(rv)

	if sel_sk == null:
		return

	var sk: Dictionary = sel_sk
	var sid := UIKit.s(sk, "id")
	var sk_head := HBoxContainer.new()
	sk_head.add_theme_constant_override("separation", 10)
	sk_head.add_child(UIKit.async_icon(UIKit.s(sk, "icon", sid), UIKit.s(sk, "name"), Vector2(44, 44)))
	sk_head.add_child(UIKit.label("%s  (Lv.%d/%d)" % [UIKit.s(sk, "name"), UIKit.i(sk, "level"), UIKit.i(sk, "maxLevel")], 17, UIKit.COL_GOLD))
	rv.add_child(sk_head)
	var sk_parts := PageKit.list("skill %s" % sid, 2)
	var sk_sc: ScrollContainer = sk_parts[0]
	UIKit.tag_hud(sk_sc, "skills.hint")
	rv.add_child(sk_sc)
	var sk_v: VBoxContainer = sk_parts[1]
	var cooling := UIKit.i(UIKit.dict(snap, "skillCooldowns"), sid)
	if cooling > 0:
		sk_v.add_child(UIKit.label("间隔剩余时间 %d秒" % cooling, 12, UIKit.COL_GOLD, "skills.cooldown"))
	HintCard.add_lines(sk_v, UIKit.arr(sk, "hint"), 12, 1)
	if not UIKit.b(sk, "learned"):
		sk_v.add_child(UIKit.wrap_label(
			"还没学会：%s" % ("找生活技能指导员学习" if UIKit.b(sk, "isLife") else "找职业传功长老学习，需要等级 %d" % UIKit.i(sk, "nextReqLevel")),
			12, UIKit.COL_DANGER
		))

	var learned := UIKit.b(sk, "learned")
	var bslot := UIKit.i(sk, "boundSlot", -1)
	var no_bind := UIKit.s(sk, "bindRefusal")

	if no_bind != "":
		rv.add_child(UIKit.wrap_label(no_bind, 13, UIKit.COL_MUTED, "skills.bind_refusal"))
	else:
		rv.add_child(UIKit.label("放到快捷栏（F1–F10），有技能的格子会交换：", 13, UIKit.COL_GOLD))
		var bind_grid := GridContainer.new()
		bind_grid.columns = 5
		bind_grid.add_theme_constant_override("h_separation", 8)
		bind_grid.add_theme_constant_override("v_separation", 8)
		rv.add_child(bind_grid)
		for sl in range(10):
			var is_b := (bslot == sl)
			var bb := UIKit.btn("F%d %s" % [sl + 1, str(on_key.get(sl, "")).substr(0, 3)], "skills.bind.%d" % sl, "gold" if is_b else "default", 13, 42.0)
			bb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			bb.clip_text = true
			var cap_sl := sl
			bb.pressed.connect(func() -> void: UIKit.act("bind_skill", sid, cap_sl))
			bind_grid.add_child(bb)

	var no_point := UIKit.s(sk, "advanceRefusal")
	if learned and no_point != "":
		rv.add_child(UIKit.wrap_label("不能加点：%s" % no_point, 13, UIKit.COL_DANGER, "skills.upgrade_refusal"))

	var bot := HBoxContainer.new()
	bot.alignment = BoxContainer.ALIGNMENT_END
	bot.add_theme_constant_override("separation", 10)
	rv.add_child(bot)

	if bslot >= 0:
		var ub := UIKit.btn("卸下快捷", "skills.unbind", "default", 14, 46.0)
		ub.pressed.connect(func() -> void: UIKit.act("clear_quick_skill", sid))
		bot.add_child(ub)
	if no_bind == "":
		var cast_b := UIKit.btn("⚡ 立即施放", "skills.cast", "jade", 15, 46.0)
		cast_b.pressed.connect(func() -> void:
			UIKit.act("cast_skill", sid)
			on_close.call()
		)
		bot.add_child(cast_b)
	var upg_b := UIKit.btn("✦ 加一点" if learned else "未学会", "skills.upgrade", "gold", 15, 46.0)
	upg_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	upg_b.disabled = no_point != ""
	upg_b.pressed.connect(func() -> void: UIKit.act("upgrade_skill", sid))
	bot.add_child(upg_b)
