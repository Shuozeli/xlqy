class_name ActivitySheet
extends RefCounted

## 日常活动 sheet: daily/tasks/purchase/calendar (via DailySheet), welfare,
## weekly/season/achievements, dungeon/trials, and guide topics.

var daily := DailySheet.new()

func open() -> void:
	daily.topic = 0

func build(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var act_d := UIKit.dict(snap, "activity")
	var cur_tab := UIKit.s(act_d, "activeTab", "daily")
	var pts := UIKit.i(act_d, "points", 0)
	var pts_cap := UIKit.i(act_d, "pointsCap", 100)
	var unsigned_today := UIKit.b(act_d, "unsignedToday", false)

	var daily_tabs := UIKit.arr(UIKit.dict(act_d, "daily"), "tabs")
	var tabs: Array = [{"id": "daily", "label": "今日"}]
	if daily_tabs.has("tasks"):
		tabs.append({"id": "tasks", "label": "每日任务"})
		tabs.append({"id": "purchase", "label": "收购"})
	tabs.append_array([
		{"id": "calendar", "label": "日历"},
		{"id": "welfare", "label": "签到"},
		{"id": "weekly", "label": "周常"},
		{"id": "dungeon", "label": "试炼"},
		{"id": "guide", "label": "说明"},
	])
	var sh := UIKit.make_sheet(
		"sheet.activity",
		"日常活动",
		tabs,
		cur_tab,
		func(tid: String) -> void: UIKit.act("activity_tab", tid),
		on_close
	)
	host.add_child(sh["root"])

	var hr: HBoxContainer = sh["header_right"]
	hr.add_child(UIKit.label("活跃：%d/%d" % [pts, pts_cap], 12, UIKit.COL_JADE))
	var sign_b := UIKit.btn(
		"✦ 每日签到" if unsigned_today else "✓ 已签到",
		"activity.signin",
		"gold" if unsigned_today else "default",
		12,
		38.0
	)
	sign_b.pressed.connect(func() -> void:
		if unsigned_today:
			ClaimBurst.show(sign_b, "今日签到成功！")
		UIKit.act("welfare_signin")
	)
	hr.add_child(sign_b)

	var body: VBoxContainer = sh["body"]
	var notice := UIKit.s(act_d, "notice")
	if notice != "" and not daily.TABS.has(cur_tab):
		body.add_child(UIKit.label(notice, 12, UIKit.COL_GOLD))

	if daily.TABS.has(cur_tab):
		daily.build(body, cur_tab, act_d, on_close)
		return

	if cur_tab == "guide":
		_build_guide(body, host, snap, act_d, on_close)
		return

	var parts := PageKit.list("", 8)
	body.add_child(parts[0])
	var content: VBoxContainer = parts[1]

	if cur_tab == "welfare":
		_build_welfare(content, act_d)
	elif cur_tab == "weekly":
		_build_weekly(content, act_d)
	elif cur_tab == "dungeon":
		_build_dungeon(content, act_d, on_close)

func _build_guide(body: VBoxContainer, host: Control, snap: Dictionary, act_d: Dictionary, on_close: Callable) -> void:
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 10)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)

	var guides := UIKit.arr(act_d, "guides")
	var sel_idx := clampi(UIKit.i(act_d, "guideEntry", 0), 0, maxi(0, guides.size() - 1))

	var left := PageKit.list("", 5, 280.0)
	split.add_child(left[0])
	var lv: VBoxContainer = left[1]

	var topics := UIKit.arr(UIKit.dict(act_d, "daily"), "topics")
	for k in range(topics.size()):
		var tb := UIKit.btn(UIKit.s(topics[k], "title"), "activity.topic.%d" % k, "active" if k == daily.topic else "default", 13, 42.0)
		tb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		tb.pressed.connect(func() -> void:
			daily.topic = k
			UIKit.clear_children(host)
			build(host, snap, on_close)
		)
		lv.add_child(tb)
	for g_v in guides:
		var g: Dictionary = g_v
		var gidx := UIKit.i(g, "idx")
		var gb := UIKit.btn(
			UIKit.s(g, "title"),
			"activity.guide.%d" % gidx,
			"active" if gidx == sel_idx and daily.topic < 0 else "default",
			13,
			42.0
		)
		gb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		gb.pressed.connect(func() -> void:
			daily.topic = -1
			UIKit.clear_children(host)
			build(host, snap, on_close)
			UIKit.act("activity_guide_select", "", gidx)
		)
		lv.add_child(gb)

	var right := PageKit.list("", 6)
	split.add_child(right[0])
	var rv: VBoxContainer = right[1]

	if daily.topic >= 0 and daily.topic < topics.size():
		var topic: Dictionary = topics[daily.topic]
		rv.add_child(UIKit.label(UIKit.s(topic, "title"), 15, UIKit.COL_GOLD))
		rv.add_child(UIKit.wrap_label(UIKit.s(topic, "lead"), 13, UIKit.COL_JADE))
		for ln_v in UIKit.arr(topic, "lines"):
			rv.add_child(UIKit.wrap_label(str(ln_v), 13, UIKit.COL_TEXT))
	elif sel_idx < guides.size() and typeof(guides[sel_idx]) == TYPE_DICTIONARY:
		var sel_g: Dictionary = guides[sel_idx]
		rv.add_child(UIKit.label(UIKit.s(sel_g, "title"), 14, UIKit.COL_GOLD))
		for sec_v in UIKit.arr(sel_g, "sections"):
			var sec: Dictionary = sec_v
			var card := UIKit.card_panel()
			var cv := VBoxContainer.new()
			cv.add_theme_constant_override("separation", 3)
			cv.add_child(UIKit.label(UIKit.s(sec, "heading"), 12, UIKit.COL_JADE))
			for ln_v in UIKit.arr(sec, "lines"):
				cv.add_child(UIKit.wrap_label(str(ln_v), 12, UIKit.COL_TEXT))
			card.add_child(cv)
			rv.add_child(card)
	else:
		rv.add_child(UIKit.label("暂无指南", 12, UIKit.COL_MUTED))

