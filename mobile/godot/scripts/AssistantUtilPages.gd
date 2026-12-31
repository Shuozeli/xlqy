class_name AssistantUtilPages
extends RefCounted

## Utility & runtime pages of `AssistantSheet`: 喊话, 兑换学艺, 物品, 任务, 统计.

const CHAT_SECONDS := [10, 20, 30, 40, 50, 60, 100, 200, 300, 500]
const CHANNELS := ["公聊", "区域", "附近", "组队", "帮派"]
const CONTAINERS := [[1, "包裹"], [0, "装备"], [2, "仓库"], [3, "摆摊"], [4, "合成"], [5, "交易"]]

# ── 喊话 ────────────────────────────────────────────────────────────────────

static func page_chat(s: AssistantSheet, page: VBoxContainer) -> void:
	var on := UIKit.b(s._asst, "autoChat")
	var lines := AssistantCombatPages.split_lines(UIKit.s(s._asst, "chatLines"))
	if s.chat_edit_index >= lines.size():
		s.chat_edit_index = -1
	var card := s._card()
	var top := s._row()
	top.add_child(s._set_switch("自动喊话", on, "assistant.chat_toggle", "chat.enabled"))
	top.add_child(s._small("每"))
	top.add_child(s._stepper(UIKit.i(s._asst, "chatInterval", 60), "秒", CHAT_SECONDS, "assistant.chat.interval",
		"chat.interval", "隔几秒喊一句", 1, 3600))
	card.add_child(top)
	var opts: Array = []
	for ci in range(CHANNELS.size()):
		opts.append([ci, CHANNELS[ci]])
	card.add_child(s._seg(opts, UIKit.i(s._asst, "chatChannel"), "assistant.chat.channel", func(v: int) -> void: s._write("chat.channel", v)))
	if on and lines.is_empty():
		card.add_child(UIKit.wrap_label("还没写喊话内容，现在什么都不会喊。", 12, UIKit.COL_DANGER))
	page.add_child(card.get_parent())

	var lc := s._card("喊话内容，一句一句轮着喊")
	var editing := s.chat_edit_index
	var submit := func() -> void:
		var text := str(s.drafts.get("chat", "")).strip_edges()
		if text == "":
			return
		var next := lines.duplicate()
		if editing >= 0:
			next[editing] = text
		else:
			next.append(text)
		s.drafts.erase("chat")
		s.chat_edit_index = -1
		s._write_text("chat.lines", "\n".join(PackedStringArray(next)))
		s._rerender()
	var ir := s._row()
	ir.add_child(s._input("chat", "想喊什么，写在这里", "assistant.chat_input", submit))
	var ab := UIKit.btn("改好了" if editing >= 0 else "加一句", "assistant.chat_add", "jade", 13, 42.0)
	ab.pressed.connect(submit)
	ir.add_child(ab)
	lc.add_child(ir)
	for li in range(lines.size()):
		var r := s._row()
		var line: String = lines[li]
		var eb := UIKit.btn("%d. %s" % [li + 1, line], "assistant.chat.line.%d" % li, "active" if editing == li else "subtle", 13, 42.0)
		eb.add_theme_color_override("font_color", UIKit.COL_TEXT)
		eb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		eb.clip_text = true
		eb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		eb.pressed.connect(func() -> void:
			s.chat_edit_index = li
			s.drafts["chat"] = line
			s._rerender()
		)
		r.add_child(eb)
		var db := UIKit.btn("删掉", "assistant.chat.line.%d.delete" % li, "danger", 12, 42.0)
		db.pressed.connect(func() -> void:
			var next := lines.duplicate()
			next.remove_at(li)
			s.chat_edit_index = -1
			s.drafts.erase("chat")
			s._write_text("chat.lines", "\n".join(PackedStringArray(next)))
		)
		r.add_child(db)
		lc.add_child(r)
	page.add_child(lc.get_parent())

