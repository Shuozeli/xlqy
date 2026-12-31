class_name DailySheet
extends RefCounted
## 每日日常 inside the 日常活动 sheet: 今日 cards, the 每日任务 picks, 收购 and
## the week calendar. All texts and states come from the shared desktop panel
## (`daily_projection.rs`); this file only lays them out for touch.

const TABS := ["daily", "tasks", "purchase", "calendar"]

## Selected 说明 page; -1 while a 玩法指南 page is shown.
var topic := 0

func build(body: Control, tab: String, act_d: Dictionary, on_close: Callable) -> void:
	var daily := UIKit.dict(act_d, "daily")
	var tasks := UIKit.dict(daily, "tasks")
	var notice := UIKit.s(tasks, "notice") if tab in ["tasks", "purchase"] else UIKit.s(daily, "notice")
	if notice != "" and tab != "calendar":
		body.add_child(UIKit.wrap_label(notice, 13, UIKit.COL_GOLD, "daily.notice"))
	if tab == "daily":
		_chest_row(body, act_d, daily)
	elif tab in ["tasks", "purchase"] and not tasks.is_empty():
		_task_head(body, tab, tasks)
	elif tab == "calendar":
		_calendar_head(body, UIKit.dict(daily, "week"))

	var sc := ScrollContainer.new()
	sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	body.add_child(sc)
	var list := VBoxContainer.new()
	list.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	list.add_theme_constant_override("separation", 7)
	sc.add_child(list)
	match tab:
		"daily":
			_today(list, act_d, daily, on_close)
		"tasks":
			_tasks(list, tasks, on_close)
		"purchase":
			_purchases(list, tasks)
		"calendar":
			_calendar(list, UIKit.dict(daily, "week"))

# ── 今日 ─────────────────────────────────────────────────────────────────

func _chest_row(body: Control, act_d: Dictionary, daily: Dictionary) -> void:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	body.add_child(row)
	for c_v in UIKit.arr(act_d, "chests"):
		var chest: Dictionary = c_v
		var tier := UIKit.i(chest, "tier")
		var claimable := UIKit.b(chest, "claimable")
		var state := "已领" if UIKit.b(chest, "claimed") else ("可领" if claimable else "宝箱")
		var cb := UIKit.btn(
			"%d活跃 %s" % [UIKit.i(chest, "pointsRequired"), state],
			"activity.chest.%d" % tier, "gold" if claimable else "default", 13, 42.0
		)
		cb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cb.pressed.connect(func() -> void:
			if claimable:
				ClaimBurst.show(cb, "已领%d点宝箱！" % UIKit.i(chest, "pointsRequired"))
			UIKit.act("welfare_chest", "", tier)
		)
		row.add_child(cb)
	var open := UIKit.i(daily, "acceptable")
	var all := UIKit.btn("正在接取…" if UIKit.b(daily, "busy") else "一键接取(%d)" % open, "daily.accept_all", "gold", 13, 42.0)
	all.disabled = open == 0 or UIKit.b(daily, "busy")
	all.pressed.connect(func() -> void: UIKit.act("daily_accept_all"))
	row.add_child(all)

func _status_color(status: String) -> Color:
	match status:
		"claimable":
			return UIKit.COL_GOLD
		"acceptable", "done":
			return UIKit.COL_JADE
		"waiting":
			return UIKit.COL_MUTED
	return UIKit.COL_TEXT

func _today(list: Control, act_d: Dictionary, daily: Dictionary, on_close: Callable) -> void:
	var cards := UIKit.arr(daily, "cards")
	if cards.is_empty():
		list.add_child(UIKit.label("今天没有日常" if UIKit.b(daily, "loaded") else "正在读取今日日常…", 14, UIKit.COL_MUTED))
	var grid := GridContainer.new()
	grid.columns = 2
	grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	grid.add_theme_constant_override("h_separation", 8)
	grid.add_theme_constant_override("v_separation", 7)
	list.add_child(grid)
	for c_v in cards:
		grid.add_child(_card(c_v, on_close))
	_accepted(list, act_d, on_close)

