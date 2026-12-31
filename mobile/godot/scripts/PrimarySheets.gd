class_name PrimarySheets
extends RefCounted

# Persistent UI state across snapshot refreshes while a sheet stays open
var tasks_tab: String = "active"
var tasks_sel_idx: int = 0

var skills_page: int = 0
var skills_sel_id: String = ""

var bag_cat: String = "all"
var bag_sel_from: String = "bag"
var bag_sel_slot: int = -1
## The item being moved to another slot.
var bag_pick := SlotPick.new()
var box_scroll := BoxScroll.new()
## The bag slot whose 批量使用 row is open, and the number typed into it.
var bag_batch_slot: int = -1
var bag_batch_text: String = ""
## Headings of the task tree the player has folded, by their path.
var tasks_folded: Dictionary = {}

func on_open_sheet(sheet_id: String) -> void:
	match sheet_id:
		"tasks":
			tasks_tab = "active"
			tasks_sel_idx = 0
		"skills":
			skills_page = 0
			skills_sel_id = ""
		"bag":
			bag_cat = "all"
			bag_sel_from = "bag"
			bag_sel_slot = -1
			bag_pick.drop()
			box_scroll.drop()

## A heading of the task tree; a tap folds what is under it.
func _task_heading(node: Dictionary, fold_id: String, index: int, rerender: Callable) -> Button:
	var folded := tasks_folded.has(fold_id)
	var text := "%s%s %s" % ["　".repeat(UIKit.i(node, "depth")), "▸" if folded else "▾", UIKit.s(node, "label")]
	var b := UIKit.btn(text, "tasks.group.%d" % index, "subtle", 13, 38.0)
	b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	b.add_theme_color_override("font_color", UIKit.COL_GOLD)
	# The list gets a finger's drag to scroll.
	b.mouse_filter = Control.MOUSE_FILTER_PASS
	b.pressed.connect(func() -> void:
		if folded:
			tasks_folded.erase(fold_id)
		else:
			tasks_folded[fold_id] = true
		rerender.call()
	)
	return b

## A button for each person of the step: the names in the text are links too,
## but small ones.
static func _task_npc_links(links: Array, go: Callable) -> Control:
	var row := HFlowContainer.new()
	row.add_theme_constant_override("h_separation", 8)
	row.add_theme_constant_override("v_separation", 6)
	for k in range(links.size()):
		var link: Dictionary = links[k]
		var b := UIKit.btn(
			"去找 %s%s" % [UIKit.s(link, "name"), UIKit.s(link, "place")],
			"tasks.npc.%d" % k, "default", 13, 40.0
		)
		b.pressed.connect(func() -> void: go.call(k))
		row.add_child(b)
	return row

