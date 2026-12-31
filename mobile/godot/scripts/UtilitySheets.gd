class_name UtilitySheets
extends RefCounted

## 帮派榜 lists guilds, not people.
const GUILD_RANKING := 5

var assistant := AssistantSheet.new()
var daily := DailySheet.new()
var feedback := FeedbackPage.new()
var prompt_draft: String = ""
var last_prompt_sig: String = ""
## Opens the chat page with a name to whisper to (set by `Main`).
var whisper: Callable
## Opens another sheet by its name (set by `Main`).
var open_sheet: Callable

func on_open_sheet(sheet_id: String) -> void:
	if sheet_id == "assistant":
		assistant.open()
	elif sheet_id == "activity":
		daily.topic = 0
	elif sheet_id == "feedback":
		UIKit.act("feedback_open")

func build_utility(
	host: Control,
	kind: String,
	snap: Dictionary,
	on_close: Callable
) -> void:
	if kind == "assistant":
		assistant.build(host, snap, on_close)
		return
	UIKit.clear_children(host)
	match kind:
		"activity":
			_build_activity(host, snap, on_close)
		"mail":
			_build_mail(host, snap, on_close)
		"ranking":
			_build_ranking(host, snap, on_close)
		"log":
			_build_log(host, snap, on_close)
		"settings":
			_build_settings(host, snap, on_close)
		"feedback":
			feedback.build(host, snap, on_close)
		"guide":
			GuidePage.build(host, on_close)

func _build_activity(host: Control, snap: Dictionary, on_close: Callable) -> void:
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
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 10)
		split.size_flags_vertical = Control.SIZE_EXPAND_FILL
		body.add_child(split)

		var guides := UIKit.arr(act_d, "guides")
		var sel_idx := clampi(UIKit.i(act_d, "guideEntry", 0), 0, maxi(0, guides.size() - 1))

		var l_sc := ScrollContainer.new()
		l_sc.custom_minimum_size = Vector2(280, 0)
		l_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		split.add_child(l_sc)
		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 5)
		l_sc.add_child(lv)

		var topics := UIKit.arr(UIKit.dict(act_d, "daily"), "topics")
		for k in range(topics.size()):
			var tb := UIKit.btn(UIKit.s(topics[k], "title"), "activity.topic.%d" % k, "active" if k == daily.topic else "default", 13, 42.0)
			tb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			tb.pressed.connect(func() -> void:
				daily.topic = k
				UIKit.clear_children(host)
				_build_activity(host, snap, on_close)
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
				_build_activity(host, snap, on_close)
				UIKit.act("activity_guide_select", "", gidx)
			)
			lv.add_child(gb)

		var r_sc := ScrollContainer.new()
		r_sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		r_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		split.add_child(r_sc)
		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 6)
		r_sc.add_child(rv)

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
		return

	var sc := ScrollContainer.new()
	sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	sc.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	body.add_child(sc)
	var content := VBoxContainer.new()
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.add_theme_constant_override("separation", 8)
	sc.add_child(content)

	if cur_tab == "welfare":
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

	elif cur_tab == "weekly":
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

	elif cur_tab == "dungeon":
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