func _card(card: Dictionary, on_close: Callable) -> Control:
	var id := UIKit.s(card, "id")
	var status := UIKit.s(card, "status")
	var panel := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_GOLD if status == "claimable" else UIKit.COL_GOLD_DIM, 8, 10, 6, "daily.card.%s" % id)
	panel.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	panel.add_child(row)
	var text := VBoxContainer.new()
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	text.add_theme_constant_override("separation", 2)
	row.add_child(text)
	var required := UIKit.i(card, "required")
	var progress := "  %d/%d" % [UIKit.i(card, "progress"), required] if required > 0 else ""
	text.add_child(UIKit.wrap_label("%s%s" % [UIKit.s(card, "title"), progress], 14, UIKit.COL_TEXT))
	text.add_child(UIKit.wrap_label(UIKit.s(card, "detail"), 12, UIKit.COL_MUTED))
	if UIKit.s(card, "reward") != "":
		text.add_child(UIKit.wrap_label("奖励：%s" % UIKit.s(card, "reward"), 12, UIKit.COL_JADE))
	var side := VBoxContainer.new()
	side.alignment = BoxContainer.ALIGNMENT_CENTER
	side.custom_minimum_size = Vector2(84, 0)
	row.add_child(side)
	var chip := UIKit.label(UIKit.s(card, "statusLabel"), 12, _status_color(status))
	chip.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	side.add_child(chip)
	var button := UIKit.s(card, "button")
	if button != "":
		var leaves := UIKit.b(card, "leaves")
		# 离线挂机 keeps the id older suites use.
		var hud_id := "activity.toggle_offline" if id == "offline" else "daily.card.%s.act" % id
		var act := UIKit.btn(button, hud_id, "gold" if status in ["claimable", "acceptable"] else "default", 14, 42.0)
		act.pressed.connect(func() -> void:
			UIKit.act("daily_card", id)
			if leaves:
				on_close.call()
		)
		side.add_child(act)
	return panel

## The accepted 活动任务, which can be given up here.
func _accepted(list: Control, act_d: Dictionary, on_close: Callable) -> void:
	var head := HBoxContainer.new()
	var title := UIKit.label("已接的活动任务", 14, UIKit.COL_GOLD)
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(title)
	var more := UIKit.btn("问活动大使", "activity.more_offers", "default", 13, 42.0)
	more.pressed.connect(func() -> void:
		UIKit.act("activity_ambassador", "daily")
		on_close.call()
	)
	head.add_child(more)
	list.add_child(head)
	var quests := UIKit.arr(act_d, "quests")
	if quests.is_empty():
		list.add_child(UIKit.label("现在没有", 13, UIKit.COL_MUTED))
	for k in range(quests.size()):
		var quest: Dictionary = quests[k]
		var row := HBoxContainer.new()
		var name := UIKit.wrap_label("%s  %d/%d" % [UIKit.s(quest, "title"), UIKit.i(quest, "progress"), UIKit.i(quest, "required")], 13, UIKit.COL_TEXT)
		name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(name)
		if UIKit.b(quest, "completed"):
			row.add_child(UIKit.label("已完成", 13, UIKit.COL_JADE))
		elif UIKit.b(quest, "canGiveUp"):
			var qid := UIKit.s(quest, "id")
			var rev := UIKit.i(quest, "revision")
			var drop := UIKit.btn("放弃", "activity.quest.abandon.%d" % k, "danger", 13, 42.0)
			drop.pressed.connect(func() -> void: UIKit.act("activity_abandon", qid, rev))
			row.add_child(drop)
		list.add_child(row)

# ── 每日任务 and 收购 ─────────────────────────────────────────────────────

func _task_head(body: Control, tab: String, tasks: Dictionary) -> void:
	if tab == "purchase":
		body.add_child(UIKit.wrap_label(
			"今天还能交 %d 份。每天0点换6种，所有人一样；自己挖的、买的都收。" % UIKit.i(tasks, "purchasesLeft"),
			14, UIKit.COL_GOLD, "daily.purchase.head"
		))
		return
	body.add_child(UIKit.wrap_label(
		"已选 %d/%d · 已完成 %d。每个：%s，再自选1样，+%d活跃" % [
			UIKit.i(tasks, "picked"), UIKit.i(tasks, "picks"), UIKit.i(tasks, "done"), UIKit.s(tasks, "reward"), UIKit.i(tasks, "points"),
		], 14, UIKit.COL_GOLD, "daily.tasks.head"
	))