func build_tasks(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var tasks_d := UIKit.dict(snap, "tasks")
	var quests := UIKit.arr(tasks_d, "quests")
	var query_rows := UIKit.arr(tasks_d, "query")

	var sh := UIKit.make_sheet(
		"sheet.tasks",
		"江湖榜文 · 任务",
		[
			{"id": "active", "label": "当前任务 (%d)" % quests.size()},
			{"id": "query", "label": "可接任务查询"},
		],
		tasks_tab,
		func(tid: String) -> void:
			tasks_tab = tid
			if tid == "query":
				UIKit.act("request_task_query")
			rerender.call(),
		on_close
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	if tasks_tab == "active":
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 12)
		split.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(split)

		var left_sc := ScrollContainer.new()
		left_sc.custom_minimum_size = Vector2(380, 0)
		left_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		split.add_child(left_sc)

		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 8)
		left_sc.add_child(lv)

		if quests.is_empty():
			lv.add_child(UIKit.label("当前暂无进行中的任务", 13, UIKit.COL_MUTED))
		else:
			tasks_sel_idx = clampi(tasks_sel_idx, 0, quests.size() - 1)
			var finished := quests.filter(func(q_v: Variant) -> bool: return UIKit.b(q_v, "done")).size()
			lv.add_child(UIKit.label("完成任务：%d/%d" % [finished, quests.size()], 13, UIKit.COL_MUTED, "tasks.count"))
			var path: PackedStringArray = []
			var folded_at := -1
			var heading := 0
			for node_v in UIKit.arr(tasks_d, "tree"):
				var node: Dictionary = node_v
				var depth := UIKit.i(node, "depth")
				var qi := UIKit.i(node, "quest", -1)
				var is_quest := qi >= 0 and qi < quests.size()
				var fold_id := ""
				if not is_quest:
					path = path.slice(0, depth)
					path.append(UIKit.s(node, "label"))
					fold_id = "/".join(path)
					heading += 1
				if folded_at >= 0 and depth > folded_at:
					continue
				folded_at = -1
				if not is_quest:
					if UIKit.s(node, "label") == "":
						continue
					if tasks_folded.has(fold_id):
						folded_at = depth
					lv.add_child(_task_heading(node, fold_id, heading - 1, rerender))
					continue
				var q: Dictionary = quests[qi]
				var row_idx := UIKit.i(q, "idx", qi)
				var is_sel := (qi == tasks_sel_idx)
				var q_txt := UIKit.s(q, "title")
				if not UIKit.b(q, "done"):
					q_txt += "  [%s]" % UIKit.s(q, "status", "进行中")
				var rb := UIKit.btn(q_txt, "tasks.row.%d" % row_idx, "active" if is_sel else "default", 14, 48.0)
				rb.alignment = HORIZONTAL_ALIGNMENT_LEFT
				var cap_qi := qi
				rb.pressed.connect(func() -> void:
					tasks_sel_idx = cap_qi
					rerender.call()
				)
				lv.add_child(rb)

		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 8)
		split.add_child(rv)

		if not quests.is_empty():
			var aq: Dictionary = quests[clampi(tasks_sel_idx, 0, quests.size() - 1)]
			rv.add_child(UIKit.label(UIKit.s(aq, "title"), 16, UIKit.COL_GOLD))
			var npc_s := UIKit.s(aq, "npc")
			if npc_s != "":
				rv.add_child(UIKit.label("关联人物：%s" % npc_s, 12, UIKit.COL_JADE))
			var links := UIKit.arr(aq, "links")
			var link_quest := UIKit.s(aq, "id")
			var go_link := func(k: int) -> void:
				UIKit.act("guide_link", link_quest, k)
				on_close.call()
			var people := links.slice(0, UIKit.i(aq, "people"))
			if not people.is_empty():
				rv.add_child(_task_npc_links(people, go_link))

			var desc_sc := ScrollContainer.new()
			desc_sc.set_meta("scroll_key", "task %d" % tasks_sel_idx)
			desc_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
			rv.add_child(desc_sc)
			var dv := VBoxContainer.new()
			dv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			dv.add_theme_constant_override("separation", 5)
			desc_sc.add_child(dv)
			var q_text := UIKit.s(aq, "text")
			var q_desc := UIKit.s(aq, "desc")
			if q_text != "":
				dv.add_child(UIKit.link_text(
					UIKit.arr(aq, "textRuns"), 13, UIKit.COL_TEXT, "tasks.text", go_link
				))
			if q_desc != "" and q_desc != q_text:
				dv.add_child(UIKit.link_text(
					UIKit.arr(aq, "descRuns"), 12, UIKit.COL_MUTED, "tasks.desc", go_link
				))

			for obj in UIKit.arr(aq, "objectives"):
				dv.add_child(UIKit.label(
					"• %s：%d / %d" % [UIKit.s(obj, "target"), UIKit.i(obj, "progress"), UIKit.i(obj, "required")],
					12,
					UIKit.COL_JADE if UIKit.b(obj, "complete") else UIKit.COL_GOLD
				))
			if aq.get("timerSecs") != null:
				dv.add_child(_task_timer(UIKit.s(aq, "id"), UIKit.i(aq, "timerSecs")))
			var rw_txt := UIKit.s(aq, "rewardText")
			if rw_txt == "":
				var parts: Array = []
				if UIKit.i(aq, "exp") > 0:
					parts.append("经验 %d" % UIKit.i(aq, "exp"))
				if UIKit.i(aq, "gold") > 0:
					parts.append("钱 %d" % UIKit.i(aq, "gold"))
				for rw_v in UIKit.arr(aq, "items"):
					parts.append("%s ×%d" % [str(rw_v[0]), int(rw_v[1])])
				rw_txt = " · ".join(parts)
			if rw_txt != "":
				dv.add_child(UIKit.wrap_label("奖励：%s" % rw_txt, 12, UIKit.COL_GOLD))

			var act_r := HBoxContainer.new()
			act_r.add_theme_constant_override("separation", 10)
			rv.add_child(act_r)

			var ab_b := UIKit.btn("放弃任务", "tasks.abandon", "danger", 14, 46.0)
			var q_idx := UIKit.i(aq, "idx", tasks_sel_idx)
			var is_act_q := UIKit.b(aq, "activity", false)
			var q_id := UIKit.s(aq, "id")
			var q_rev := UIKit.i(aq, "revision", 0)
			var q_done := UIKit.b(aq, "done")
			ab_b.disabled = q_done or not UIKit.b(aq, "canGiveUp")
			ab_b.pressed.connect(func() -> void:
				if is_act_q:
					UIKit.act("activity_abandon", q_id, q_rev)
				else:
					UIKit.act("abandon_task", "", q_idx)
			)
			act_r.add_child(ab_b)

			var hint_b := UIKit.btn("任务提示", "tasks.hint", "default", 14, 46.0)
			hint_b.pressed.connect(func() -> void: UIKit.act("task_hint", "", q_idx))
			act_r.add_child(hint_b)

			var go_b := UIKit.btn("🧭 自动寻路", "tasks.autofind", "gold", 16, 46.0)
			go_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			go_b.disabled = q_done
			go_b.pressed.connect(func() -> void:
				UIKit.act("guide_quest_go", "", q_idx)
				on_close.call()
			)
			act_r.add_child(go_b)

			var auto_b := UIKit.btn("▶ 自动任务", "tasks.auto", "jade", 16, 46.0)
			auto_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			auto_b.disabled = q_done
			auto_b.pressed.connect(func() -> void:
				UIKit.act("guide_quest", "", q_idx)
				on_close.call()
			)
			act_r.add_child(auto_b)
	else:
		var q_sc := ScrollContainer.new()
		q_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(q_sc)
		var qv := VBoxContainer.new()
		qv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		qv.add_theme_constant_override("separation", 8)
		q_sc.add_child(qv)
		if query_rows.is_empty():
			qv.add_child(UIKit.label("正在查询可接任务…", 13, UIKit.COL_MUTED))
		for row_v in query_rows:
			var row: Dictionary = row_v
			var r_idx := UIKit.i(row, "idx")
			var hb := HBoxContainer.new()
			hb.add_theme_constant_override("separation", 10)
			var info := UIKit.label(
				"Lv.%d  %s · %s (%s)%s" % [
					UIKit.i(row, "level"), UIKit.s(row, "task"), UIKit.s(row, "npc"), UIKit.s(row, "map"),
					"  已接" if UIKit.b(row, "taken") else "",
				],
				14,
				UIKit.COL_MUTED if UIKit.b(row, "taken") else UIKit.COL_TEXT
			)
			info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			hb.add_child(info)
			var gb := UIKit.btn("前往寻路 ▸", "tasks.query_go.%d" % r_idx, "gold", 14, 44.0)
			gb.pressed.connect(func() -> void:
				UIKit.act("guide_query", "", r_idx)
				on_close.call()
			)
			hb.add_child(gb)
			qv.add_child(hb)