func _build_mail(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var mb := UIKit.dict(snap, "mailbox")
	var sh := UIKit.make_sheet("sheet.mail", "飞鸽传书 · 邮箱", [], "", Callable(), on_close)
	host.add_child(sh["root"])

	var hr: HBoxContainer = sh["header_right"]
	var clm_all := UIKit.btn("一键领取", "mail.claim_all", "gold", 12, 30.0)
	clm_all.disabled = not UIKit.b(mb, "canClaimAll")
	clm_all.pressed.connect(func() -> void: UIKit.act("mail_claim_all"))
	hr.add_child(UIKit.label("待领取 %d · 未读 %d" % [UIKit.i(mb, "unclaimed"), UIKit.i(mb, "unread")], 13, UIKit.COL_GOLD, "mail.counts"))
	hr.add_child(clm_all)

	var del_rd := UIKit.btn("清理已读", "mail.del_read", "default", 12, 30.0)
	del_rd.disabled = not UIKit.b(mb, "canDeleteRead")
	del_rd.pressed.connect(func() -> void: UIKit.act("mail_del_read"))
	hr.add_child(del_rd)

	var gift := UIKit.btn("兑换礼包码", "mail.gift_code", "default", 12, 30.0)
	gift.pressed.connect(func() -> void: UIKit.act("mail_gift_code"))
	hr.add_child(gift)

	var body: VBoxContainer = sh["body"]
	if UIKit.s(mb, "notice") != "":
		body.add_child(UIKit.wrap_label(UIKit.s(mb, "notice"), 13, UIKit.COL_JADE, "mail.notice"))
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)

	var l_sc := ScrollContainer.new()
	l_sc.custom_minimum_size = Vector2(360, 0)
	l_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	split.add_child(l_sc)
	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 5)
	l_sc.add_child(lv)

	var rows := UIKit.arr(mb, "rows")
	if rows.is_empty():
		lv.add_child(UIKit.label("暂无信件", 12, UIKit.COL_MUTED))
	else:
		for r_v in rows:
			var r: Dictionary = r_v
			var mid := UIKit.s(r, "id")
			var rb := UIKit.btn(
				"%s%s  (%s)" % [
					("● " if UIKit.b(r, "unread") else "") + ("🎁 " if UIKit.b(r, "claimable") else ""),
					UIKit.s(r, "title"),
					UIKit.s(r, "time"),
				],
				"mail.row.%s" % mid,
				"active" if UIKit.b(r, "selected") else "default",
				14,
				44.0
			)
			rb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			rb.pressed.connect(func() -> void: UIKit.act("mail_select", mid))
			lv.add_child(rb)
		var pages := UIKit.i(mb, "pages", 1)
		if pages > 1:
			var page := UIKit.i(mb, "page")
			var pr := HBoxContainer.new()
			pr.alignment = BoxContainer.ALIGNMENT_CENTER
			pr.add_theme_constant_override("separation", 12)
			var prev := UIKit.btn("‹ 上一页", "mail.prev", "default", 13, 42.0)
			prev.disabled = page <= 0
			prev.pressed.connect(func() -> void: UIKit.act("mail_page", "", page - 1))
			var next := UIKit.btn("下一页 ›", "mail.next", "default", 13, 42.0)
			next.disabled = page >= pages - 1
			next.pressed.connect(func() -> void: UIKit.act("mail_page", "", page + 1))
			pr.add_child(prev)
			pr.add_child(UIKit.label("%d/%d" % [page + 1, pages], 13, UIKit.COL_TEXT))
			pr.add_child(next)
			lv.add_child(pr)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 8)
	split.add_child(rv)

	if UIKit.has_dict(mb, "detail"):
		var det := UIKit.dict(mb, "detail")
		var did := UIKit.s(det, "id")
		rv.add_child(UIKit.label(UIKit.s(det, "title"), 16, UIKit.COL_GOLD))
		rv.add_child(UIKit.label("发件人：%s · %s" % [UIKit.s(det, "sender"), UIKit.s(det, "time")], 12, UIKit.COL_MUTED))
		rv.add_child(UIKit.wrap_label(UIKit.s(det, "body"), 13, UIKit.COL_TEXT))
		var rw_arr := UIKit.arr(det, "rewards")
		if not rw_arr.is_empty():
			var rw_strs: PackedStringArray = []
			for rw_v in rw_arr:
				rw_strs.append(str(rw_v))
			rv.add_child(UIKit.wrap_label("附件：%s" % " · ".join(rw_strs), 13, UIKit.COL_JADE))
		var spacer := Control.new()
		spacer.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_child(spacer)
		if UIKit.b(det, "claimable"):
			var clm_b := UIKit.btn("🎁 领取附件奖励", "mail.claim", "gold", 15, 48.0)
			clm_b.pressed.connect(func() -> void: UIKit.act("mail_claim", did))
			rv.add_child(clm_b)
		elif not rw_arr.is_empty():
			rv.add_child(UIKit.label("附件已领取", 13, UIKit.COL_MUTED, "mail.claimed"))
	else:
		rv.add_child(UIKit.label("请选择左侧信件阅读", 12, UIKit.COL_MUTED))