func _build_welfare(content: VBoxContainer, act_d: Dictionary) -> void:
	var wf := UIKit.dict(act_d, "welfare")
	var signed_today := UIKit.b(wf, "signedToday")
	var top_c := UIKit.card_panel()
	var th := HBoxContainer.new()
	var tv := VBoxContainer.new()
	tv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	tv.add_child(UIKit.label("每月签到 · 本月已签 %d 天" % UIKit.i(wf, "signedCount", 0), 13, UIKit.COL_GOLD))
	tv.add_child(UIKit.wrap_label(UIKit.s(wf, "signDailyContents", "每日签到可得钱与元神，累签解锁天兽令与强化宝石"), 12, UIKit.COL_MUTED))
	th.add_child(tv)
	var wsb := UIKit.btn("今日已签 ✓" if signed_today else "立即签到", "activity.welfare.signin", "gold", 12, 38.0)
	wsb.disabled = signed_today
	wsb.pressed.connect(func() -> void:
		ClaimBurst.show(wsb, "今日签到成功！")
		UIKit.act("welfare_signin")
	)
	th.add_child(wsb)
	top_c.add_child(th)
	content.add_child(top_c)

	var ms_row := HBoxContainer.new()
	ms_row.add_theme_constant_override("separation", 6)
	for m_v in UIKit.arr(wf, "milestones"):
		var m: Dictionary = m_v
		var mc := UIKit.card_panel()
		mc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var mv := VBoxContainer.new()
		mv.add_child(UIKit.label("累签 %d 天 %s" % [UIKit.i(m, "days"), "✓" if UIKit.b(m, "reached") else ""], 12, UIKit.COL_GOLD))
		mv.add_child(UIKit.wrap_label(UIKit.s(m, "contents", "钱与天兽令"), 12, UIKit.COL_MUTED))
		mc.add_child(mv)
		ms_row.add_child(mc)
	content.add_child(ms_row)

	var days_grid := GridContainer.new()
	days_grid.columns = 10
	days_grid.add_theme_constant_override("h_separation", 4)
	days_grid.add_theme_constant_override("v_separation", 4)
	days_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var m_days := UIKit.i(wf, "signMonthDays", 30)
	var mask := UIKit.i(wf, "signMask", 0)
	var today_d := UIKit.i(wf, "signToday", 0)
	for idx in range(m_days):
		var day := idx + 1
		var signed := ((mask & (1 << idx)) != 0)
		var is_today := (day == today_d)
		var db := UIKit.btn(
			"%d%s" % [day, "✓" if signed else ("今" if is_today else "")],
			"activity.sign_day.%d" % day,
			"jade" if signed else ("gold" if is_today else "default"),
			11,
			38.0
		)
		db.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		db.pressed.connect(func() -> void:
			if is_today and not signed:
				ClaimBurst.show(db, "今日签到成功！")
				UIKit.act("welfare_signin")
		)
		days_grid.add_child(db)
	content.add_child(days_grid)

	content.add_child(UIKit.label(
		"账号领奖角色：%d/%d" % [
			UIKit.i(wf, "accountClaimers", 0),
			UIKit.i(wf, "accountClaimersMax", 2),
		],
		11,
		UIKit.COL_MUTED
	))

