class_name CharacterSheet
extends RefCounted

## 角色属性 sheet: identity & vitals, PK mode, potential allocation, combat stats, emotes.

## `[[label, value], …]` in two columns.
static func stat_grid(rows: Array, hud_id: String = "") -> GridContainer:
	var grid := GridContainer.new()
	grid.columns = 2
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_theme_constant_override("h_separation", 14)
	grid.add_theme_constant_override("v_separation", 3)
	if hud_id != "":
		UIKit.tag_hud(grid, hud_id)
	for row_v in rows:
		var row: Array = row_v
		var lbl := UIKit.label("%s  %s" % [str(row[0]), str(row[1])], 12, UIKit.COL_TEXT)
		lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		grid.add_child(lbl)
	return grid

static func build(host: Control, snap: Dictionary, tabs: Array, on_tab: Callable, on_close: Callable) -> void:
	UIKit.clear_children(host)
	var hero := UIKit.dict(snap, "hero")
	var ch := UIKit.dict(snap, "character")

	var sh := UIKit.make_sheet("sheet.character", "角色", tabs, "go.character", on_tab, on_close)
	host.add_child(sh["root"])
	var hr: HBoxContainer = sh["header_right"]
	hr.add_child(UIKit.label("PK模式:", 13, UIKit.COL_MUTED))
	var pkm := UIKit.i(hero, "pkMode", 0)
	var feud_lock_ms := UIKit.i(hero, "feudLockMs", 0)
	var pk_defs := [[0, "和平"], [1, "切磋"], [2, "仇杀"]]
	for pd in pk_defs:
		var m_val: int = pd[0]
		var locked_out := feud_lock_ms > 0 and m_val != 2
		var pb := UIKit.btn(pd[1], "char.pk.%d" % m_val, "active" if pkm == m_val else "default", 14, 38.0)
		pb.custom_minimum_size = Vector2(68, 38)
		pb.disabled = locked_out
		pb.pressed.connect(func() -> void: UIKit.act("set_pk", "", m_val))
		hr.add_child(pb)
	if feud_lock_ms > 0:
		var total_mins := int((feud_lock_ms + 59999) / 60000)
		var hrs := int(total_mins / 60)
		var mins := total_mins % 60
		var lock_txt := "锁:%d时%d分" % [hrs, mins] if hrs > 0 else "锁:%d分" % maxi(mins, 1)
		hr.add_child(UIKit.label(lock_txt, 12, UIKit.COL_DANGER))

	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", 16)
	cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(cols)

	# Col 1: Identity & Vitals
	var c1 := VBoxContainer.new()
	c1.custom_minimum_size = Vector2(310, 0)
	c1.add_theme_constant_override("separation", 8)
	cols.add_child(c1)

	c1.add_child(UIKit.label("%s  Lv.%d[%s] · %s · %s" % [
		UIKit.s(hero, "name"),
		UIKit.i(hero, "level", 1),
		UIKit.s(ch, "ascension", "剑侠"),
		UIKit.s(hero, "prof", "散修"),
		UIKit.s(hero, "gender"),
	], 15, UIKit.COL_GOLD))
	var gname := UIKit.s(ch, "guildName")
	c1.add_child(UIKit.label("帮派：%s" % (gname if gname != "" else "暂无帮派"), 13, UIKit.COL_MUTED))

	if UIKit.s(ch, "rota") != "":
		c1.add_child(UIKit.label("花名：%s" % UIKit.s(ch, "rota"), 13, UIKit.COL_TEXT, "char.rota"))

	if UIKit.s(hero, "portraitUri") != "":
		var head := TextureRect.new()
		head.custom_minimum_size = Vector2(64, 80)
		head.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		head.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		head.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		head.mouse_filter = Control.MOUSE_FILTER_IGNORE
		UIKit.load_texture(head, UIKit.s(hero, "portraitUri"), func(tex: Texture2D) -> void:
			if tex == null and is_instance_valid(head):
				head.visible = false
		)
		c1.add_child(head)
	var port_r := HBoxContainer.new()
	port_r.add_theme_constant_override("separation", 8)
	var cur_port := UIKit.i(hero, "portrait", 0)
	var p_prev := UIKit.btn("◀ 上一头像", "char.portrait_prev", "default", 13, 42.0)
	p_prev.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	p_prev.pressed.connect(func() -> void: UIKit.act("set_portrait", "", (cur_port + 50) % 51))
	var p_next := UIKit.btn("下一头像 ▶", "char.portrait_next", "default", 13, 42.0)
	p_next.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	p_next.pressed.connect(func() -> void: UIKit.act("set_portrait", "", (cur_port + 1) % 51))
	port_r.add_child(p_prev)
	port_r.add_child(p_next)
	c1.add_child(port_r)
	var wardrobe_btn := UIKit.btn("外观衣橱", "char.wardrobe", "gold", 13, 40.0)
	wardrobe_btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	wardrobe_btn.pressed.connect(func() -> void: UIKit.act("v3_open", "wardrobe"))
	c1.add_child(wardrobe_btn)

	var hp_a := UIKit.arr(hero, "hp")
	var mp_a := UIKit.arr(hero, "mp")
	var tw_a := UIKit.arr(hero, "thew")
	if hp_a.size() >= 2:
		c1.add_child(UIKit.label("生命：%d / %d" % [int(hp_a[0]), int(hp_a[1])], 13, Color(0.95, 0.36, 0.32)))
	if mp_a.size() >= 2:
		c1.add_child(UIKit.label("内力：%d / %d" % [int(mp_a[0]), int(mp_a[1])], 13, Color(0.32, 0.65, 0.98)))
	if tw_a.size() >= 2:
		c1.add_child(UIKit.label("体力：%d / %d" % [int(tw_a[0]), int(tw_a[1])], 13, UIKit.COL_JADE))
	var exp_a := UIKit.arr(ch, "exp")
	if exp_a.size() >= 2:
		var lv_exp := UIKit.arr(UIKit.dict(snap, "hud"), "exp")
		if lv_exp.size() >= 2:
			c1.add_child(UIKit.label("本级经验：%d / %d  %s" % [int(lv_exp[0]), int(lv_exp[1]), UIKit.s(hero, "expLabel")], 13, UIKit.COL_GOLD))
		c1.add_child(UIKit.label("总经验：%d / %d" % [int(exp_a[0]), int(exp_a[1])], 13, UIKit.COL_GOLD))
	c1.add_child(UIKit.label("元神：%d" % UIKit.i(ch, "numen"), 13, UIKit.COL_TEXT))
	c1.add_child(UIKit.label("声望：%d    PK值：%d" % [UIKit.i(ch, "fame"), UIKit.i(ch, "honor")], 13, UIKit.COL_TEXT))
	var rank := UIKit.i(ch, "rank")
	c1.add_child(UIKit.label("排名：%s" % (("全区第%d名" % rank) if rank > 0 else "没有排名"), 13, UIKit.COL_TEXT))
	if UIKit.s(ch, "partner") != "":
		c1.add_child(UIKit.label("%s：%s（好感 %d）" % [
			UIKit.s(ch, "partnerLabel", "情侣"), UIKit.s(ch, "partner"), UIKit.i(ch, "favor"),
		], 13, UIKit.COL_TEXT, "char.partner"))
	if UIKit.s(ch, "master") != "":
		c1.add_child(UIKit.label("师傅：%s" % UIKit.s(ch, "master"), 13, UIKit.COL_TEXT))
	elif UIKit.s(ch, "prentice") != "":
		c1.add_child(UIKit.label("徒弟：%s" % UIKit.s(ch, "prentice"), 13, UIKit.COL_TEXT))

	# Col 2: Potential Stat Allocation
	var c2 := VBoxContainer.new()
	c2.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	c2.add_theme_constant_override("separation", 8)
	cols.add_child(c2)

	var pot := UIKit.i(ch, "potential", 0)
	var staged := UIKit.i(ch, "staged", 0)
	c2.add_child(UIKit.label("潜能加点（可用潜能：%d）" % pot, 15, UIKit.COL_GOLD))

	for st_v in UIKit.arr(ch, "stats"):
		var st: Dictionary = st_v
		var skey := UIKit.s(st, "key")
		var pend := UIKit.i(st, "pending", 0)
		var sr := HBoxContainer.new()
		sr.add_theme_constant_override("separation", 8)
		var slbl := UIKit.label(
			"%s：%d%s" % [UIKit.s(st, "label"), UIKit.i(st, "value"), (" (+%d)" % pend) if pend > 0 else ""],
			15,
			UIKit.COL_TEXT
		)
		slbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		sr.add_child(slbl)
		var add1 := UIKit.btn("＋ 加点", "char.alloc.%s" % skey, "gold" if pot > 0 else "default", 14, 42.0)
		add1.custom_minimum_size = Vector2(88, 42)
		add1.disabled = (pot <= 0)
		add1.pressed.connect(func() -> void: UIKit.act("alloc_stat", skey, 1))
		sr.add_child(add1)
		var add5 := UIKit.btn("＋5", "char.alloc5.%s" % skey, "gold" if pot >= 5 else "default", 14, 42.0)
		add5.custom_minimum_size = Vector2(60, 42)
		add5.disabled = (pot < 5)
		add5.pressed.connect(func() -> void: UIKit.act("alloc_stat", skey, 5))
		sr.add_child(add5)
		c2.add_child(sr)

	var alloc_btns := HBoxContainer.new()
	alloc_btns.add_theme_constant_override("separation", 10)
	var rst_b := UIKit.btn("重置预加", "char.reset_alloc", "default", 14, 46.0)
	rst_b.disabled = (staged <= 0)
	rst_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rst_b.pressed.connect(func() -> void: UIKit.act("cancel_alloc"))
	var cfm_b := UIKit.btn("✓ 确认加点", "char.confirm_alloc", "gold", 15, 46.0)
	cfm_b.disabled = (staged <= 0)
	cfm_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	cfm_b.pressed.connect(func() -> void: UIKit.act("confirm_alloc"))
	alloc_btns.add_child(rst_b)
	alloc_btns.add_child(cfm_b)
	c2.add_child(alloc_btns)

	# Col 3: Combat Stats & Emotes
	var c3 := VBoxContainer.new()
	c3.custom_minimum_size = Vector2(300, 0)
	c3.add_theme_constant_override("separation", 8)
	cols.add_child(c3)
	c3.add_child(UIKit.label("战斗属性", 15, UIKit.COL_GOLD))
	c3.add_child(stat_grid(UIKit.arr(ch, "combat"), "char.combat"))

	c3.add_child(UIKit.label("动作", 14, UIKit.COL_GOLD))
	var em_grid := GridContainer.new()
	em_grid.columns = 3
	em_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	em_grid.add_theme_constant_override("h_separation", 8)
	em_grid.add_theme_constant_override("v_separation", 8)
	c3.add_child(em_grid)
	var emotes := ["抱拳", "跪拜", "睡觉", "吹笛子", "吹箫", "弹琴", "坐椅子", "打伞", "提灯笼", "打坐"]
	for ei in range(emotes.size()):
		var eb := UIKit.btn(emotes[ei], "char.emote.%d" % ei, "default", 13, 38.0)
		eb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var cap_ei := ei
		eb.pressed.connect(func() -> void:
			UIKit.act("emote_action", "", cap_ei)
			on_close.call()
		)
		em_grid.add_child(eb)