## 背包 and 属性 are one window with two tabs.
const HERO_TABS := [
	{"id": "go.bag", "label": "背包"},
	{"id": "go.vault", "label": "百宝囊"},
	{"id": "go.character", "label": "属性"},
]
var vault := V3Page.new()

## The bag of 3.0: what monsters drop goes there, without a limit.
func build_vault(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable) -> void:
	var sh := vault.build(host, snap, "vault", on_close, on_open_sheet, HERO_TABS, "go.vault", _hero_tab(on_open_sheet))
	vault.fill(sh["body"], sh["page"])

static func _hero_tab(on_open_sheet: Callable) -> Callable:
	return func(tid: String) -> void: on_open_sheet.call(tid.trim_prefix("go."))

func build_character(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable) -> void:
	UIKit.clear_children(host)
	var hero := UIKit.dict(snap, "hero")
	var ch := UIKit.dict(snap, "character")

	var sh := UIKit.make_sheet("sheet.character", "角色", HERO_TABS, "go.character", _hero_tab(on_open_sheet), on_close)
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

static func _unlearned(level: int) -> String:
	return "%d级可学" % level if level > 0 else "没学会"

func build_skills(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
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
		str(skills_page),
		func(tid: String) -> void:
			skills_page = tid.to_int()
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
		if UIKit.i(sd, "page") == skills_page:
			page_skills.append(sd)

	var sel_sk: Variant = null
	for sd in page_skills:
		if UIKit.s(sd, "id") == skills_sel_id:
			sel_sk = sd
			break
	if sel_sk == null and not page_skills.is_empty():
		sel_sk = page_skills[0]
		skills_sel_id = UIKit.s(sel_sk, "id")

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(split)

	var left_sc := ScrollContainer.new()
	left_sc.custom_minimum_size = Vector2(620, 0)
	left_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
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
			skills_sel_id = sid
			rerender.call()
		)
		grid.add_child(cb)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 10)
	split.add_child(rv)

	if sel_sk != null:
		var sk: Dictionary = sel_sk
		var sid := UIKit.s(sk, "id")
		var sk_head := HBoxContainer.new()
		sk_head.add_theme_constant_override("separation", 10)
		sk_head.add_child(UIKit.async_icon(UIKit.s(sk, "icon", sid), UIKit.s(sk, "name"), Vector2(44, 44)))
		sk_head.add_child(UIKit.label("%s  (Lv.%d/%d)" % [UIKit.s(sk, "name"), UIKit.i(sk, "level"), UIKit.i(sk, "maxLevel")], 17, UIKit.COL_GOLD))
		rv.add_child(sk_head)
		var sk_sc := ScrollContainer.new()
		sk_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		sk_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
		UIKit.tag_hud(sk_sc, "skills.hint")
		sk_sc.set_meta("scroll_key", "skill %s" % sid)
		rv.add_child(sk_sc)
		var sk_v := VBoxContainer.new()
		sk_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		sk_v.add_theme_constant_override("separation", 2)
		sk_sc.add_child(sk_v)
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