func _build_ranking(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var rk := UIKit.dict(snap, "ranking")
	var cat := UIKit.i(rk, "category", 0)
	# By the number of the original's page; its 财富 page (2) is gone.
	var cats := {0: "等级榜", 1: "元神榜", 3: "好感榜", 4: "杀手榜", 5: "帮派榜"}
	var tabs: Array = []
	for idx: int in cats:
		tabs.append({"id": str(idx), "label": cats[idx]})

	var sh := UIKit.make_sheet(
		"sheet.ranking",
		"仙侣风云榜",
		tabs,
		str(cat),
		func(tid: String) -> void: UIKit.act("ranking_open", "", tid.to_int()),
		on_close
	)
	host.add_child(sh["root"])

	var body: VBoxContainer = sh["body"]
	var cols := UIKit.arr(rk, "columns")
	var head := HBoxContainer.new()
	head.add_child(UIKit.label("名次", 12, UIKit.COL_GOLD))
	for c_v in cols:
		var cl := UIKit.label(str(c_v), 12, UIKit.COL_GOLD)
		cl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		head.add_child(cl)
	body.add_child(head)
	if cat != GUILD_RANKING:
		body.add_child(UIKit.label("点一个人就能和他私聊", 11, UIKit.COL_MUTED))

	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(sc)
	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 4)
	sc.add_child(lv)

	var rows := UIKit.arr(rk, "rows")
	if rows.is_empty():
		lv.add_child(UIKit.label("正在读取排行榜…" if UIKit.b(rk, "loading") else "暂无上榜数据", 12, UIKit.COL_MUTED))
	else:
		for idx in range(rows.size()):
			var cells: Array = rows[idx] if typeof(rows[idx]) == TYPE_ARRAY else []
			var rb := UIKit.btn("", "ranking.row.%d" % idx, "subtle", 12, 40.0)
			rb.mouse_filter = Control.MOUSE_FILTER_PASS
			rb.disabled = cells.is_empty() or cat == GUILD_RANKING
			rb.pressed.connect(func() -> void:
				UIKit.act("ranking_row", "", idx)
				whisper.call(str(cells[0]))
				assistant.open_sheet.call("chat")
			)
			lv.add_child(rb)
			var rh := HBoxContainer.new()
			rh.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
			rh.mouse_filter = Control.MOUSE_FILTER_IGNORE
			var r_rank := UIKit.label("#%d" % (idx + 1), 12, UIKit.COL_GOLD if idx < 3 else UIKit.COL_MUTED)
			r_rank.custom_minimum_size = Vector2(54, 0)
			rh.add_child(r_rank)
			for cell_v in cells:
				var cl := UIKit.label(str(cell_v), 12, UIKit.COL_TEXT)
				cl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				rh.add_child(cl)
			rb.add_child(rh)