# ── 兑换学艺 ────────────────────────────────────────────────────────────────

static func page_exchange(s: AssistantSheet, page: VBoxContainer) -> void:
	var kind := UIKit.i(s._asst, "exchangeKind")
	var busy := UIKit.b(s._asst, "exchanging")
	var ex := s._card("自动兑换", "在杭州城用。自动跑到藏仙或试炼仙子那里，把包裹里的东西换完。")
	ex.add_child(s._seg([[0, "谪仙露"], [1, "魔魄"], [2, "试炼石"]], kind, "assistant.exchange.kind",
		func(v: int) -> void: UIKit.act("assistant_exchange_select", "", v)))
	var r := s._row()
	var start := UIKit.btn("▶ 开始兑换", "assistant.exchange.start", "jade", 14, 44.0)
	start.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	start.disabled = busy
	start.pressed.connect(func() -> void: UIKit.act("assistant_exchange", "", kind))
	r.add_child(start)
	var stop := UIKit.btn("■ 停止兑换", "assistant.exchange.stop", "danger", 14, 44.0)
	stop.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	stop.disabled = not busy
	stop.pressed.connect(func() -> void: UIKit.act("assistant_exchange", "", -1))
	r.add_child(stop)
	ex.add_child(r)
	page.add_child(ex.get_parent())

	var lc := s._card("学习助手", "点一下就打开学技能的对话，不用跑去找师父。")
	lc.add_child(s._seg([[0, "释家"], [1, "儒家"], [2, "道家"], [3, "生活"]], -1,
		"assistant.learn", func(v: int) -> void:
			UIKit.act("assistant_learn", "", v)
			s._on_close.call()
	))
	page.add_child(lc.get_parent())

# ── 物品 ────────────────────────────────────────────────────────────────────

static func page_items(s: AssistantSheet, page: VBoxContainer) -> void:
	var items_d := UIKit.dict(s._asst, "items")
	page.add_child(s._seg(CONTAINERS, UIKit.i(items_d, "container", 1), "assistant.items.container",
		func(v: int) -> void: UIKit.act("assistant_items_op", "container", v)))
	var bar := s._row()
	var shop_b := UIKit.btn("打开商店", "assistant.items.shop", "default", 13, 42.0)
	shop_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	shop_b.pressed.connect(func() -> void:
		var opts: Array = []
		var shops := UIKit.arr(items_d, "shops")
		for si in range(shops.size()):
			opts.append({"label": str(shops[si]), "value": si})
		s._open_picker({
			"title": "打开哪家商店", "choices": opts, "current": UIKit.i(items_d, "shop"),
			"hud": "assistant.items.shop",
			"cb": func(v: Variant) -> void: UIKit.act("assistant_items_op", "shop", int(v)),
		})
	)
	bar.add_child(shop_b)
	var st_b := UIKit.btn("打开仓库", "assistant.items.storage", "default", 13, 42.0)
	st_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	st_b.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "storage"))
	bar.add_child(st_b)
	var rk_b := UIKit.btn("查看排行", "assistant.items.ranking", "default", 13, 42.0)
	rk_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rk_b.pressed.connect(func() -> void:
		UIKit.act("ranking_open")
		s.open_sheet.call("ranking")
	)
	bar.add_child(rk_b)
	page.add_child(bar)
	var fb := UIKit.s(items_d, "feedback")
	if fb != "":
		page.add_child(UIKit.wrap_label(fb, 12, UIKit.COL_GOLD))
	var can_use := UIKit.b(items_d, "canActivate")
	if not can_use:
		page.add_child(UIKit.label("只有包裹里的东西能在这里使用和卖掉", 12, UIKit.COL_MUTED))
	var rows := UIKit.arr(items_d, "rows")
	if rows.is_empty():
		page.add_child(UIKit.label("这一栏是空的", 13, UIKit.COL_MUTED))
	for r_v in rows:
		var it: Dictionary = r_v
		var idx := UIKit.i(it, "idx")
		var sel := UIKit.b(it, "selected")
		var r := s._row()
		var rb := HintCard.item_button(it, _item_text(UIKit.arr(it, "columns"), sel), "assistant.items.row.%d" % idx, "active" if sel else "subtle", 13, 56.0)
		rb.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "select", idx))
		r.add_child(rb)
		if sel and can_use:
			var ub := UIKit.btn("使用", "assistant.items.use", "jade", 13, 42.0)
			ub.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "use", -1))
			r.add_child(ub)
			var sb := UIKit.btn("卖掉", "assistant.items.sell", "danger", 13, 42.0)
			sb.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "sell", -1))
			r.add_child(sb)
		page.add_child(r)

