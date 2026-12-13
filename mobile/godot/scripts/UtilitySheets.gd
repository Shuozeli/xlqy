class_name UtilitySheets
extends RefCounted

var asst_tab: String = "basic"
var asst_chat_text: String = "组队刷怪求同伴！"
var filter_drafts: Dictionary = {}
var prompt_draft: String = ""
var last_prompt_sig: String = ""

func on_open_sheet(sheet_id: String) -> void:
	if sheet_id == "assistant":
		asst_tab = "basic"

func build_utility(
	host: Control,
	kind: String,
	snap: Dictionary,
	on_close: Callable,
	rerender: Callable
) -> void:
	UIKit.clear_children(host)
	match kind:
		"activity":
			_build_activity(host, snap, on_close)
		"mail":
			_build_mail(host, snap, on_close)
		"assistant":
			_build_assistant(host, snap, on_close, rerender)
		"ranking":
			_build_ranking(host, snap, on_close)
		"log":
			_build_log(host, snap, on_close)
		"settings":
			_build_settings(host, snap, on_close)

func _build_activity(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var act_d := UIKit.dict(snap, "activity")
	var cur_tab := UIKit.s(act_d, "activeTab", "daily")
	var pts := UIKit.i(act_d, "points", 0)
	var pts_cap := UIKit.i(act_d, "pointsCap", 100)
	var unsigned_today := UIKit.b(act_d, "unsignedToday", false)

	var sh := UIKit.make_sheet(
		"sheet.activity",
		"仙途活动 · 日常历练",
		[
			{"id": "daily", "label": "今日日常"},
			{"id": "welfare", "label": "福利签到"},
			{"id": "weekly", "label": "周常赛季"},
			{"id": "dungeon", "label": "秘境试炼"},
			{"id": "calendar", "label": "活动日历"},
			{"id": "guide", "label": "玩法指南"},
		],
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
		30.0
	)
	sign_b.pressed.connect(func() -> void: UIKit.act("welfare_signin"))
	hr.add_child(sign_b)

	var body: VBoxContainer = sh["body"]
	var notice := UIKit.s(act_d, "notice")
	if notice != "":
		body.add_child(UIKit.label(notice, 12, UIKit.COL_GOLD))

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

		for g_v in guides:
			var g: Dictionary = g_v
			var gidx := UIKit.i(g, "idx")
			var gb := UIKit.btn(
				"📖 %s" % UIKit.s(g, "title"),
				"activity.guide.%d" % gidx,
				"active" if gidx == sel_idx else "default",
				12,
				36.0
			)
			gb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			gb.pressed.connect(func() -> void: UIKit.act("activity_guide_select", "", gidx))
			lv.add_child(gb)

		var r_sc := ScrollContainer.new()
		r_sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		r_sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
		split.add_child(r_sc)
		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 6)
		r_sc.add_child(rv)

		if sel_idx < guides.size() and typeof(guides[sel_idx]) == TYPE_DICTIONARY:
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
	body.add_child(sc)
	var content := VBoxContainer.new()
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.add_theme_constant_override("separation", 8)
	sc.add_child(content)

	if cur_tab == "daily":
		var chest_row := HBoxContainer.new()
		chest_row.add_theme_constant_override("separation", 6)
		content.add_child(chest_row)
		var chests := UIKit.arr(act_d, "chests")
		for idx in range(5):
			var ch: Dictionary = chests[idx] if idx < chests.size() and typeof(chests[idx]) == TYPE_DICTIONARY else {}
			var tier := UIKit.i(ch, "tier", idx)
			var req_pts := UIKit.i(ch, "pointsRequired", (idx + 1) * 20)
			var claimed := UIKit.b(ch, "claimed", false)
			var claimable := UIKit.b(ch, "claimable", pts >= req_pts and not claimed)
			var suffix := "(已领)" if claimed else ("(可领)" if claimable else "")
			var cb := UIKit.btn(
				"🎁 %d活跃 %s" % [req_pts, suffix],
				"activity.chest.%d" % tier,
				"gold" if claimable else "default",
				11,
				32.0
			)
			cb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			cb.pressed.connect(func() -> void: UIKit.act("welfare_chest", "", tier))
			chest_row.add_child(cb)

		var comm_head := HBoxContainer.new()
		var comm_lbl := UIKit.label("每日任务 · 5选3，每个 +35 活跃（产属性宝石）", 13, UIKit.COL_GOLD)
		comm_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		comm_head.add_child(comm_lbl)
		var acc_all := UIKit.btn("选每日任务 ▸", "activity.accept_commissions", "gold", 12, 30.0)
		acc_all.pressed.connect(func() -> void:
			UIKit.act("activity_ambassador", "afk")
			on_close.call()
		)
		comm_head.add_child(acc_all)
		content.add_child(comm_head)

		var comms := UIKit.arr(act_d, "commissions")
		if comms.is_empty():
			content.add_child(UIKit.label("今日任务待刷新", 12, UIKit.COL_MUTED))
		else:
			var grid := GridContainer.new()
			grid.columns = 3
			grid.add_theme_constant_override("h_separation", 8)
			grid.add_theme_constant_override("v_separation", 6)
			grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			content.add_child(grid)
			for c_v in comms:
				var c: Dictionary = c_v
				var cidx := UIKit.i(c, "idx")
				var is_g := UIKit.b(c, "isGather")
				var cc := UIKit.card_panel()
				cc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				var cv := VBoxContainer.new()
				cv.add_theme_constant_override("separation", 4)
				cv.add_child(UIKit.label(
					"[%s] %s (%d/%d)" % [
						"采集" if is_g else "清剿",
						UIKit.s(c, "target"),
						UIKit.i(c, "progress"),
						UIKit.i(c, "required", 1),
					],
					12,
					UIKit.COL_JADE if is_g else UIKit.COL_GOLD
				))
				cv.add_child(UIKit.label("%s · %s" % [UIKit.s(c, "map"), UIKit.s(c, "reward")], 11, UIKit.COL_MUTED))
				if UIKit.b(c, "completed"):
					cv.add_child(UIKit.label("✓ 已完成", 11, UIKit.COL_JADE))
				elif not UIKit.b(c, "accepted"):
					var ab := UIKit.btn("选这个", "activity.commission.accept.%d" % cidx, "gold", 11, 28.0)
					ab.pressed.connect(func() -> void:
						UIKit.act("activity_ambassador", "daily")
						on_close.call()
					)
					cv.add_child(ab)
				else:
					cv.add_child(UIKit.label("进行中", 11, UIKit.COL_GOLD))
				cc.add_child(cv)
				grid.add_child(cc)

		var bot_row := HBoxContainer.new()
		bot_row.add_theme_constant_override("separation", 8)
		content.add_child(bot_row)

		var q_card := UIKit.card_panel()
		q_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var qv := VBoxContainer.new()
		qv.add_theme_constant_override("separation", 5)
		var qh := HBoxContainer.new()
		var qhl := UIKit.label("活动专项任务", 12, UIKit.COL_GOLD)
		qhl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		qh.add_child(qhl)
		var mo := UIKit.btn("接取更多", "activity.more_offers", "default", 11, 26.0)
		mo.pressed.connect(func() -> void:
			UIKit.act("activity_ambassador", "daily")
			on_close.call()
		)
		qh.add_child(mo)
		qv.add_child(qh)

		var a_quests := UIKit.arr(act_d, "quests")
		if a_quests.is_empty():
			qv.add_child(UIKit.label("暂无进行中的专项活动任务", 11, UIKit.COL_MUTED))
		else:
			for qi in range(a_quests.size()):
				var q: Dictionary = a_quests[qi]
				var qid := UIKit.s(q, "id")
				var qrev := UIKit.i(q, "revision", 0)
				var q_r := HBoxContainer.new()
				var ql := UIKit.label("%s (%d/%d)" % [UIKit.s(q, "title"), UIKit.i(q, "progress"), UIKit.i(q, "required")], 11, UIKit.COL_TEXT)
				ql.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				q_r.add_child(ql)
				if UIKit.b(q, "completed"):
					q_r.add_child(UIKit.label("已达标", 11, UIKit.COL_JADE))
				else:
					var qab := UIKit.btn("放弃", "activity.quest.abandon.%d" % qi, "danger", 10, 24.0)
					qab.pressed.connect(func() -> void: UIKit.act("activity_abandon", qid, qrev))
					q_r.add_child(qab)
				qv.add_child(q_r)
		q_card.add_child(qv)
		bot_row.add_child(q_card)

		var cyc_card := UIKit.card_panel()
		cyc_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var cyv := VBoxContainer.new()
		cyv.add_theme_constant_override("separation", 6)
		cyv.add_child(UIKit.label("循环任务与离线挂机", 12, UIKit.COL_GOLD))
		cyv.add_child(UIKit.label(
			"今日循环：%d / %d（每环 +5 活跃）" % [UIKit.i(act_d, "cycleDone", 0), UIKit.i(act_d, "cycleMax", 10)],
			11,
			UIKit.COL_MUTED
		))
		var cy_btns := HBoxContainer.new()
		cy_btns.add_theme_constant_override("separation", 6)
		var off_on := UIKit.b(act_d, "offlineEnabled")
		var off_b := UIKit.btn(
			"☑ 离线挂机·已开" if off_on else "☐ 离线挂机·已关",
			"activity.toggle_offline",
			"jade" if off_on else "default",
			11,
			28.0
		)
		off_b.pressed.connect(func() -> void: UIKit.act("activity_toggle_offline"))
		var nav_c := UIKit.btn("🧭 寻路钟步庭", "activity.nav_cycle", "default", 11, 28.0)
		nav_c.pressed.connect(func() -> void:
			for n_v in UIKit.arr(UIKit.dict(snap, "minimap"), "npcs"):
				var n: Dictionary = n_v
				if UIKit.s(n, "name") == "钟步庭":
					UIKit.act("auto_find_npc", "钟步庭", UIKit.i(n, "x"), UIKit.i(n, "y"))
					break
			on_close.call()
		)
		cy_btns.add_child(off_b)
		cy_btns.add_child(nav_c)
		cyv.add_child(cy_btns)
		cyc_card.add_child(cyv)
		bot_row.add_child(cyc_card)

	elif cur_tab == "welfare":
		var wf := UIKit.dict(act_d, "welfare")
		var signed_today := UIKit.b(wf, "signedToday")
		var top_c := UIKit.card_panel()
		var th := HBoxContainer.new()
		var tv := VBoxContainer.new()
		tv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		tv.add_child(UIKit.label("每月签到 · 本月已签 %d 天" % UIKit.i(wf, "signedCount", 0), 13, UIKit.COL_GOLD))
		tv.add_child(UIKit.label(UIKit.s(wf, "signDailyContents", "每日签到可得仙币与元神，累签解锁洗练石与元宝"), 11, UIKit.COL_MUTED))
		th.add_child(tv)
		var wsb := UIKit.btn("今日已签 ✓" if signed_today else "立即签到", "activity.welfare.signin", "gold", 12, 34.0)
		wsb.disabled = signed_today
		wsb.pressed.connect(func() -> void: UIKit.act("welfare_signin"))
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
			mv.add_child(UIKit.label(UIKit.s(m, "contents", "元宝与洗练石"), 10, UIKit.COL_MUTED))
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
				28.0
			)
			db.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			db.pressed.connect(func() -> void:
				if is_today and not signed:
					UIKit.act("welfare_signin")
			)
			days_grid.add_child(db)
		content.add_child(days_grid)

		content.add_child(UIKit.label(
			"本周活动元宝：%d/%d · 账号领奖角色：%d/%d" % [
				UIKit.i(wf, "weekItemGold", 0),
				UIKit.i(wf, "weekItemGoldCap", 500),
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
				32.0
			)
			wb.pressed.connect(func() -> void: UIKit.act("welfare_weekly_chest", "", tier))
			w_row.add_child(wb)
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
		scv.add_child(UIKit.label("里程碑产出：升级宝石 · 神器碎片 · 强化保护 · 专属称号", 11, UIKit.COL_MUTED))
		sch.add_child(scv)
		var clm_lv := UIKit.i(wk, "claimableSeasonLevels", 0)
		var sb_all := UIKit.btn("一键领取(%d)" % clm_lv if clm_lv > 0 else "暂无待领", "activity.season_claim_all", "gold", 12, 32.0)
		sb_all.disabled = (clm_lv <= 0)
		sb_all.pressed.connect(func() -> void: UIKit.act("activity_season_claim_all"))
		sch.add_child(sb_all)
		sc_card.add_child(sch)
		content.add_child(sc_card)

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
				var acb := UIKit.btn("领取", "activity.achievement.%s" % aid, "gold", 11, 28.0)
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
		twv.add_child(UIKit.label("核心产出：洗练石 · 升级宝石 · 神器碎片（10/20/30层）· 每日首层 +10 活跃", 11, UIKit.COL_JADE))
		twh.add_child(twv)
		var sp_ex := UIKit.btn("灵兽使者兑换", "activity.spirit_exchange", "default", 12, 32.0)
		sp_ex.pressed.connect(func() -> void:
			UIKit.act("activity_ambassador", "spirit")
			on_close.call()
		)
		var tw_en := UIKit.btn("入塔 / 扫荡 ▸", "activity.tower_enter", "gold", 12, 32.0)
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
			{"idx": 0, "title": "灵兽谷 · 宠物资质试炼", "sub": "产出：兽魂石 · 灵泉露 · 宠物经验丹（每日2次）"},
			{"idx": 1, "title": "御风台 · 坐骑升阶竞速", "sub": "产出：坐骑灵羽 · 无瑕升级宝石（每日2次）"},
		]
		var diff_labels := ["普通", "困难", "噩梦"]
		var diffs := UIKit.arr(dg, "trialDifficulty")
		var trials := UIKit.arr(dg, "trials")
		for tc in trial_cards:
			var tidx: int = tc["idx"]
			var sel_diff := int(diffs[tidx]) if tidx < diffs.size() else 0
			sel_diff = clampi(sel_diff, 0, 2)
			var s_rew := ""
			if tidx < trials.size() and typeof(trials[tidx]) == TYPE_DICTIONARY:
				s_rew = UIKit.s(trials[tidx], "topGradeContents")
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
					diff_labels[di],
					"activity.trial.%d.diff.%d" % [tidx, di],
					"gold" if sel_diff == di else "default",
					11,
					28.0
				)
				db.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				db.pressed.connect(func() -> void: UIKit.act("activity_trial_diff", "", tidx, cap_di))
				d_row.add_child(db)
			cv.add_child(d_row)
			if s_rew != "":
				cv.add_child(UIKit.label("S级奖励：%s" % s_rew, 11, UIKit.COL_JADE))
			var eb := UIKit.btn("进入挑战（%s）" % diff_labels[sel_diff], "activity.trial.%d.enter" % tidx, "gold", 12, 32.0)
			eb.pressed.connect(func() -> void:
				UIKit.act("activity_trial_enter", "", tidx)
				on_close.call()
			)
			cv.add_child(eb)
			card.add_child(cv)
			tr_row.add_child(card)
		content.add_child(tr_row)

	elif cur_tab == "calendar":
		content.add_child(UIKit.label("今日定时活动时间轴", 13, UIKit.COL_GOLD))
		var cal := UIKit.arr(act_d, "calendar")
		if cal.is_empty():
			content.add_child(UIKit.label("正在同步活动日程…", 12, UIKit.COL_MUTED))
		else:
			for ev_v in cal:
				var ev: Dictionary = ev_v
				var ec := UIKit.card_panel()
				var eh := HBoxContainer.new()
				var el := UIKit.label("%s · %s  (地点：%s)" % [UIKit.s(ev, "hours"), UIKit.s(ev, "name"), UIKit.s(ev, "place")], 12, UIKit.COL_GOLD)
				el.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				eh.add_child(el)
				var st_lbl := UIKit.s(ev, "statusLabel")
				eh.add_child(UIKit.label(st_lbl, 12, UIKit.COL_JADE if st_lbl == "进行中" else UIKit.COL_MUTED))
				ec.add_child(eh)
				content.add_child(ec)