func _build_log(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var pl := UIKit.dict(snap, "playerLog")
	var cur_f := UIKit.i(pl, "filter", 0)
	var log_cats := ["全部", "战斗", "掉落", "物品", "强化", "交易", "任务", "升级", "死亡", "金钱", "系统"]

	var sh := UIKit.make_sheet("sheet.log", "江湖纪事 · 个人日志", [], "", Callable(), on_close)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	var f_row := HBoxContainer.new()
	f_row.add_theme_constant_override("separation", 5)
	for idx in range(log_cats.size()):
		var cap_i := idx
		var fb := UIKit.btn(log_cats[idx], "log.cat.%d" % idx, "active" if cur_f == idx else "default", 11, 38.0)
		fb.pressed.connect(func() -> void: UIKit.act("log_filter", "", cap_i))
		f_row.add_child(fb)
	body.add_child(f_row)

	var parts := PageKit.list("log %d" % cur_f, 4)
	var sc: ScrollContainer = parts[0]
	var lv: VBoxContainer = parts[1]
	body.add_child(sc)
	sc.get_v_scroll_bar().value_changed.connect(func(at: float) -> void:
		# As on the desktop the older page is read when the end comes near.
		if at + sc.size.y * 2.0 >= lv.size.y and UIKit.b(pl, "hasMore") and not UIKit.b(pl, "loading"):
			pl["loading"] = true
			UIKit.act("log_more")
	)

	var rows := UIKit.arr(pl, "rows")
	if rows.is_empty():
		lv.add_child(UIKit.label("正在读取江湖日志…" if UIKit.b(pl, "loading") else "当前分类暂无记录", 12, UIKit.COL_MUTED))
	else:
		for r_v in rows:
			var r: Dictionary = r_v
			lv.add_child(UIKit.wrap_label("[%s] %s  %s" % [UIKit.s(r, "cat"), UIKit.s(r, "time"), UIKit.s(r, "text")], 12, UIKit.COL_TEXT))
		if UIKit.b(pl, "loading"):
			lv.add_child(UIKit.label("正在读取更早的日志…", 12, UIKit.COL_MUTED, "log.more"))
		elif UIKit.b(pl, "hasMore"):
			var more := UIKit.btn("更早的日志", "log.more", "default", 13, 42.0)
			more.pressed.connect(func() -> void: UIKit.act("log_more"))
			lv.add_child(more)
		else:
			lv.add_child(UIKit.label("—— 最早的一条 ——", 12, UIKit.COL_MUTED, "log.end"))

func _build_settings(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var st := UIKit.dict(snap, "settings")
	var zoom_pct := UIKit.i(st, "zoomPct", 100)
	var cur_locale := UIKit.s(st, "locale", "zh")
	var hero := UIKit.dict(snap, "hero")

	var sh := UIKit.make_sheet("sheet.settings", "系统设置 · 画面与账号", [], "", Callable(), on_close)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 14)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)

	var l_sc := ScrollContainer.new()
	l_sc.custom_minimum_size = Vector2(580, 0)
	l_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	split.add_child(l_sc)
	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 8)
	l_sc.add_child(lv)

	lv.add_child(UIKit.label("游戏世界视野缩放（保持严格 1:1 像素不拉伸）", 12, UIKit.COL_GOLD))
	var z_row := HBoxContainer.new()
	z_row.add_theme_constant_override("separation", 6)
	for pct in [50, 60, 70, 80, 90, 100]:
		var cap_p: int = pct
		var zb := UIKit.btn("%d%%" % pct, "settings.zoom.%d" % pct, "gold" if zoom_pct == pct else "default", 12, 38.0)
		zb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		zb.pressed.connect(func() -> void: UIKit.act("set_zoom", "", cap_p))
		z_row.add_child(zb)
	lv.add_child(z_row)

	var fps_row := HBoxContainer.new()
	fps_row.add_theme_constant_override("separation", 8)
	fps_row.add_child(UIKit.label("帧率上限（30 帧更省电）", 12, UIKit.COL_GOLD))
	for fps in [60, 30]:
		var cap_fps: int = fps
		var fb := UIKit.btn("%d 帧" % fps, "settings.fps.%d" % fps, "gold" if UIKit.i(st, "frameCap", 60) == fps else "default", 12, 38.0)
		fb.pressed.connect(func() -> void: UIKit.act("set_frame_cap", "", cap_fps))
		fps_row.add_child(fb)
	lv.add_child(fps_row)

	lv.add_child(SettingsExtras.scale_row(st))

	# 自定义按键布局 (HudLayoutEditor): drag the combat keys; saved on this device.
	lv.add_child(UIKit.label("战斗按键布局（拖动摆放，保存在本机）", 12, UIKit.COL_GOLD))
	var lay_row := HBoxContainer.new()
	lay_row.add_theme_constant_override("separation", 6)
	var lay_edit := UIKit.btn("调整按键位置", "settings.hud_layout.edit", "default", 12, 38.0)
	lay_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lay_edit.pressed.connect(func() -> void:
		on_close.call()
		(Engine.get_main_loop() as SceneTree).call_group("outer_hud", "enter_layout_edit")
	)
	lay_row.add_child(lay_edit)
	var lay_reset := UIKit.btn("恢复默认布局", "settings.hud_layout.reset", "default", 12, 38.0)
	lay_reset.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lay_reset.pressed.connect(func() -> void:
		(Engine.get_main_loop() as SceneTree).call_group("outer_hud", "reset_layout")
	)
	lay_row.add_child(lay_reset)
	lv.add_child(lay_row)

	var loc_row := HBoxContainer.new()
	loc_row.add_theme_constant_override("separation", 8)
	loc_row.add_child(UIKit.label("界面语言 / Language:", 12, UIKit.COL_GOLD))
	var zh_b := UIKit.btn("简体中文", "settings.locale.zh", "gold" if cur_locale == "zh" else "default", 12, 38.0)
	zh_b.pressed.connect(func() -> void: UIKit.act("set_locale", "zh"))
	var en_b := UIKit.btn("English", "settings.locale.en", "gold" if cur_locale == "en" else "default", 12, 38.0)
	en_b.pressed.connect(func() -> void: UIKit.act("set_locale", "en"))
	loc_row.add_child(zh_b)
	loc_row.add_child(en_b)
	lv.add_child(loc_row)

	var opt_grid := GridContainer.new()
	opt_grid.columns = 2
	opt_grid.add_theme_constant_override("h_separation", 8)
	opt_grid.add_theme_constant_override("v_separation", 8)
	opt_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_child(opt_grid)
	var opts := UIKit.arr(st, "options")
	for idx in range(opts.size()):
		var opt: Dictionary = opts[idx]
		var oidx := UIKit.i(opt, "idx", idx)
		var chk := UIKit.b(opt, "checked")
		var ob := UIKit.btn("%s %s" % ["☑" if chk else "☐", UIKit.s(opt, "label")], "settings.opt.%d" % oidx, "active" if chk else "default", 14, 44.0)
		ob.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ob.alignment = HORIZONTAL_ALIGNMENT_LEFT
		ob.pressed.connect(func() -> void: UIKit.act("toggle_opt", "", oidx))
		opt_grid.add_child(ob)
	lv.add_child(UIKit.wrap_label("「发送错误报告」：包含异常自动上报与排查问题时的按需脱敏诊断日志收集，仅发送出错位置、游戏版本、设备型号、安卓版本、内存及脱敏运行记录，严格隐藏账号、密码、角色名、聊天和个人路径；关闭后两者同时停止。", 11, UIKit.COL_MUTED))
	var reset_b := UIKit.btn("恢复默认设置", "settings.reset", "default", 13, 42.0)
	reset_b.pressed.connect(func() -> void: UIKit.act("settings_reset"))
	lv.add_child(reset_b)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 10)
	split.add_child(rv)

	rv.add_child(UIKit.label("当前角色：%s\n所在地图：%s" % [UIKit.s(hero, "name"), UIKit.s(hero, "map")], 13, UIKit.COL_MUTED))
	rv.add_child(SettingsExtras.tools(host))
	rv.add_child(SettingsExtras.feedback_key(open_sheet))
	rv.add_child(SettingsExtras.guide_key(open_sheet))
	var spacer := Control.new()
	spacer.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_child(spacer)

	var quit_b := UIKit.btn("退出游戏", "settings.quit", "default", 15, 48.0)
	quit_b.pressed.connect(func() -> void:
		UIKit.act("logout", "quit")
		on_close.call()
	)
	var rest_b := UIKit.btn("🧘 原地打坐调息", "settings.rest", "jade", 15, 48.0)
	rest_b.pressed.connect(func() -> void:
		UIKit.act("rest")
		on_close.call()
	)
	var out_b := UIKit.btn("返回登录界面", "settings.logout", "danger", 15, 48.0)
	out_b.pressed.connect(func() -> void:
		UIKit.act("logout", "login")
		on_close.call()
	)
	rv.add_child(rest_b)
	rv.add_child(quit_b)
	rv.add_child(out_b)