func _task_btn(text: String, verb: String, index: int, style: String, enabled: bool, option: int = 0) -> Button:
	var id := "daily.task.%d.%s" % [index, verb]
	if verb.begins_with("pick_"):
		id = "daily.%s.%d" % [verb, option]
	var b := UIKit.btn(text, id, style, 14, 42.0)
	b.custom_minimum_size = Vector2(80, 42)
	b.disabled = not enabled
	b.pressed.connect(func() -> void: UIKit.act("daily_task", verb, index, option))
	return b

func _tasks(list: Control, tasks: Dictionary, on_close: Callable) -> void:
	if tasks.is_empty():
		list.add_child(UIKit.label("正在读取今日日常…", 14, UIKit.COL_MUTED))
		return
	var idle := not UIKit.b(tasks, "pending")
	for r_v in UIKit.arr(tasks, "rewards"):
		_reward_row(list, r_v, idle)
	var options := UIKit.arr(tasks, "options")
	if options.is_empty():
		list.add_child(UIKit.wrap_label("今天先做完旧的每日委托，明天0点换成新的每日任务", 14, UIKit.COL_MUTED))
	for o_v in options:
		_option_row(list, o_v, idle, on_close)

func _reward_row(list: Control, pick: Dictionary, idle: bool) -> void:
	var deliver := UIKit.b(pick, "deliver")
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.add_child(UIKit.label("%s自选 ×%d" % ["材料" if deliver else "杀怪", UIKit.i(pick, "count")], 14, UIKit.COL_GOLD))
	var choices := UIKit.arr(pick, "choices")
	for k in range(choices.size()):
		var b := _task_btn(str(choices[k]), "pick_deliver" if deliver else "pick_kill", 0, "gold", idle, k)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(b)
	list.add_child(row)

func _option_row(list: Control, option: Dictionary, idle: bool, on_close: Callable) -> void:
	var index := UIKit.i(option, "index")
	var state := UIKit.s(option, "state")
	var deliver := UIKit.b(option, "deliver")
	var ready := UIKit.b(option, "ready")
	var panel := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_GOLD if ready else UIKit.COL_GOLD_DIM, 8, 10, 6, "daily.task.%d" % index)
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	panel.add_child(row)
	var text := VBoxContainer.new()
	text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	text.add_theme_constant_override("separation", 2)
	row.add_child(text)
	var progress := ""
	if deliver and state != "done":
		progress = "  背包 %d/%d" % [UIKit.i(option, "progress"), UIKit.i(option, "required")]
	elif state == "chosen":
		progress = "  %d/%d" % [UIKit.i(option, "progress"), UIKit.i(option, "required")]
	text.add_child(UIKit.wrap_label(
		"[%s] %s%s" % [UIKit.s(option, "tag"), UIKit.s(option, "title"), progress],
		14, UIKit.COL_MUTED if state == "closed" else (UIKit.COL_JADE if ready else UIKit.COL_TEXT)
	))
	text.add_child(UIKit.wrap_label(UIKit.s(option, "place"), 12, UIKit.COL_MUTED))
	match state:
		"done":
			row.add_child(UIKit.label("已完成", 14, UIKit.COL_JADE))
		"chosen":
			if deliver:
				row.add_child(_task_btn("交付", "deliver", index, "gold", idle and ready))
			var go := UIKit.s(option, "go")
			if go != "":
				var b := _task_btn("前往", "go", index, "default", true)
				if go == "walk":
					b.pressed.connect(func() -> void: on_close.call())
				row.add_child(b)
			row.add_child(_task_btn("退掉", "drop", index, "default", idle))
		_:
			row.add_child(_task_btn("选这个", "choose", index, "gold", idle and state == "open"))
	list.add_child(panel)