func _build_weekly(content: VBoxContainer, act_d: Dictionary) -> void:
	var wk := UIKit.dict(act_d, "weekly")
	content.add_child(UIKit.label("本周活跃度：%d / 700（每周一 00:00 重置）" % UIKit.i(wk, "weekPoints", 0), 13, UIKit.COL_GOLD))
	var w_row := HBoxContainer.new()
	w_row.add_theme_constant_override("separation", 8)
	var w_chests := UIKit.arr(wk, "chests")
	var def_reqs := [300, 500, 700]
	for idx in range(3):
		var ch: Dictionary = w_chests[idx] if idx < w_chests.size() and typeof(w_chests[idx]) == TYPE_DICTIONARY else {}
		var tier := UIKit.i(ch, "tier", idx)
		var req_p: int = UIKit.i(ch, "pointsRequired", def_reqs[idx])
		var clm := UIKit.b(ch, "claimed")
		var clb := UIKit.b(ch, "claimable")
		var wb := UIKit.btn(
			"🏆 %d周宝箱 %s" % [req_p, "(已领)" if clm else ("(可领)" if clb else "")],
			"activity.weekly.%d" % tier,
			"gold" if clb else "default",
			12,
			38.0
		)
		wb.pressed.connect(func() -> void:
			if clb:
				ClaimBurst.show(wb, "已领%d点周宝箱！" % req_p)
			UIKit.act("welfare_weekly_chest", "", tier)
		)
		var wv := VBoxContainer.new()
		wv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		wv.add_theme_constant_override("separation", 3)
		wv.add_child(wb)
		if UIKit.s(ch, "contents") != "":
			wv.add_child(UIKit.wrap_label(UIKit.s(ch, "contents"), 12, UIKit.COL_MUTED, "activity.weekly.%d.contents" % tier))
		w_row.add_child(wv)
	content.add_child(w_row)

	var sc_card := UIKit.card_panel()
	var sch := HBoxContainer.new()
	var scv := VBoxContainer.new()
	scv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scv.add_child(UIKit.label(
		"%s · 免费仙途战令 Lv.%d/%d" % [
			UIKit.s(wk, "seasonName", "第一赛季"),
			UIKit.i(wk, "seasonLevel", 0),
			UIKit.i(wk, "seasonLevelMax", 50),
		],
		13,
		UIKit.COL_GOLD
	))
	sch.add_child(scv)
	var clm_lv := UIKit.i(wk, "claimableSeasonLevels", 0)
	var sb_all := UIKit.btn("一键领取(%d)" % clm_lv if clm_lv > 0 else "暂无待领", "activity.season_claim_all", "gold", 12, 38.0)
	sb_all.disabled = (clm_lv <= 0)
	sb_all.pressed.connect(func() -> void:
		ClaimBurst.show(sb_all, "已领取赛季奖励！")
		UIKit.act("activity_season_claim_all")
	)
	sch.add_child(sb_all)
	sc_card.add_child(sch)
	content.add_child(sc_card)
	content.add_child(_season_milestones(wk))

	for a_v in UIKit.arr(wk, "achievements"):
		var a: Dictionary = a_v
		var aid := UIKit.s(a, "id")
		var ac := UIKit.card_panel()
		var ah := HBoxContainer.new()
		var av := VBoxContainer.new()
		av.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		av.add_child(UIKit.label("%s (%d/%d)" % [UIKit.s(a, "name"), UIKit.i(a, "progress"), UIKit.i(a, "target")], 12, UIKit.COL_TEXT))
		av.add_child(UIKit.label("%s · 奖励：%s" % [UIKit.s(a, "desc"), UIKit.s(a, "contents")], 11, UIKit.COL_MUTED))
		ah.add_child(av)
		var achieved := UIKit.b(a, "achieved")
		var a_clm := UIKit.b(a, "claimed")
		if achieved and not a_clm:
			var acb := UIKit.btn("领取", "activity.achievement.%s" % aid, "gold", 11, 38.0)
			acb.pressed.connect(func() -> void: UIKit.act("activity_achievement_claim", aid))
			ah.add_child(acb)
		else:
			ah.add_child(UIKit.label("已领取" if a_clm else "进行中", 11, UIKit.COL_JADE if a_clm else UIKit.COL_MUTED))
		ac.add_child(ah)
		content.add_child(ac)