## The question is gone: the same one asked again starts with an empty box.
func forget_prompt() -> void:
	last_prompt_sig = ""
	prompt_draft = ""

func build_prompt(host: Control, prompt: Dictionary) -> void:
	UIKit.clear_children(host, true)
	var p_kind := UIKit.s(prompt, "kind")
	var p_sig := "%s|%s|%s" % [p_kind, UIKit.s(prompt, "title"), UIKit.s(prompt, "msg")]
	if p_sig != last_prompt_sig:
		last_prompt_sig = p_sig
		prompt_draft = UIKit.s(prompt, "draft", "")

	var backdrop := ColorRect.new()
	backdrop.color = Color(0, 0, 0, 0.62)
	backdrop.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	backdrop.mouse_filter = Control.MOUSE_FILTER_STOP
	host.add_child(backdrop)

	var center := CenterContainer.new()
	center.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	backdrop.add_child(center)

	var card := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 12, 20, 16, "sheet.prompt")
	FrameArt.dress(card, "window")
	card.custom_minimum_size = Vector2(430, 0)
	center.add_child(card)

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 12)
	card.add_child(v)

	v.add_child(UIKit.label(UIKit.s(prompt, "title", "江湖提示"), 17, UIKit.COL_GOLD))
	v.add_child(UIKit.wrap_label(UIKit.s(prompt, "msg"), 14, UIKit.COL_TEXT))

	var goods := PromptFacts.goods(prompt)
	if goods != "":
		v.add_child(UIKit.wrap_label(goods, 15, UIKit.COL_GOLD, "prompt.goods"))
	var total := UIKit.label("", 14, UIKit.COL_TEXT, "prompt.total")
	var hint := UIKit.wrap_label(PromptFacts.hint(prompt), 12, UIKit.COL_MUTED, "prompt.hint")
	var sync_total := func() -> void:
		PromptFacts.show_total(total, prompt, prompt_draft)
		hint.visible = hint.text != ""
		UIKit.mark_dirty()
	v.add_child(total)

	var inp_edit: LineEdit = null
	if p_kind == "input":
		inp_edit = UIKit.line_edit(prompt_draft, PromptFacts.placeholder(prompt), "prompt.input", UIKit.b(prompt, "secret"), 44.0)
		if UIKit.b(prompt, "numeric"):
			inp_edit.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
		PageKit.limit(inp_edit, func(val: String) -> String: return PromptFacts.fit(prompt, val), func(val: String) -> void:
			prompt_draft = val
			sync_total.call()
		)
		inp_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var in_row := PageKit.row(10)
		in_row.add_child(inp_edit)
		var deal := UIKit.dict(prompt, "deal")
		if UIKit.b(deal, "stock"):
			var all_b := UIKit.btn("全部", "prompt.all", "default", 14, 44.0)
			all_b.pressed.connect(func() -> void:
				prompt_draft = str(UIKit.i(deal, "max"))
				inp_edit.text = prompt_draft
				sync_total.call()
			)
			in_row.add_child(all_b)
		v.add_child(in_row)
	v.add_child(hint)
	sync_total.call()

	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 10)
	v.add_child(row)

	if p_kind == "server_invite":
		var sub_k := UIKit.s(prompt, "subKind")
		var tgt := UIKit.s(prompt, "target")
		var rej := UIKit.btn("婉拒", "prompt.reject", "default", 15, 46.0)
		rej.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rej.pressed.connect(func() -> void: UIKit.act("prompt_decide", "%s:%s" % [sub_k, tgt], 0))
		var acc := UIKit.btn("同意", "prompt.accept", "gold", 15, 46.0)
		acc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		acc.pressed.connect(func() -> void: UIKit.act("prompt_decide", "%s:%s" % [sub_k, tgt], 1))
		row.add_child(rej)
		row.add_child(acc)
	else:
		var can := UIKit.btn("取消", "prompt.cancel", "default", 15, 46.0)
		can.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		can.pressed.connect(func() -> void: UIKit.act("modal_cancel"))
		var cfm := UIKit.btn("确定", "prompt.confirm", "gold", 15, 46.0)
		cfm.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cfm.pressed.connect(func() -> void:
			if p_kind == "input":
				var val := inp_edit.text if (inp_edit != null and is_instance_valid(inp_edit)) else prompt_draft
				var problem := PromptFacts.problem(prompt, val)
				if problem != "":
					hint.text = problem
					hint.add_theme_color_override("font_color", UIKit.COL_DANGER)
					sync_total.call()
					return
				UIKit.act("modal_input", val)
			else:
				UIKit.act("modal_confirm")
		)
		# A plain notice asks nothing, so there is nothing to refuse.
		if p_kind != "notice":
			row.add_child(can)
		else:
			can.free()
		row.add_child(cfm)