func _build_mail(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var mb := UIKit.dict(snap, "mailbox")
	var sh := UIKit.make_sheet("sheet.mail", "飞鸽传书 · 邮箱", [], "", Callable(), on_close)
	host.add_child(sh["root"])

	var hr: HBoxContainer = sh["header_right"]
	var clm_all := UIKit.btn("一键领取", "mail.claim_all", "gold", 12, 30.0)
	clm_all.disabled = not UIKit.b(mb, "canClaimAll")
	clm_all.pressed.connect(func() -> void: UIKit.act("mail_claim_all"))
	hr.add_child(clm_all)

	var del_rd := UIKit.btn("清理已读", "mail.del_read", "default", 12, 30.0)
	del_rd.disabled = not UIKit.b(mb, "canDeleteRead")
	del_rd.pressed.connect(func() -> void: UIKit.act("mail_del_read"))
	hr.add_child(del_rd)

	var body: VBoxContainer = sh["body"]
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
					"🎁 " if UIKit.b(r, "claimable") else "",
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
	else:
		rv.add_child(UIKit.label("请选择左侧信件阅读", 12, UIKit.COL_MUTED))

func _build_assistant(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	var asst := UIKit.dict(snap, "assistant")
	var dirty := UIKit.b(asst, "dirty")
	var saving := UIKit.b(asst, "saving")
	var running := UIKit.b(asst, "running")
	var run_checked := UIKit.b(asst, "runCheckboxChecked")
	var ex_kind := UIKit.i(asst, "exchangeKind", 0)
	var learn_disc := UIKit.i(asst, "learningDiscipline", 0)

	var sh := UIKit.make_sheet(
		"sheet.assistant",
		"仙侣内丹助手",
		[
			{"id": "basic", "label": "基础"},
			{"id": "skills", "label": "武学"},
			{"id": "filters", "label": "过滤"},
			{"id": "med", "label": "吃药"},
			{"id": "items", "label": "物品"},
			{"id": "tasks", "label": "任务"},
			{"id": "stats", "label": "统计"},
		],
		asst_tab,
		func(tid: String) -> void:
			asst_tab = tid
			rerender.call(),
		func() -> void:
			if dirty and not saving:
				UIKit.act("assistant_apply")
			on_close.call()
	)
	host.add_child(sh["root"])

	var hr: HBoxContainer = sh["header_right"]
	var app_b := UIKit.btn("保存中" if saving else ("💾 保存" if dirty else "✓ 已存"), "assistant.header_apply", "gold" if dirty else "default", 11, 28.0)
	app_b.disabled = saving
	app_b.pressed.connect(func() -> void: UIKit.act("assistant_apply"))
	hr.add_child(app_b)

	var chk_b := UIKit.btn("☑ 勾选" if run_checked else "☐ 勾选", "assistant.run_check", "jade" if run_checked else "default", 11, 28.0)
	chk_b.pressed.connect(func() -> void:
		if dirty and not saving:
			UIKit.act("assistant_apply")
		UIKit.act("assistant_run", "", 0 if run_checked else 1)
	)
	hr.add_child(chk_b)

	var run_b := UIKit.btn("■ 停止" if running else "▶ 启动", "assistant.toggle_run", "danger" if running else "gold", 11, 28.0)
	run_b.pressed.connect(func() -> void:
		if dirty and not saving:
			UIKit.act("assistant_apply")
		UIKit.act("autoplay")
	)
	hr.add_child(run_b)

	var body: VBoxContainer = sh["body"]
	var st_row := HBoxContainer.new()
	var kills_n := UIKit.i(asst, "statsKills", UIKit.i(asst, "kills", 0))
	var st_txt := "状态：%s%s" % [
		("运行中 (%s) · 击败 %d" % [UIKit.s(asst, "phase"), kills_n]) if running else "待命",
		" · 正在自动兑换奖励" if UIKit.b(asst, "exchanging") else "",
	]
	var st_l := UIKit.label(st_txt, 12, UIKit.COL_JADE)
	st_l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	st_row.add_child(st_l)
	var fb_txt := UIKit.s(asst, "feedback")
	if fb_txt != "":
		st_row.add_child(UIKit.label(fb_txt, 12, UIKit.COL_GOLD))
	body.add_child(st_row)

	var sc := ScrollContainer.new()
	sc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(sc)
	var content := VBoxContainer.new()
	content.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content.add_theme_constant_override("separation", 8)
	sc.add_child(content)

	if asst_tab == "basic":
		var grid := GridContainer.new()
		grid.columns = 4
		grid.add_theme_constant_override("h_separation", 6)
		grid.add_theme_constant_override("v_separation", 6)
		grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		content.add_child(grid)

		var opts := [
			["attack", "自动战斗", UIKit.b(asst, "autoAttack")],
			["pickup", "自动拾取", UIKit.b(asst, "autoPickup")],
			["eat", "自动服药", UIKit.b(asst, "autoEat")],
			["sit", "空闲打坐", UIKit.b(asst, "autoSit")],
			["gather", "自动采集", UIKit.b(asst, "autoGather")],
			["dig", "自动挖矿", UIKit.b(asst, "autoDig")],
			["peel", "自动剥取", UIKit.b(asst, "autoPeel")],
			["escape", "遇敌逃跑", UIKit.b(asst, "autoEscape")],
		]
		for o in opts:
			var k: String = o[0]
			var lbl: String = o[1]
			var on: bool = o[2]
			var ob := UIKit.btn("%s %s" % ["☑" if on else "☐", lbl], "assistant.opt.%s" % k, "active" if on else "default", 11, 32.0)
			ob.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			ob.pressed.connect(func() -> void: UIKit.act("assistant_opt", k))
			grid.add_child(ob)

		var basics := [
			["team", "自动组队", UIKit.b(asst, "autoTeam")],
			["repair", "自动修理", UIKit.b(asst, "autoRepair")],
			["identify", "自动鉴定", UIKit.b(asst, "autoIdentify")],
			["package", "自动开包", UIKit.b(asst, "autoOpenPackage")],
		]
		for b_entry in basics:
			var bk: String = b_entry[0]
			var bl: String = b_entry[1]
			var bon: bool = b_entry[2]
			var bb := UIKit.btn("%s %s" % ["☑" if bon else "☐", bl], "assistant.basic.%s" % bk, "active" if bon else "default", 11, 32.0)
			bb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			bb.pressed.connect(func() -> void: UIKit.act("assistant_basic", bk, 0 if bon else 1))
			grid.add_child(bb)

		var ex_card := UIKit.card_panel()
		var exv := VBoxContainer.new()
		exv.add_theme_constant_override("separation", 6)
		exv.add_child(UIKit.label("🎁 兑换助手（杭州城藏仙 / 试炼仙子自动跑腿换奖）", 12, UIKit.COL_GOLD))
		var ex_row := HBoxContainer.new()
		ex_row.add_theme_constant_override("separation", 6)
		var ex_state := [ex_kind]
		var ex_kinds := [[0, "自动兑换谪仙露"], [1, "自动兑换魔魄"], [2, "自动兑换试炼石"]]
		for ek in ex_kinds:
			var ek_i: int = ek[0]
			var ek_l: String = ek[1]
			var ekb := UIKit.btn(ek_l, "assistant.exchange.kind.%d" % ek_i, "gold" if ex_kind == ek_i else "default", 11, 30.0)
			ekb.pressed.connect(func() -> void:
				ex_state[0] = ek_i
				UIKit.act("assistant_exchange_select", "", ek_i)
			)
			ex_row.add_child(ekb)
		var ex_start := UIKit.btn("▶ 开始兑换", "assistant.exchange.start", "jade", 11, 30.0)
		ex_start.pressed.connect(func() -> void: UIKit.act("assistant_exchange", "", int(ex_state[0])))
		var ex_stop := UIKit.btn("■ 停止兑换", "assistant.exchange.stop", "danger", 11, 30.0)
		ex_stop.pressed.connect(func() -> void: UIKit.act("assistant_exchange", "", -1))
		ex_row.add_child(ex_start)
		ex_row.add_child(ex_stop)
		exv.add_child(ex_row)
		ex_card.add_child(exv)
		content.add_child(ex_card)

		var lr_row := HBoxContainer.new()
		lr_row.add_theme_constant_override("separation", 6)
		lr_row.add_child(UIKit.label("学习助手：", 11, UIKit.COL_MUTED))
		var discs := [[0, "释家"], [1, "儒家"], [2, "道家"], [3, "生活"]]
		for d_entry in discs:
			var di: int = d_entry[0]
			var dl: String = d_entry[1]
			var db := UIKit.btn(dl, "assistant.learn.%d" % di, "gold" if learn_disc == di else "default", 11, 28.0)
			db.pressed.connect(func() -> void: UIKit.act("assistant_learn", "", di))
			lr_row.add_child(db)
		var f1_b := UIKit.btn("启用F1自动轮放", "assistant.skill_enable_0", "default", 11, 28.0)
		f1_b.pressed.connect(func() -> void: UIKit.act("assistant_skill_cfg", "attack:enable", 0, 1))
		var ap_b := UIKit.btn("应用设置", "assistant.apply", "gold", 11, 28.0)
		ap_b.pressed.connect(func() -> void: UIKit.act("assistant_apply"))
		lr_row.add_child(f1_b)
		lr_row.add_child(ap_b)
		content.add_child(lr_row)

	elif asst_tab == "skills":
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 10)
		content.add_child(split)

		var atk_v := VBoxContainer.new()
		atk_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		atk_v.add_theme_constant_override("separation", 5)
		atk_v.add_child(UIKit.label("攻击技能轮放（F1–F6）", 12, UIKit.COL_GOLD))
		for row_v in UIKit.arr(asst, "attackSkills"):
			var row: Dictionary = row_v
			var ridx := UIKit.i(row, "idx")
			var ren := UIKit.b(row, "enabled")
			var rsec := UIKit.i(row, "intervalSec", 3)
			var rh := HBoxContainer.new()
			rh.add_theme_constant_override("separation", 5)
			var tb := UIKit.btn("%s 攻%d (%s)" % ["☑" if ren else "☐", ridx + 1, UIKit.s(row, "label")], "assistant.skill.attack.%d.toggle" % ridx, "gold" if ren else "default", 11, 28.0)
			tb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			tb.pressed.connect(func() -> void: UIKit.act("assistant_skill_cfg", "attack:enable", ridx, 0 if ren else 1))
			rh.add_child(tb)
			for sec in [1, 3, 5]:
				var cap_s: int = sec
				var sb := UIKit.btn("%d秒" % sec, "assistant.skill.attack.%d.sec.%d" % [ridx, sec], "jade" if rsec == sec else "default", 10, 26.0)
				sb.pressed.connect(func() -> void: UIKit.act("assistant_skill_cfg", "attack:interval", ridx, cap_s))
				rh.add_child(sb)
			atk_v.add_child(rh)
		split.add_child(atk_v)

		var sup_v := VBoxContainer.new()
		sup_v.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		sup_v.add_theme_constant_override("separation", 5)
		sup_v.add_child(UIKit.label("辅助增益技能（F7–F10）", 12, UIKit.COL_JADE))
		for row_v in UIKit.arr(asst, "supportSkills"):
			var row: Dictionary = row_v
			var ridx := UIKit.i(row, "idx")
			var ren := UIKit.b(row, "enabled")
			var tb := UIKit.btn(
				"%s 辅%d (%s) · %d秒" % ["☑" if ren else "☐", ridx + 1, UIKit.s(row, "label"), UIKit.i(row, "intervalSec", 100)],
				"assistant.skill.support.%d.toggle" % ridx,
				"jade" if ren else "default",
				11,
				28.0
			)
			tb.pressed.connect(func() -> void: UIKit.act("assistant_skill_cfg", "support:enable", ridx, 0 if ren else 1))
			sup_v.add_child(tb)
		split.add_child(sup_v)

	elif asst_tab == "filters":
		var fgrid := GridContainer.new()
		fgrid.columns = 2
		fgrid.add_theme_constant_override("h_separation", 8)
		fgrid.add_theme_constant_override("v_separation", 8)
		fgrid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		content.add_child(fgrid)

		var filters_d := UIKit.dict(asst, "filters")
		var filter_specs := [
			["combat", "打怪过滤（只打指定怪物，每行一个）"],
			["pickup", "拾取过滤（只捡指定物品，每行一个）"],
			["gather", "采集过滤（只采指定药材，每行一个）"],
			["mine", "挖矿过滤（只挖指定矿石，每行一个）"],
		]
		for fs in filter_specs:
			var fkey: String = fs[0]
			var ftitle: String = fs[1]
			var cur := UIKit.dict(filters_d, fkey)
			var cur_en := UIKit.b(cur, "enabled")
			var draft_txt: String = str(filter_drafts.get(fkey, UIKit.s(cur, "text")))

			var fc := UIKit.card_panel()
			fc.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			var fv := VBoxContainer.new()
			fv.add_theme_constant_override("separation", 5)

			var fh := HBoxContainer.new()
			var fl := UIKit.label(ftitle, 11, UIKit.COL_GOLD)
			fl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			fh.add_child(fl)

			var te := TextEdit.new()
			te.text = draft_txt
			te.placeholder_text = "输入名称（每行一个）…"
			te.custom_minimum_size = Vector2(0, 56)
			te.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			te.add_theme_font_size_override("font_size", UIKit.fs(12))
			te.add_theme_color_override("font_color", UIKit.COL_TEXT)
			te.add_theme_stylebox_override("normal", UIKit.style_box(Color(0.05, 0.07, 0.10, 0.96), UIKit.COL_GOLD_DIM, 7, 1, 8, 5))
			UIKit.tag_hud(te, "assistant.filter.%s.input" % fkey)
			te.text_changed.connect(func() -> void: filter_drafts[fkey] = te.text)

			var ftog := UIKit.btn("☑ 已启用" if cur_en else "☐ 未启用", "assistant.filter.%s.toggle" % fkey, "gold" if cur_en else "default", 11, 26.0)
			ftog.pressed.connect(func() -> void:
				var txt := te.text if is_instance_valid(te) else str(filter_drafts.get(fkey, ""))
				UIKit.act("assistant_filter_cfg", "%s:%s" % [fkey, txt], 0 if cur_en else 1)
			)
			fh.add_child(ftog)
			fv.add_child(fh)
			fv.add_child(te)

			var fapp := UIKit.btn("保存并启用过滤", "assistant.filter.%s.apply" % fkey, "jade", 11, 26.0)
			fapp.pressed.connect(func() -> void:
				var txt := te.text if is_instance_valid(te) else str(filter_drafts.get(fkey, ""))
				UIKit.act("assistant_filter_cfg", "%s:%s" % [fkey, txt], 1)
			)
			fv.add_child(fapp)
			fc.add_child(fv)
			fgrid.add_child(fc)

	elif asst_tab == "med":
		var top_r := HBoxContainer.new()
		top_r.add_theme_constant_override("separation", 6)
		var b_l70 := UIKit.btn("设气血 < 70% 自动喝药", "assistant.med_life_70", "gold", 11, 30.0)
		b_l70.pressed.connect(func() -> void: UIKit.act("assistant_med_cfg", "life", 70, 1))
		var b_m60 := UIKit.btn("设法力 < 60% 自动补蓝", "assistant.med_mana_60", "jade", 11, 30.0)
		b_m60.pressed.connect(func() -> void: UIKit.act("assistant_med_cfg", "mana", 60, 1))
		var b_p70 := UIKit.btn("设宠血 < 70% 自动喂宠", "assistant.med_pet_70", "default", 11, 30.0)
		b_p70.pressed.connect(func() -> void: UIKit.act("assistant_med_cfg", "pet", 70, 1))
		var esc_on := UIKit.b(asst, "autoEscape")
		var b_esc := UIKit.btn("%s 遇强敌自动逃生" % ("☑" if esc_on else "☐"), "assistant.prot_escape", "default", 11, 30.0)
		b_esc.pressed.connect(func() -> void: UIKit.act("assistant_prot_cfg", "escape", 0 if esc_on else 1))
		var mnt_on := UIKit.b(asst, "autoMount")
		var b_mnt := UIKit.btn("%s 巡逻自动骑乘" % ("☑" if mnt_on else "☐"), "assistant.prot_mount", "default", 11, 30.0)
		b_mnt.pressed.connect(func() -> void: UIKit.act("assistant_prot_cfg", "mount", 0 if mnt_on else 1))
		top_r.add_child(b_l70)
		top_r.add_child(b_m60)
		top_r.add_child(b_p70)
		top_r.add_child(b_esc)
		top_r.add_child(b_mnt)
		content.add_child(top_r)

		var esc_r := HBoxContainer.new()
		esc_r.add_theme_constant_override("separation", 6)
		var esc_specs := [
			["green", "遇绿怪逃跑", UIKit.b(asst, "escapeGreen")],
			["blue", "遇蓝怪逃跑", UIKit.b(asst, "escapeBlue")],
			["purple", "遇紫怪逃跑", UIKit.b(asst, "escapePurple")],
			["gold", "遇金怪逃跑", UIKit.b(asst, "escapeGold")],
		]
		for es in esc_specs:
			var ck: String = es[0]
			var cl: String = es[1]
			var con: bool = es[2]
			var eb := UIKit.btn("%s %s" % ["☑" if con else "☐", cl], "assistant.escape.%s" % ck, "gold" if con else "default", 11, 28.0)
			eb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			eb.pressed.connect(func() -> void: UIKit.act("assistant_prot_cfg", ck, 0 if con else 1))
			esc_r.add_child(eb)
		content.add_child(esc_r)

		for m_v in UIKit.arr(asst, "medicine"):
			var m: Dictionary = m_v
			var mkey := UIKit.s(m, "key")
			var mh := HBoxContainer.new()
			mh.add_theme_constant_override("separation", 6)
			var ml := UIKit.label(
				"%s %s < %d%% 使用 %s（间隔 %ds）" % [
					"☑" if UIKit.b(m, "enabled") else "☐",
					UIKit.s(m, "label"),
					UIKit.i(m, "threshold", 70),
					UIKit.s(m, "itemName", "默认药品"),
					UIKit.i(m, "intervalSec", 3),
				],
				12,
				UIKit.COL_TEXT
			)
			ml.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			mh.add_child(ml)
			var choices := UIKit.arr(m, "choices")
			for ci in range(mini(2, choices.size())):
				var ch_name := str(choices[ci])
				var cb := UIKit.btn("选 %s" % ch_name, "assistant.med.%s.item.%d" % [mkey, ci], "default", 11, 26.0)
				cb.pressed.connect(func() -> void: UIKit.act("assistant_med_cfg", "%s:%s" % [mkey, ch_name]))
				mh.add_child(cb)
			content.add_child(mh)

	elif asst_tab == "items":
		var items_d := UIKit.dict(asst, "items")
		var cur_c := UIKit.i(items_d, "container", 1)
		var bar := HBoxContainer.new()
		bar.add_theme_constant_override("separation", 6)
		for cs in [[1, "包裹栏"], [0, "装备栏"], [2, "仓库栏"]]:
			var ci: int = cs[0]
			var cl: String = cs[1]
			var cb := UIKit.btn(cl, "assistant.items.container.%d" % ci, "gold" if cur_c == ci else "default", 11, 28.0)
			cb.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "container", ci))
			bar.add_child(cb)
		var ub := UIKit.btn("使用选中物品", "assistant.items.use", "jade", 11, 28.0)
		ub.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "use", -1))
		var sb := UIKit.btn("远程出售物品", "assistant.items.sell", "danger", 11, 28.0)
		sb.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "sell", -1))
		bar.add_child(ub)
		bar.add_child(sb)
		content.add_child(bar)

		var i_rows := UIKit.arr(items_d, "rows")
		if i_rows.is_empty():
			content.add_child(UIKit.label("当前栏位无物品", 12, UIKit.COL_MUTED))
		else:
			for r_v in i_rows:
				var r: Dictionary = r_v
				var ridx := UIKit.i(r, "idx")
				var rb := UIKit.btn(
					"%s ×%d（%s） · 价值：%s" % [UIKit.s(r, "name"), UIKit.i(r, "qty", 1), UIKit.s(r, "kindLabel"), UIKit.s(r, "priceLabel")],
					"assistant.items.row.%d" % ridx,
					"active" if UIKit.b(r, "selected") else "default",
					12,
					34.0
				)
				rb.alignment = HORIZONTAL_ALIGNMENT_LEFT
				rb.pressed.connect(func() -> void: UIKit.act("assistant_items_op", "select", ridx))
				content.add_child(rb)

	elif asst_tab == "tasks":
		var td := UIKit.dict(asst, "tasks")
		var split := HBoxContainer.new()
		split.add_theme_constant_override("separation", 10)
		content.add_child(split)

		var lv := VBoxContainer.new()
		lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		lv.add_theme_constant_override("separation", 4)
		lv.add_child(UIKit.label("本图任务名录（%s）" % UIKit.s(td, "listedMap", UIKit.s(UIKit.dict(snap, "hero"), "map")), 12, UIKit.COL_GOLD))
		for r_v in UIKit.arr(td, "rows"):
			var r: Dictionary = r_v
			lv.add_child(UIKit.label("Lv.%d %s — %s" % [UIKit.i(r, "level"), UIKit.s(r, "name"), UIKit.s(r, "npc")], 12, UIKit.COL_TEXT))
		split.add_child(lv)

		var rv := VBoxContainer.new()
		rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rv.add_theme_constant_override("separation", 5)
		var btn_r := HBoxContainer.new()
		btn_r.add_theme_constant_override("separation", 6)
		var rf_b := UIKit.btn("刷新列表", "assistant.tasks.refresh", "default", 11, 28.0)
		rf_b.pressed.connect(func() -> void: UIKit.act("assistant_tasks_op", "refresh"))
		var sel_npc := UIKit.s(td, "selectedNpc")
		var nv_b := UIKit.btn("🧭 寻路前往", "assistant.tasks.navigate", "gold", 11, 28.0)
		nv_b.disabled = (sel_npc == "")
		nv_b.pressed.connect(func() -> void:
			UIKit.act("assistant_tasks_op", "nav:%s" % sel_npc)
			on_close.call()
		)
		btn_r.add_child(rf_b)
		btn_r.add_child(nv_b)
		rv.add_child(btn_r)

		var npcs := UIKit.arr(td, "npcs")
		for ni in range(npcs.size()):
			var npc_name := str(npcs[ni])
			var nb := UIKit.btn(npc_name, "assistant.tasks.npc.%d" % ni, "active" if sel_npc == npc_name else "default", 12, 32.0)
			nb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			nb.pressed.connect(func() -> void: UIKit.act("assistant_tasks_op", "select:%s" % npc_name))
			rv.add_child(nb)
		split.add_child(rv)

	elif asst_tab == "stats":
		var ch_row := HBoxContainer.new()
		ch_row.add_theme_constant_override("separation", 6)
		var ch_in := UIKit.line_edit(asst_chat_text, "自动喊话内容…", "assistant.chat_input", false, 34.0)
		ch_in.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ch_in.text_changed.connect(func(v: String) -> void: asst_chat_text = v)
		var auto_ch := UIKit.b(asst, "autoChat")
		var ch_ap := UIKit.btn("关闭自动喊话" if auto_ch else "开启自动喊话", "assistant.chat_apply", "gold", 12, 34.0)
		ch_ap.pressed.connect(func() -> void:
			var txt := ch_in.text if is_instance_valid(ch_in) else asst_chat_text
			UIKit.act("assistant_chat_cfg", txt, 0 if auto_ch else 1, 20)
		)
		ch_row.add_child(ch_in)
		ch_row.add_child(ch_ap)
		content.add_child(ch_row)

		var st_card := UIKit.card_panel()
		var st_h := HBoxContainer.new()
		var st_lbl := UIKit.label(
			"击杀：%d · 经验：%d · 元神：%d · 拾取：%d" % [
				kills_n,
				UIKit.i(asst, "statsExp", 0),
				UIKit.i(asst, "statsNumen", 0),
				UIKit.i(asst, "statsPickups", 0),
			],
			12,
			UIKit.COL_TEXT
		)
		st_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		st_h.add_child(st_lbl)
		var s_ref := UIKit.btn("刷新统计", "assistant.stats_refresh", "default", 11, 28.0)
		s_ref.pressed.connect(func() -> void: UIKit.act("assistant_stats", "refresh"))
		var s_clr := UIKit.btn("清零统计", "assistant.stats_clear", "danger", 11, 28.0)
		s_clr.pressed.connect(func() -> void: UIKit.act("assistant_stats", "clear"))
		st_h.add_child(s_ref)
		st_h.add_child(s_clr)
		st_card.add_child(st_h)
		content.add_child(st_card)