## The desktop's nine columns as two lines: what the thing is, then its
## qualities; the long 说明 in full for the chosen row alone.
static func _item_text(columns: Array, full: bool) -> String:
	if columns.size() < 9:
		return ""
	var named := func(at: int) -> String: return "%s %s" % [columns[at][0], columns[at][1]]
	var first := "%s ×%s    %s" % [columns[0][1], columns[2][1], columns[1][1]]
	var more: PackedStringArray = []
	for at in [3, 4, 5, 6, 7]:
		if str(columns[at][1]) != "":
			more.append(named.call(at))
	var text := first + "\n" + " · ".join(more)
	if full and str(columns[8][1]) != "":
		text += "\n" + named.call(8)
	return text

# ── 任务 ────────────────────────────────────────────────────────────────────

static func page_tasks(s: AssistantSheet, page: VBoxContainer) -> void:
	var td := UIKit.dict(s._asst, "tasks")
	var sel_npc := UIKit.s(td, "selectedNpc")
	var bar := s._row()
	var map_l := UIKit.label("这张图的任务：%s" % UIKit.s(td, "listedMap", UIKit.s(UIKit.dict(s._snap, "hero"), "map")), 13, UIKit.COL_GOLD)
	map_l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bar.add_child(map_l)
	var who := UIKit.btn(sel_npc if sel_npc != "" else "找人", "assistant.tasks.npc", "gold" if sel_npc != "" else "default", 13, 42.0)
	who.pressed.connect(func() -> void:
		var opts: Array = []
		for n in UIKit.arr(td, "npcs"):
			opts.append({"label": str(n), "value": str(n)})
		s._open_picker({
			"title": "要找谁", "choices": opts, "current": sel_npc, "columns": 4,
			"hud": "assistant.tasks.npc", "empty": "先点「刷新」，才有这张图的人名。",
			"cb": func(v: Variant) -> void: UIKit.act("assistant_tasks_op", "select:%s" % str(v)),
		})
	)
	bar.add_child(who)
	var rf := UIKit.btn("刷新", "assistant.tasks.refresh", "default", 13, 42.0)
	rf.pressed.connect(func() -> void: UIKit.act("assistant_tasks_op", "refresh"))
	bar.add_child(rf)
	var nv := UIKit.btn("走过去", "assistant.tasks.navigate", "jade", 13, 42.0)
	nv.disabled = sel_npc == ""
	nv.pressed.connect(func() -> void:
		UIKit.act("assistant_tasks_op", "nav:%s" % sel_npc)
		s._on_close.call()
	)
	bar.add_child(nv)
	page.add_child(bar)
	var fb := UIKit.s(td, "feedback")
	if fb != "":
		page.add_child(UIKit.wrap_label(fb, 12, UIKit.COL_GOLD))

	var rows := UIKit.arr(td, "rows")
	if rows.is_empty():
		page.add_child(UIKit.label("还没有列表，点「刷新」", 13, UIKit.COL_MUTED))
		return
	page.add_child(UIKit.label("点一个任务就选中发任务的人，再点「走过去」", 12, UIKit.COL_MUTED))
	for ti in range(rows.size()):
		var t: Dictionary = rows[ti]
		var npc := UIKit.s(t, "npc")
		# No number yet is not the same as never done.
		var done := "    待同步"
		if t.get("completed") != null:
			done = "    完成过 %d 次" % UIKit.i(t, "completed")
		var b := UIKit.btn(
			"%d 级  %s    %s%s" % [UIKit.i(t, "level"), UIKit.s(t, "name"), npc, done],
			"assistant.tasks.row.%d" % ti, "active" if npc == sel_npc else "subtle", 13, 40.0)
		b.add_theme_color_override("font_color", UIKit.COL_TEXT)
		b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		b.clip_text = true
		b.pressed.connect(func() -> void: UIKit.act("assistant_tasks_op", "select:%s" % npc))
		page.add_child(b)