## Icon on top, name under it, count or enhancement in the corner.
static func _item_cell(item: Dictionary, title: String, corner: String, hud_id: String, picked: bool) -> Button:
	var icon := UIKit.s(item, "icon")
	var cell := UIKit.btn(title, hud_id, "active" if picked else "default", 10, 76.0)
	cell.custom_minimum_size = Vector2(76, 76)
	cell.clip_text = true
	for st in ["normal", "hover", "pressed", "focus", "disabled"]:
		var sb := cell.get_theme_stylebox(st)
		if sb is StyleBoxFlat:
			var dup := (sb as StyleBoxFlat).duplicate() as StyleBoxFlat
			dup.content_margin_left = 2
			dup.content_margin_right = 2
			dup.content_margin_top = 46 if icon != "" else 4
			dup.content_margin_bottom = 4
			cell.add_theme_stylebox_override(st, dup)
	if icon != "":
		var ic := UIKit.async_icon(icon, "", Vector2(40, 40))
		ic.anchor_left = 0.5
		ic.anchor_right = 0.5
		ic.offset_left = -20
		ic.offset_right = 20
		ic.offset_top = 5
		ic.offset_bottom = 45
		cell.add_child(ic)
	SlotLight.put(cell, UIKit.i(item, "light"))
	if corner != "":
		var mark := UIKit.label(corner, 10, UIKit.COL_GOLD)
		mark.anchor_left = 1.0
		mark.anchor_right = 1.0
		mark.grow_horizontal = Control.GROW_DIRECTION_BEGIN
		mark.offset_right = -4
		mark.offset_top = 1
		mark.add_theme_color_override("font_outline_color", Color.BLACK)
		mark.add_theme_constant_override("outline_size", 4)
		mark.mouse_filter = Control.MOUSE_FILTER_IGNORE
		cell.add_child(mark)
	return cell

## The hero between the worn items, while no item is picked.
static func _hero_card(into: VBoxContainer, snap: Dictionary) -> void:
	var hero := UIKit.dict(snap, "hero")
	var ch := UIKit.dict(snap, "character")
	var who := UIKit.label(UIKit.s(hero, "name"), 16, UIKit.COL_GOLD, "bag.hero")
	who.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	into.add_child(who)
	var about := UIKit.label(
		"%d级 · %s" % [UIKit.i(hero, "level", 1), UIKit.s(hero, "prof", "散修")], 13, UIKit.COL_TEXT
	)
	about.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	into.add_child(about)
	if UIKit.s(hero, "portraitUri") != "":
		var head := TextureRect.new()
		head.custom_minimum_size = Vector2(96, 112)
		head.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		head.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		head.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		head.mouse_filter = Control.MOUSE_FILTER_IGNORE
		UIKit.load_texture(head, UIKit.s(hero, "portraitUri"), func(_tex: Texture2D) -> void: pass)
		into.add_child(head)
	into.add_child(stat_grid(UIKit.arr(ch, "combat"), "bag.combat"))
	var room := Control.new()
	room.size_flags_vertical = Control.SIZE_EXPAND_FILL
	into.add_child(room)
	var tip := UIKit.label("点物品看详情", 12, UIKit.COL_MUTED)
	tip.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	into.add_child(tip)

## The five quick items under the bag: a tap picks one up, or puts the held
## item there.
func _quick_row(quick: Array, rerender: Callable) -> HBoxContainer:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	row.add_child(UIKit.label("药栏", 13, UIKit.COL_GOLD))
	for n in range(quick.size()):
		var it := {}
		if typeof(quick[n]) == TYPE_DICTIONARY:
			it = quick[n]
		var text := "%d 空" % (n + 1)
		if not it.is_empty():
			text = "%s×%d" % [UIKit.s(it, "name").substr(0, 3), UIKit.i(it, "qty", 1)]
		var qb := UIKit.btn(text, "bag.quick.%d" % n, "active" if bag_pick.is_at("quick", n) else "default", 13, 42.0)
		qb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		qb.clip_text = true
		qb.disabled = it.is_empty() and not bag_pick.holding()
		qb.pressed.connect(func() -> void:
			bag_pick.tap("quick", n, it)
			rerender.call()
		)
		row.add_child(qb)
	return row

## Takes the place of the item details while an item is in the hand.
func _pick_panel(into: VBoxContainer, rerender: Callable) -> void:
	into.add_child(bag_pick.help())
	var room := Control.new()
	room.size_flags_vertical = Control.SIZE_EXPAND_FILL
	into.add_child(room)
	if bag_pick.from == "quick":
		var slot := bag_pick.slot
		var off_b := UIKit.btn("取下，放回背包", "bag.unbind_quick.%d" % slot, "gold", 15, 48.0)
		off_b.pressed.connect(func() -> void:
			UIKit.act("unbind_quick_item", "", slot)
			bag_pick.drop()
			rerender.call()
		)
		into.add_child(off_b)
	else:
		# 坐骑商人, 月老 and others look into this box while they talk.
		var from_slot := bag_pick.slot
		var box_b := UIKit.btn("放进生活技能格", "bag.move_box", "gold", 15, 48.0)
		box_b.pressed.connect(func() -> void:
			UIKit.act("craft_add_bag", "", from_slot)
			bag_pick.drop()
			rerender.call()
		)
		into.add_child(box_b)
	var cancel_b := UIKit.btn("不移动了", "bag.move_cancel", "default", 15, 48.0)
	cancel_b.pressed.connect(func() -> void:
		bag_pick.drop()
		rerender.call()
	)
	into.add_child(cancel_b)