func _build_ranking(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var rk := UIKit.dict(snap, "ranking")
	var cat := UIKit.i(rk, "category", 0)
	var cats := ["等级榜", "元神榜", "财富榜", "好感榜", "杀手榜", "帮派榜"]
	var tabs: Array = []
	for idx in range(cats.size()):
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
			var rh := HBoxContainer.new()
			var r_rank := UIKit.label("#%d" % (idx + 1), 12, UIKit.COL_GOLD if idx < 3 else UIKit.COL_MUTED)
			r_rank.custom_minimum_size = Vector2(54, 0)
			rh.add_child(r_rank)
			for cell_v in cells:
				var cl := UIKit.label(str(cell_v), 12, UIKit.COL_TEXT)
				cl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
				rh.add_child(cl)
			lv.add_child(rh)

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
		var fb := UIKit.btn(log_cats[idx], "log.cat.%d" % idx, "active" if cur_f == idx else "default", 11, 28.0)
		fb.pressed.connect(func() -> void: UIKit.act("log_filter", "", cap_i))
		f_row.add_child(fb)
	body.add_child(f_row)

	var sc := ScrollContainer.new()
	sc.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(sc)
	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 4)
	sc.add_child(lv)

	var rows := UIKit.arr(pl, "rows")
	if rows.is_empty():
		lv.add_child(UIKit.label("正在读取江湖日志…" if UIKit.b(pl, "loading") else "当前分类暂无记录", 12, UIKit.COL_MUTED))
	else:
		for r_v in rows:
			var r: Dictionary = r_v
			lv.add_child(UIKit.wrap_label("[%s] %s  %s" % [UIKit.s(r, "cat"), UIKit.s(r, "time"), UIKit.s(r, "text")], 12, UIKit.COL_TEXT))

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
		var zb := UIKit.btn("%d%%" % pct, "settings.zoom.%d" % pct, "gold" if zoom_pct == pct else "default", 12, 34.0)
		zb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		zb.pressed.connect(func() -> void: UIKit.act("set_zoom", "", cap_p))
		z_row.add_child(zb)
	lv.add_child(z_row)

	# 自定义按键布局 (HudLayoutEditor): drag the combat keys; saved on this device.
	lv.add_child(UIKit.label("战斗按键布局（拖动摆放，保存在本机）", 12, UIKit.COL_GOLD))
	var lay_row := HBoxContainer.new()
	lay_row.add_theme_constant_override("separation", 6)
	var lay_edit := UIKit.btn("调整按键位置", "settings.hud_layout.edit", "default", 12, 34.0)
	lay_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lay_edit.pressed.connect(func() -> void:
		on_close.call()
		(Engine.get_main_loop() as SceneTree).call_group("outer_hud", "enter_layout_edit")
	)
	lay_row.add_child(lay_edit)
	var lay_reset := UIKit.btn("恢复默认布局", "settings.hud_layout.reset", "default", 12, 34.0)
	lay_reset.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lay_reset.pressed.connect(func() -> void:
		(Engine.get_main_loop() as SceneTree).call_group("outer_hud", "reset_layout")
	)
	lay_row.add_child(lay_reset)
	lv.add_child(lay_row)

	var loc_row := HBoxContainer.new()
	loc_row.add_theme_constant_override("separation", 8)
	loc_row.add_child(UIKit.label("界面语言 / Language:", 12, UIKit.COL_GOLD))
	var zh_b := UIKit.btn("简体中文", "settings.locale.zh", "gold" if cur_locale == "zh" else "default", 12, 30.0)
	zh_b.pressed.connect(func() -> void: UIKit.act("set_locale", "zh"))
	var en_b := UIKit.btn("English", "settings.locale.en", "gold" if cur_locale == "en" else "default", 12, 30.0)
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

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 10)
	split.add_child(rv)

	rv.add_child(UIKit.label("当前角色：%s\n所在地图：%s" % [UIKit.s(hero, "name"), UIKit.s(hero, "map")], 13, UIKit.COL_MUTED))
	var spacer := Control.new()
	spacer.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_child(spacer)

	var rest_b := UIKit.btn("🧘 原地打坐调息", "settings.rest", "jade", 15, 48.0)
	rest_b.pressed.connect(func() -> void:
		UIKit.act("rest")
		on_close.call()
	)
	var trust_b := UIKit.btn("🌙 离线托管挂机", "settings.trust", "default", 15, 48.0)
	trust_b.pressed.connect(func() -> void:
		UIKit.act("logout", "trust")
		on_close.call()
	)
	var out_b := UIKit.btn("返回登录界面", "settings.logout", "danger", 15, 48.0)
	out_b.pressed.connect(func() -> void:
		UIKit.act("logout", "login")
		on_close.call()
	)
	rv.add_child(rest_b)
	rv.add_child(trust_b)
	rv.add_child(out_b)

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
	card.custom_minimum_size = Vector2(430, 0)
	center.add_child(card)

	var v := VBoxContainer.new()
	v.add_theme_constant_override("separation", 12)
	card.add_child(v)

	v.add_child(UIKit.label(UIKit.s(prompt, "title", "江湖提示"), 17, UIKit.COL_GOLD))
	v.add_child(UIKit.wrap_label(UIKit.s(prompt, "msg"), 14, UIKit.COL_TEXT))

	var inp_edit: LineEdit = null
	if p_kind == "input":
		inp_edit = UIKit.line_edit(prompt_draft, "请输入…", "prompt.input", false, 44.0)
		inp_edit.text_changed.connect(func(val: String) -> void: prompt_draft = val)
		v.add_child(inp_edit)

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
				UIKit.act("modal_input", val)
			else:
				UIKit.act("modal_confirm")
		)
		row.add_child(can)
		row.add_child(cfm)