func _purchases(list: Control, tasks: Dictionary) -> void:
	if tasks.is_empty():
		list.add_child(UIKit.label("正在读取今日日常…", 14, UIKit.COL_MUTED))
		return
	var can_sell := not UIKit.b(tasks, "pending") and UIKit.i(tasks, "purchasesLeft") > 0
	for p_v in UIKit.arr(tasks, "purchases"):
		var p: Dictionary = p_v
		var index := UIKit.i(p, "index")
		var enough := UIKit.i(p, "have") >= UIKit.i(p, "count")
		var panel := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_GOLD if enough and can_sell else UIKit.COL_GOLD_DIM, 8, 10, 6, "daily.purchase.%d" % index)
		var col := VBoxContainer.new()
		col.add_theme_constant_override("separation", 4)
		panel.add_child(col)
		col.add_child(UIKit.wrap_label(
			"[%s] %s ×%d（%d级）  背包 %d" % [UIKit.s(p, "tag"), UIKit.s(p, "material"), UIKit.i(p, "count"), UIKit.i(p, "rank"), UIKit.i(p, "have")],
			14, UIKit.COL_JADE if enough else UIKit.COL_TEXT
		))
		col.add_child(UIKit.wrap_label(UIKit.s(p, "place"), 12, UIKit.COL_MUTED))
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		col.add_child(row)
		for choice in [["sell", UIKit.s(p, "reward")], ["sell_pet", UIKit.s(p, "petReward")]]:
			if choice[1] == "":
				continue
			var b := _task_btn("换 %s" % choice[1], choice[0], index, "gold" if choice[0] == "sell" else "default", can_sell and enough)
			b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			row.add_child(b)
		list.add_child(panel)

# ── 日历 ─────────────────────────────────────────────────────────────────

func _calendar_head(body: Control, week: Dictionary) -> void:
	if UIKit.s(week, "banner") != "":
		body.add_child(UIKit.wrap_label(UIKit.s(week, "banner"), 14, UIKit.COL_GOLD, "daily.calendar.banner"))
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	body.add_child(row)
	for d_v in UIKit.arr(week, "days"):
		var day: Dictionary = d_v
		var weekday := UIKit.i(day, "weekday")
		var b := UIKit.btn(
			"%s%s %d项" % [UIKit.s(day, "label"), "·今天" if UIKit.b(day, "today") else "", UIKit.i(day, "events")],
			"daily.day.%d" % weekday, "active" if UIKit.b(day, "selected") else "default", 13, 42.0
		)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.pressed.connect(func() -> void: UIKit.act("daily_day", "", weekday))
		row.add_child(b)

func _calendar(list: Control, week: Dictionary) -> void:
	if not UIKit.b(week, "loaded"):
		list.add_child(UIKit.label("正在读取活动日历…", 14, UIKit.COL_MUTED))
		return
	for s_v in UIKit.arr(week, "slots"):
		var slot: Dictionary = s_v
		var status := UIKit.s(slot, "status")
		var col := UIKit.COL_TEXT
		if status == "ended":
			col = UIKit.COL_MUTED
		elif status in ["running", "next"]:
			col = UIKit.COL_GOLD
		var panel := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_GOLD if status in ["running", "next"] else UIKit.COL_GOLD_DIM, 6, 10, 5)
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 10)
		panel.add_child(row)
		var hours := UIKit.label(UIKit.s(slot, "hours"), 14, col)
		hours.custom_minimum_size = Vector2(130, 0)
		row.add_child(hours)
		var text := VBoxContainer.new()
		text.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(text)
		var names := " · ".join(PackedStringArray(UIKit.arr(slot, "names")))
		text.add_child(UIKit.wrap_label(names + ("（每周）" if UIKit.b(slot, "weekly") else ""), 14, col))
		text.add_child(UIKit.wrap_label("、".join(PackedStringArray(UIKit.arr(slot, "places"))), 12, UIKit.COL_MUTED))
		row.add_child(UIKit.label(UIKit.s(slot, "statusLabel"), 13, col))
		list.add_child(panel)