func _move_and_sell_row(it: Dictionary, shop_kind: String, rerender: Callable) -> HBoxContainer:
	var slot := UIKit.i(it, "slot")
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	var move_b := UIKit.btn("移动…", "bag.move_btn", "default", 13, 38.0)
	move_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	move_b.pressed.connect(func() -> void:
		bag_pick.take("bag", slot, it)
		rerender.call()
	)
	row.add_child(move_b)
	var selling := shop_kind == "Normal"
	var sell_text := "全部出售" if UIKit.i(it, "qty", 1) > 1 else "出售"
	var sell_b := UIKit.btn(sell_text if selling else "出售（先打开商店）", "bag.sell_btn", "default", 13, 38.0)
	sell_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sell_b.disabled = not selling
	sell_b.pressed.connect(func() -> void: UIKit.act("sell_bag", "", slot))
	row.add_child(sell_b)
	return row

func build_bag(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var hero := UIKit.dict(snap, "hero")
	var equip := UIKit.arr(snap, "equip")
	var bag := UIKit.dict(snap, "bag")
	var bag_items := UIKit.arr(bag, "items")
	var locked := UIKit.b(bag, "locked")
	var quick := UIKit.arr(snap, "quickItems")
	bag_pick.check(quick if bag_pick.from == "quick" else bag_items)

	# Opened from a shop to sell: the bag goes back to it, or closes it.
	var in_shop := UIKit.has_dict(snap, "shop")
	var leave := func(sheet_id: String) -> void:
		if in_shop and sheet_id != "shop":
			UIKit.act("shop_close")
		on_open_sheet.call(sheet_id)

	var sh := UIKit.make_sheet(
		"sheet.bag",
		"角色",
		HERO_TABS,
		"go.bag",
		_hero_tab(leave),
		(func() -> void: leave.call("shop")) if in_shop else on_close
	)
	host.add_child(sh["root"])
	var hr: HBoxContainer = sh["header_right"]
	if in_shop:
		var back_b := UIKit.btn("◀ 返回商店", "bag.back_to_shop", "jade", 14, 40.0)
		back_b.pressed.connect(func() -> void: leave.call("shop"))
		hr.add_child(back_b)
	hr.add_child(UIKit.label("钱 %d" % UIKit.i(hero, "gold"), 13, UIKit.COL_GOLD))
	var filtered: Array = []
	for it_v in bag_items:
		var it: Dictionary = it_v
		if bag_cat == "all" or UIKit.s(it, "category") == bag_cat:
			filtered.append(it)
	if bag_pick.holding():
		# Every slot is a place to put it down, the empty ones too.
		var in_slot := SlotPick.by_slot(bag_items)
		filtered = range(UIKit.i(bag, "capacity")).map(
			func(n: int) -> Dictionary: return in_slot.get(n, {"slot": n})
		)

	# Resolve active selection
	var active_item: Variant = null
	if bag_sel_slot >= 0:
		if bag_sel_from == "bag":
			for it in bag_items:
				if UIKit.i(it, "slot", -1) == bag_sel_slot:
					active_item = it
					break
		else:
			for eq in equip:
				if UIKit.i(eq, "slotIdx", -1) == bag_sel_slot and UIKit.has_dict(eq, "item"):
					active_item = UIKit.dict(eq, "item")
					break
	if active_item == null:
		bag_sel_slot = -1

	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", 12)
	cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
	(sh["body"] as VBoxContainer).add_child(cols)

	# What is worn, around the hero; the picked item takes the hero's place.
	var worn := HBoxContainer.new()
	worn.add_theme_constant_override("separation", 8)
	cols.add_child(worn)
	var sides: Array[VBoxContainer] = [VBoxContainer.new(), VBoxContainer.new()]
	for side in sides:
		side.add_theme_constant_override("separation", 7)
	var rv := VBoxContainer.new()
	rv.custom_minimum_size = Vector2(316, 0)
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 7)
	for part: Control in [sides[0], rv, sides[1]]:
		worn.add_child(part)

	for at in range(equip.size()):
		var eq: Dictionary = equip[at]
		var sidx := UIKit.i(eq, "slotIdx")
		var has_it := UIKit.has_dict(eq, "item")
		var it_d := UIKit.dict(eq, "item")
		var is_sel := (bag_sel_from == "equip" and bag_sel_slot == sidx and has_it)
		var enc := UIKit.i(it_d, "enchant", 0)
		var eb := _item_cell(
			it_d,
			UIKit.s(it_d, "name").substr(0, 4) if has_it else UIKit.s(eq, "label"),
			"+%d" % enc if enc > 0 else "",
			"bag.equip.%d" % sidx,
			is_sel
		)
		eb.size_flags_vertical = Control.SIZE_EXPAND_FILL
		eb.pressed.connect(func() -> void:
			if has_it:
				bag_sel_from = "equip"
				bag_sel_slot = -1 if is_sel else sidx
				rerender.call()
		)
		sides[at * 2 / equip.size()].add_child(eb)

	# Everything in the bag
	var mid_v := VBoxContainer.new()
	mid_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	mid_v.add_theme_constant_override("separation", 8)
	cols.add_child(mid_v)
	var mid_sc := ScrollContainer.new()
	mid_sc.set_meta("scroll_key", "grid %s" % bag_cat)
	mid_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	mid_sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	mid_v.add_child(mid_sc)

	var bag_grid := GridContainer.new()
	bag_grid.columns = 5
	bag_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bag_grid.add_theme_constant_override("h_separation", 6)
	bag_grid.add_theme_constant_override("v_separation", 6)
	mid_sc.add_child(bag_grid)

	if filtered.is_empty():
		bag_grid.add_child(UIKit.label("这一类没有物品", 13, UIKit.COL_MUTED))
	for it_v in filtered:
		var it: Dictionary = it_v
		var sl := UIKit.i(it, "slot")
		var is_sel := bag_pick.is_at("bag", sl) if bag_pick.holding() else (bag_sel_from == "bag" and bag_sel_slot == sl)
		var qty := UIKit.i(it, "qty", 1)
		var enc := UIKit.i(it, "enchant", 0)
		var ib := _item_cell(
			it,
			UIKit.s(it, "name").substr(0, 4),
			"+%d" % enc if enc > 0 else ("×%d" % qty if qty > 1 else ""),
			"bag.slot.%d" % sl,
			is_sel
		)
		ib.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ib.pressed.connect(func() -> void:
			if bag_pick.holding():
				bag_pick.put("bag", sl)
				rerender.call()
				return
			bag_sel_from = "bag"
			bag_sel_slot = sl
			rerender.call()
		)
		bag_grid.add_child(ib)

	mid_v.add_child(_quick_row(quick, rerender))
	var box_row: Control = null if box_scroll.asks(bag_sel_slot) else BoxScroll.box_row(snap)
	if box_row != null:
		mid_v.add_child(box_row)

	var util_r := HBoxContainer.new()
	util_r.add_theme_constant_override("separation", 8)
	mid_v.add_child(util_r)
	var count_lbl := UIKit.label("%d/%d 格" % [bag_items.size(), UIKit.i(bag, "capacity")], 13, UIKit.COL_GOLD)
	count_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	util_r.add_child(count_lbl)
	var rec_b := UIKit.btn("批量回收", "bag.recycle", "default", 14, 44.0)
	rec_b.pressed.connect(func() -> void:
		UIKit.act("v3_open", "recycle")
		leave.call("craft")
	)
	util_r.add_child(rec_b)
	var sort_b := UIKit.btn("整理", "bag.sort", "default", 14, 44.0)
	sort_b.custom_minimum_size = Vector2(72, 44)
	sort_b.pressed.connect(func() -> void: UIKit.act("sort_bag"))
	util_r.add_child(sort_b)
	var lk_btn := UIKit.btn("解锁" if locked else "加锁", "bag.lock_toggle", "default", 14, 44.0)
	lk_btn.custom_minimum_size = Vector2(72, 44)
	lk_btn.pressed.connect(func() -> void: UIKit.act("toggle_bag_lock"))
	util_r.add_child(lk_btn)

	# What to show, down the right edge
	cols.add_child(UIKit.tab_rail("sheet.bag", [
		{"id": "all", "label": "全部"},
		{"id": "equip", "label": "装备"},
		{"id": "usable", "label": "消耗品"},
		{"id": "material", "label": "材料宝石"},
		{"id": "task", "label": "任务"},
	], bag_cat, func(cid: String) -> void:
		bag_cat = cid
		rerender.call()
	))

	if bag_pick.holding():
		_pick_panel(rv, rerender)
	elif box_scroll.asks(bag_sel_slot):
		box_scroll.build(rv, snap, rerender)
	elif active_item == null:
		_hero_card(rv, snap)
	else:
		var it: Dictionary = active_item
		var sl := bag_sel_slot
		var disp_name := UIKit.s(it, "petName")
		if disp_name == "":
			disp_name = UIKit.s(it, "name")
		var enc := UIKit.i(it, "enchant", 0)
		var it_head := HBoxContainer.new()
		it_head.add_theme_constant_override("separation", 10)
		it_head.add_child(UIKit.async_icon(UIKit.s(it, "icon"), disp_name, Vector2(44, 44), UIKit.i(it, "light")))
		var title_v := VBoxContainer.new()
		title_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		title_v.add_theme_constant_override("separation", 3)
		var hint := UIKit.arr(it, "hint")
		title_v.add_child(UIKit.label("%s%s" % [disp_name, (" +%d" % enc) if enc > 0 else ""], 16, HintCard.title_color(hint)))
		it_head.add_child(title_v)
		rv.add_child(it_head)

		var d_sc := ScrollContainer.new()
		d_sc.set_meta("scroll_key", "%s %d" % [bag_sel_from, sl])
		d_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_child(d_sc)
		var dv := VBoxContainer.new()
		dv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		dv.add_theme_constant_override("separation", 5)
		d_sc.add_child(dv)

		# Equipment stat comparison tooltip card (bag equippable vs currently equipped)
		if bag_sel_from == "bag" and UIKit.b(it, "equippable") and UIKit.has_dict(it, "compare"):
			var cmp := UIKit.dict(it, "compare")
			var cmp_card := UIKit.card_panel(Color(0.06, 0.09, 0.12, 0.92), UIKit.COL_GOLD_DIM, 8, 8, 6, "bag.compare_card")
			var cmp_v := VBoxContainer.new()
			cmp_v.add_theme_constant_override("separation", 3)
			var has_eq := UIKit.b(cmp, "hasEquipped")
			var eq_nm := UIKit.s(cmp, "equippedName")
			cmp_v.add_child(UIKit.label(
				("⚖ 对比已穿戴：%s" % eq_nm) if has_eq else "⚖ 当前部位未穿戴 · 穿戴净增",
				12,
				UIKit.COL_GOLD
			))
			var deltas := UIKit.arr(cmp, "deltas")
			if deltas.is_empty():
				cmp_v.add_child(UIKit.label("与当前装备核心属性持平", 12, UIKit.COL_MUTED))
			else:
				for dl_v in deltas:
					var dl: Dictionary = dl_v
					var diff_n := UIKit.i(dl, "diff", 0)
					var arrow := "▲" if diff_n > 0 else "▼"
					var sign_s := ("+%d" % diff_n) if diff_n > 0 else str(diff_n)
					cmp_v.add_child(UIKit.label(
						"%s %s %s" % [UIKit.s(dl, "label"), sign_s, arrow],
						12,
						UIKit.COL_JADE if diff_n > 0 else UIKit.COL_DANGER
					))
			cmp_card.add_child(cmp_v)
			dv.add_child(cmp_card)

		HintCard.add_lines(dv, hint, 12, 1)

		if UIKit.i(it, "petLevel", 0) > 0:
			# Only a pet in the bag takes a name.
			var worn_pet := bag_sel_from == "equip"
			var prb := UIKit.btn("✎ 灵宠改名（先卸下）" if worn_pet else "✎ 灵宠改名…", "bag.pet_rename", "default", 13, 38.0)
			prb.disabled = worn_pet
			prb.pressed.connect(func() -> void: UIKit.act("pet_rename", "", sl))
			rv.add_child(prb)

		if bag_sel_from == "bag" and UIKit.b(it, "usable"):
			var qr := HBoxContainer.new()
			qr.add_theme_constant_override("separation", 6)
			qr.add_child(UIKit.label("放到药栏:", 12, UIKit.COL_GOLD))
			for qs in range(5):
				var qb := UIKit.btn("%d" % (qs + 1), "bag.bind_quick.%d" % qs, "default", 13, 38.0)
				qb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				var cap_qs := qs
				qb.pressed.connect(func() -> void: UIKit.act("bind_quick_item", "", sl, cap_qs))
				qr.add_child(qb)
			rv.add_child(qr)

		if bag_sel_from == "equip":
			var eq_act := HBoxContainer.new()
			eq_act.add_theme_constant_override("separation", 8)
			var ge := UIKit.btn("⚒ 前往强化", "bag.go_enhance", "jade", 15, 48.0)
			ge.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			ge.pressed.connect(func() -> void:
				# The gear stays on: 工坊 takes it out only beside 欧冶子.
				leave.call("craft")
			)
			var ueq := UIKit.btn("卸下装备", "bag.unequip", "gold", 15, 48.0)
			ueq.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			ueq.pressed.connect(func() -> void: UIKit.act("unequip", "", sl))
			eq_act.add_child(ge)
			eq_act.add_child(_show_key("equip:%d" % sl, 48.0, leave))
			eq_act.add_child(ueq)
			rv.add_child(eq_act)
		else:
			rv.add_child(_move_and_sell_row(it, UIKit.s(UIKit.dict(snap, "shop"), "kind"), rerender))

			# Secondary row: the rest of the desktop's item menu. 销毁 asks first.
			var sec_r := HBoxContainer.new()
			sec_r.add_theme_constant_override("separation", 6)
			if UIKit.i(it, "qty", 1) > 1:
				var spb := UIKit.btn("拆分…", "bag.split_btn", "default", 13, 38.0)
				spb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				spb.pressed.connect(func() -> void: UIKit.act("split_bag", "", sl))
				sec_r.add_child(spb)
			if not UIKit.b(it, "bound"):
				var bnb := UIKit.btn("认主…", "bag.bind_btn", "default", 13, 38.0)
				bnb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				bnb.pressed.connect(func() -> void: UIKit.act("bind_item", "", sl))
				sec_r.add_child(bnb)
			sec_r.add_child(_show_key("bag:%d" % sl, 38.0, leave))
			var dsb := UIKit.btn("销毁", "bag.destroy_btn", "danger", 13, 38.0)
			dsb.custom_minimum_size = Vector2(78, 38)
			dsb.pressed.connect(func() -> void: UIKit.act("destroy_bag", "", sl))
			sec_r.add_child(dsb)
			rv.add_child(sec_r)

			# Large, unmistakable Primary Action Button(s) at bottom thumb zone!
			var is_eq := UIKit.b(it, "equippable")
			var is_us := UIKit.b(it, "usable")
			var stack := UIKit.i(it, "qty", 1)
			var can_batch := is_us and not is_eq and stack > 1 and not BoxScroll.is_scroll(it)
			if can_batch and bag_batch_slot == sl:
				var bt_r := HBoxContainer.new()
				bt_r.add_theme_constant_override("separation", 6)
				var bt_in := UIKit.line_edit(bag_batch_text, "使用多少个？（共%d个）" % stack, "bag.batch_input", false, 44.0)
				bt_in.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
				bt_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				bt_in.text_changed.connect(func(v: String) -> void: bag_batch_text = v)
				var bt_all := UIKit.btn("全部", "bag.batch_all", "default", 14, 44.0)
				bt_all.pressed.connect(func() -> void:
					bag_batch_text = str(stack)
					rerender.call()
				)
				var bt_ok := UIKit.btn("使用", "bag.batch_submit", "gold", 14, 44.0)
				bt_ok.pressed.connect(func() -> void:
					var typed := (bt_in.text if is_instance_valid(bt_in) else bag_batch_text).strip_edges()
					if typed.is_valid_int() and int(typed) > 0:
						UIKit.act("use_bag_many", "", sl, mini(int(typed), stack))
						bag_batch_slot = -1
						bag_batch_text = ""
						rerender.call()
				)
				bt_r.add_child(bt_in)
				bt_r.add_child(bt_all)
				bt_r.add_child(bt_ok)
				rv.add_child(bt_r)
			if is_eq or is_us:
				var pri_r := HBoxContainer.new()
				pri_r.add_theme_constant_override("separation", 8)
				if is_eq:
					var eqb := UIKit.btn("🛡 穿戴装备", "bag.equip_btn", "gold", 17, 50.0)
					eqb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
					eqb.pressed.connect(func() -> void: UIKit.act("equip_bag", "", sl))
					pri_r.add_child(eqb)
				if is_us:
					var usb := UIKit.btn("✦ 使用物品", "bag.use_btn", "gold", 17, 50.0)
					usb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
					usb.pressed.connect(func() -> void:
						if BoxScroll.is_scroll(it):
							box_scroll.ask(it)
							rerender.call()
						else:
							UIKit.act("use_bag", "", sl)
					)
					pri_r.add_child(usb)
				if can_batch:
					var bub := UIKit.btn("批量使用", "bag.batch_btn", "jade", 15, 50.0)
					bub.pressed.connect(func() -> void:
						bag_batch_slot = -1 if bag_batch_slot == sl else sl
						bag_batch_text = ""
						rerender.call()
					)
					pri_r.add_child(bub)
				rv.add_child(pri_r)