# ── 统计 ────────────────────────────────────────────────────────────────────

static func duration(sec: int) -> String:
	if sec >= 3600:
		return "%d 小时 %d 分" % [sec / 3600, sec % 3600 / 60]
	if sec >= 60:
		return "%d 分 %d 秒" % [sec / 60, sec % 60]
	return "%d 秒" % sec

static func stats_text(asst: Dictionary) -> String:
	var text := "挂机 %s，其中打怪 %s\n击败 %d · 死亡 %d · 经验 %d · 元神 %d\n捡 %d 次 · 采 %d 次 · 挖 %d 次 · 剥 %d 次" % [
		duration(UIKit.i(asst, "statsRunningSec")), duration(UIKit.i(asst, "statsCombatSec")),
		UIKit.i(asst, "statsKills"), UIKit.i(asst, "statsDeaths"),
		UIKit.i(asst, "statsExp"), UIKit.i(asst, "statsNumen"),
		UIKit.i(asst, "statsPickups"), UIKit.i(asst, "statsGathers"),
		UIKit.i(asst, "statsMines"), UIKit.i(asst, "statsSkins"),
	]
	var hourly := UIKit.arr(asst, "statsHourly")
	return text if hourly.is_empty() else text + "\n" + " · ".join(PackedStringArray(hourly))

static func page_stats(s: AssistantSheet, page: VBoxContainer) -> void:
	var card := s._card()
	var r := s._row()
	card.add_child(r)
	s._stats_lbl = UIKit.wrap_label(stats_text(s._asst), 13, UIKit.COL_TEXT, "assistant.stats")
	r.add_child(s._stats_lbl)
	var ref := UIKit.btn("刷新", "assistant.stats_refresh", "default", 13, 42.0)
	ref.pressed.connect(func() -> void: UIKit.act("assistant_stats", "refresh"))
	r.add_child(ref)
	var clr := UIKit.btn("重新算", "assistant.stats_clear", "danger", 13, 42.0)
	clr.pressed.connect(func() -> void: UIKit.act("assistant_stats", "clear"))
	clr.custom_minimum_size = Vector2(104, 42)
	if s._wait("stats") != "":
		clr.disabled = true
		LoadingRing.on_button(clr, s._wait("stats"))
	r.add_child(clr)
	page.add_child(card.get_parent())
	var cols := s._row(10)
	for spec in [["打了哪些怪", "namedKills"], ["捡了什么", "namedItems"], ["用了什么", "namedUses"]]:
		var c := s._card(spec[0])
		var list := UIKit.arr(s._asst, spec[1])
		if list.is_empty():
			c.add_child(UIKit.label("还没有", 12, UIKit.COL_MUTED))
		for n_v in list:
			var n: Dictionary = n_v
			var lr := s._row()
			var nl := UIKit.label(UIKit.s(n, "name"), 12, UIKit.COL_TEXT)
			nl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			nl.clip_text = true
			lr.add_child(nl)
			lr.add_child(UIKit.label("%d" % UIKit.i(n, "amount"), 12, UIKit.COL_GOLD))
			c.add_child(lr)
		cols.add_child(c.get_parent())
	page.add_child(cols)