func _build_dungeon(content: VBoxContainer, act_d: Dictionary, on_close: Callable) -> void:
	var dg := UIKit.dict(act_d, "dungeon")
	var tw_card := UIKit.card_panel()
	var twh := HBoxContainer.new()
	var twv := VBoxContainer.new()
	twv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	var top_fl := UIKit.i(dg, "towerTopFloor", 0)
	twv.add_child(UIKit.label(
		"🏯 通天塔 · 周常爬塔挑战%s" % [("（共 %d 层）" % top_fl) if top_fl > 0 else ""],
		13,
		UIKit.COL_GOLD
	))
	twv.add_child(UIKit.label("核心产出：钱 · 天兽令 · 强化宝石（周日24:00周榜结算）· 每日首层 +10 活跃", 11, UIKit.COL_JADE))
	twh.add_child(twv)
	var sp_ex := UIKit.btn("灵兽使者兑换", "activity.spirit_exchange", "default", 12, 38.0)
	sp_ex.pressed.connect(func() -> void:
		UIKit.act("activity_ambassador", "spirit")
		on_close.call()
	)
	var tw_en := UIKit.btn("入塔 / 扫荡 ▸", "activity.tower_enter", "gold", 12, 38.0)
	tw_en.pressed.connect(func() -> void:
		UIKit.act("activity_ambassador", "tower")
		on_close.call()
	)
	twh.add_child(sp_ex)
	twh.add_child(tw_en)
	tw_card.add_child(twh)
	content.add_child(tw_card)

	var tr_row := HBoxContainer.new()
	tr_row.add_theme_constant_override("separation", 8)
	var trial_cards := [
		{"idx": 0, "title": "灵兽谷 · 宠物闯层", "sub": "产出：兽魂石 · 灵泉露 · 宠物经验丹（每日2次）"},
		{"idx": 1, "title": "御风台 · 坐骑升阶竞速", "sub": "产出：坐骑灵羽 · 无瑕升级宝石（每日2次）"},
	]
	var diffs := UIKit.arr(dg, "trialDifficulty")
	var trials := UIKit.arr(dg, "trials")
	for tc in trial_cards:
		var tidx: int = tc["idx"]
		var sel_diff := int(diffs[tidx]) if tidx < diffs.size() else 0
		sel_diff = clampi(sel_diff, 0, 2)
		var s_rew := ""
		var diff_labels: Array = ["普通", "困难", "噩梦"]
		if tidx < trials.size() and typeof(trials[tidx]) == TYPE_DICTIONARY:
			s_rew = UIKit.s(trials[tidx], "rewardLine")
			var names := UIKit.arr(trials[tidx], "choiceLabels")
			if names.size() == 3:
				diff_labels = names
		var card := UIKit.card_panel()
		card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var cv := VBoxContainer.new()
		cv.add_theme_constant_override("separation", 6)
		cv.add_child(UIKit.label(tc["title"], 13, UIKit.COL_GOLD))
		cv.add_child(UIKit.label(tc["sub"], 11, UIKit.COL_MUTED))
		var d_row := HBoxContainer.new()
		d_row.add_theme_constant_override("separation", 5)
		for di in range(3):
			var cap_di := di
			var db := UIKit.btn(
				str(diff_labels[di]),
				"activity.trial.%d.diff.%d" % [tidx, di],
				"gold" if sel_diff == di else "default",
				11,
				38.0
			)
			db.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			db.pressed.connect(func() -> void: UIKit.act("activity_trial_diff", "", tidx, cap_di))
			d_row.add_child(db)
		cv.add_child(d_row)
		if s_rew != "":
			cv.add_child(UIKit.wrap_label(s_rew, 11, UIKit.COL_JADE))
		var eb := UIKit.btn("进入挑战（%s）" % diff_labels[sel_diff], "activity.trial.%d.enter" % tidx, "gold", 12, 38.0)
		eb.pressed.connect(func() -> void:
			UIKit.act("activity_trial_enter", "", tidx)
			on_close.call()
		)
		cv.add_child(eb)
		card.add_child(cv)
		tr_row.add_child(card)
	content.add_child(tr_row)

## 10、25、40、50 级 of the season, as the four cards of the desktop.
static func _season_milestones(wk: Dictionary) -> Control:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	for m_v in UIKit.arr(wk, "seasonMilestones"):
		var m: Dictionary = m_v
		var reached := UIKit.b(m, "reached")
		var state := "已领取" if UIKit.b(m, "claimed") else ("可以领取" if reached else "未达到")
		var edge := UIKit.COL_JADE if reached else UIKit.COL_GOLD_DIM
		var card := UIKit.card_panel(UIKit.COL_BG_CARD, edge, 8, 10, 6, "activity.season.%d" % UIKit.i(m, "level"))
		card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var v := VBoxContainer.new()
		v.add_child(UIKit.label("Lv.%d · %s" % [UIKit.i(m, "level"), state], 13, UIKit.COL_JADE if reached else UIKit.COL_TEXT))
		v.add_child(UIKit.wrap_label(UIKit.s(m, "contents"), 12, UIKit.COL_MUTED))
		card.add_child(v)
		row.add_child(card)
	return row