## 剩余时间 of a timed task, counted down from the last server value.
var _timer_seen: Dictionary = {}

func _task_timer(task_id: String, secs: int) -> Label:
	var seen: Dictionary = _timer_seen.get(task_id, {})
	if seen.get("secs", -1) != secs:
		seen = {"secs": secs, "at": Time.get_ticks_msec()}
		_timer_seen[task_id] = seen
	var lbl := UIKit.label("", 13, UIKit.COL_JADE, "tasks.timer")
	var tick := func() -> void:
		var left := maxi(0, secs - int((Time.get_ticks_msec() - int(seen["at"])) / 1000.0))
		lbl.text = "剩余时间：%d 秒" % left
		lbl.add_theme_color_override("font_color", UIKit.COL_JADE if left > 0 else UIKit.COL_DANGER)
	tick.call()
	var timer := Timer.new()
	timer.wait_time = 0.5
	timer.autostart = true
	timer.timeout.connect(tick)
	lbl.add_child(timer)
	return lbl

## 展示: the thing's name goes into the chat line, and whoever reads the line
## can look at the thing.
static func _show_key(place: String, height: float, leave: Callable) -> Button:
	var key := UIKit.btn("展示", "bag.show", "default", 13, height)
	key.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	key.pressed.connect(func() -> void:
		UIKit.act("chat_show", place)
		leave.call("chat")
	)
	return key
