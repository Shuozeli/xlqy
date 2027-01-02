class_name AssistantCombatPages
extends RefCounted

## Combat & automation setting pages of `AssistantSheet`: 挂机, 吃药, 打坐防护, 技能, 过滤.

const PERCENTS := [10, 20, 30, 40, 50, 60, 70, 80, 90]
const MED_SECONDS := [2, 3, 4, 5, 6, 7, 8, 9, 10]
const ATTACK_SECONDS := [1, 2, 3, 4, 5, 6, 7, 8, 9, 10]
const SUPPORT_SECONDS := [30, 60, 100, 200, 300, 400, 500, 600]
const IDLE_SECONDS := [10, 20, 30, 60, 90, 120, 180, 300]
const FILTERS := [
	["combat", "打怪", "只打名单里的怪（全名匹配）", "现在什么怪都不会打"],
	["pickup", "拾取", "只捡名单里的东西", "现在什么都不会捡"],
	["gather", "采集", "只采名单里的药材", "现在什么都不会采"],
	["mine", "挖矿", "只挖名单里的矿", "现在什么都不会挖"],
]
const LEGACY_KEYS := ["pickup", "skin", "gather", "mine", "combat"]

static func split_names(text: String) -> Array:
	var out: Array = []
	for part in text.replace("，", "\n").replace(",", "\n").replace("、", "\n").replace("；", "\n").replace(";", "\n").split("\n"):
		var n := part.strip_edges()
		if n != "" and not out.has(n):
			out.append(n)
	return out

static func split_lines(text: String) -> Array:
	var out: Array = []
	for part in text.split("\n"):
		if part.strip_edges() != "":
			out.append(part)
	return out

static func quick_names(snap: Dictionary) -> Array:
	var out: Array = []
	for q in UIKit.arr(snap, "quickSkills"):
		out.append(UIKit.s(q, "name") if typeof(q) == TYPE_DICTIONARY else "")
	return out

# ── 挂机 ────────────────────────────────────────────────────────────────────

static func page_basic(s: AssistantSheet, page: VBoxContainer) -> void:
	_switch_group(s, page, "挂机时做什么", [
		["打怪", "autoAttack", "assistant.opt.attack", "activity.combat"],
		["捡东西", "autoPickup", "assistant.opt.pickup", "activity.pickup"],
		["采药", "autoGather", "assistant.opt.gather", "activity.gather"],
		["挖矿", "autoDig", "assistant.opt.dig", "activity.mine"],
		["剥取", "autoPeel", "assistant.opt.peel", "activity.skin"],
		["捕捉宠物", "autoCapture", "assistant.basic.capture", "basic.capture"],
		["自动开宝箱", "autoOpenTreasure", "assistant.basic.treasure", "basic.treasure"],
	])
	if UIKit.arr(s._asst, "legacyFilters").is_empty():
		_grade_row(s, page)
		var combat := UIKit.dict(UIKit.dict(s._asst, "filters"), "combat")
		if UIKit.b(combat, "enabled") and split_lines(UIKit.s(combat, "text")).is_empty():
			page.add_child(UIKit.wrap_label("打怪名单为空，请填写完整怪名或关闭名称过滤。", 13, UIKit.COL_DANGER, "assistant.filter.empty"))
	_switch_group(s, page, "保护自己（细节在左边各页里调）", [
		["自动吃药", "autoEat", "assistant.opt.eat", "medicine.enabled"],
		["自动打坐", "autoSit", "assistant.opt.sit", "meditation.enabled"],
		["自动逃跑", "autoEscape", "assistant.opt.escape", "escape.enabled"],
	], ["效率保护", UIKit.b(UIKit.dict(s._asst, "efficiency"), "enabled"), "assistant.opt.efficiency", "efficiency.enabled"])
	_switch_group(s, page, "顺手帮忙", [
		["自动组队", "autoTeam", "assistant.basic.team", "basic.team"],
		["自动修理", "autoRepair", "assistant.basic.repair", "basic.repair"],
		["自动开包", "autoOpenPackage", "assistant.basic.package", "basic.package"],
		["自动骑坐骑", "autoMount", "assistant.prot_mount", "mount"],
		["自动喊话", "autoChat", "assistant.opt.chat", "chat.enabled"],
		["显示血量数字", "showLife", "assistant.opt.show_life", "show_life"],
	])
	_file_card(s, page)

static func _file_card(s: AssistantSheet, page: VBoxContainer) -> void:
	var card := s._card("设置文件", "和电脑版用同一种文件，换手机或换电脑都能接着用。读取后马上生效。")
	var works := AssistantFile.available()
	# Above the keys: this card ends the page, and what comes below them is out of sight.
	var said := s.file.message if works else AssistantFile.NO_FILE_PAGE
	if said != "":
		card.add_child(UIKit.wrap_label(said, 12, UIKit.COL_GOLD, "assistant.file.message"))
	var row := s._row()
	for spec in [["保存到文件", "assistant.file.save", s.file.save], ["从文件读取", "assistant.file.load", s.file.load_file]]:
		var b := UIKit.btn(spec[0], spec[1], "default", 13, 44.0)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.disabled = not works
		b.pressed.connect(spec[2])
		row.add_child(b)
	card.add_child(row)
	page.add_child(card.get_parent())

## Which monster colours 自动打怪 attacks, together with the name list.
static func _grade_row(s: AssistantSheet, page: Control) -> void:
	page.add_child(UIKit.label("只打勾选的品质，开启名称过滤后还须符合名单", 12, UIKit.COL_GOLD))
	var g := s._grid(3)
	var none := UIKit.arr(s._asst, "attackGrades").size() == 5
	for c_v in UIKit.arr(s._asst, "attackGrades"):
		var c: Dictionary = c_v
		var grade := UIKit.i(c, "grade")
		var on := UIKit.b(c, "on")
		none = none and not on
		g.add_child(s._set_switch(UIKit.s(c, "label"), on, "assistant.grade.%d" % grade, "filter.grade.%d" % grade, 42.0))
	var select_all := UIKit.btn("恢复全选" if none else "全选", "assistant.grade.all", "gold", 13, 42.0)
	select_all.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	select_all.pressed.connect(func() -> void: s._write("filter.grade.all", 1))
	g.add_child(select_all)
	page.add_child(g)
	if none and UIKit.b(s._asst, "autoAttack"):
		page.add_child(UIKit.wrap_label("未选品质，无法打怪！请点恢复全选。", 13, UIKit.COL_DANGER, "assistant.grade.warning"))

static func _switch_group(s: AssistantSheet, page: VBoxContainer, title: String, specs: Array, extra: Array = []) -> void:
	page.add_child(UIKit.label(title, 12, UIKit.COL_GOLD))
	var g := s._grid(4)
	for sp in specs:
		g.add_child(s._set_switch(sp[0], UIKit.b(s._asst, sp[1]), sp[2], sp[3]))
	if not extra.is_empty():
		g.add_child(s._set_switch(extra[0], extra[1], extra[2], extra[3]))
	page.add_child(g)

# ── 吃药 ────────────────────────────────────────────────────────────────────

static func page_medicine(s: AssistantSheet, page: VBoxContainer) -> void:
	var master := UIKit.b(s._asst, "autoEat")
	page.add_child(s._set_switch("自动吃药", master, "assistant.med.master", "medicine.enabled"))
	for m_v in UIKit.arr(s._asst, "medicine"):
		var m: Dictionary = m_v
		var key := UIKit.s(m, "key")
		var name_txt := UIKit.s(m, "label")
		var on := UIKit.b(m, "enabled")
		var card := s._card()
		var r := s._row()
		card.add_child(r)
		var sw := s._set_switch(name_txt, on, "assistant.med.%s.toggle" % key, "medicine.%s.enabled" % key)
		sw.size_flags_horizontal = Control.SIZE_FILL
		sw.custom_minimum_size.x = 138
		r.add_child(sw)
		var detail := s._row(6)
		detail.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		r.add_child(detail)
		detail.add_child(s._small("低于"))
		detail.add_child(s._stepper(UIKit.i(m, "threshold"), "%", PERCENTS, "assistant.med.%s.threshold" % key,
			"medicine.%s.threshold" % key, "%s低于多少就吃药" % name_txt, 1, 100))
		detail.add_child(s._small("吃"))
		var item := UIKit.s(m, "itemName")
		var ib := UIKit.btn(item if item != "" else "选药", "assistant.med.%s.item" % key, "default" if item != "" else "gold", 13, 40.0)
		ib.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ib.clip_text = true
		ib.pressed.connect(func() -> void:
			var opts: Array = []
			for c in UIKit.arr(m, "choices"):
				opts.append({"label": str(c), "value": str(c)})
			s._open_picker({
				"title": "%s吃什么药" % name_txt, "choices": opts, "current": item,
				"path": "medicine.%s.item" % key, "mode": "text", "columns": 3,
				"hud": "assistant.med.%s.item" % key,
				"empty": "包裹和快捷栏里没有能用的药，也可以自己填名字。",
			})
		)
		detail.add_child(ib)
		detail.add_child(s._small("每"))
		detail.add_child(s._stepper(UIKit.i(m, "intervalSec"), "秒", MED_SECONDS, "assistant.med.%s.interval" % key,
			"medicine.%s.interval" % key, "最快几秒吃一次", 1, 3600))
		if not (master and on):
			detail.modulate.a = 0.6
		page.add_child(card.get_parent())

# ── 打坐防护 ────────────────────────────────────────────────────────────────

static func page_guard(s: AssistantSheet, page: VBoxContainer) -> void:
	var master := UIKit.b(s._asst, "autoSit")
	var sit := s._card()
	sit.add_child(s._set_switch("自动打坐", master, "assistant.sit.master", "meditation.enabled"))
	var g := s._grid(2)
	for m_v in UIKit.arr(s._asst, "meditation"):
		var m: Dictionary = m_v
		var key := UIKit.s(m, "key")
		var name_txt := UIKit.s(m, "label")
		var on := UIKit.b(m, "enabled")
		var r := s._row(6)
		r.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var sw := s._set_switch(name_txt, on, "assistant.sit.%s.toggle" % key, "meditation.%s.enabled" % key, 42.0)
		sw.custom_minimum_size.x = 130
		r.add_child(sw)
		var st := s._stepper(UIKit.i(m, "threshold"), "%", PERCENTS, "assistant.sit.%s.threshold" % key,
			"meditation.%s.threshold" % key, "%s低于多少就打坐" % name_txt, 1, 100)
		r.add_child(s._small("低于"))
		r.add_child(st)
		if not (master and on):
			st.modulate.a = 0.6
		g.add_child(r)
	sit.add_child(g)
	sit.add_child(UIKit.wrap_label("坐下后要等全部回满才起来。想马上起来，点上面的「停止挂机」。", 11, UIKit.COL_MUTED))
	page.add_child(sit.get_parent())

	var esc := s._card()
	var esc_on := UIKit.b(s._asst, "autoEscape")
	esc.add_child(s._set_switch("自动逃跑：碰到这些怪就跑", esc_on, "assistant.prot_escape", "escape.enabled"))
	var eg := s._grid(4)
	for e in [["绿怪", "escapeGreen", "green"], ["蓝怪", "escapeBlue", "blue"], ["紫怪", "escapePurple", "purple"], ["金怪", "escapeGold", "gold"]]:
		eg.add_child(s._set_switch(e[0], UIKit.b(s._asst, e[1]), "assistant.escape.%s" % e[2], "escape.%s" % e[2], 42.0))
	esc.add_child(eg)
	esc.add_child(UIKit.wrap_label("关闭自动逃跑后，仍会跳过这里勾选的颜色。想打该颜色，请取消勾选。", 12, UIKit.COL_GOLD))
	page.add_child(esc.get_parent())

	var eff := UIKit.dict(s._asst, "efficiency")
	var eff_on := UIKit.b(eff, "enabled")
	var ec := s._card()
	var er := s._row()
	er.add_child(s._set_switch("效率保护", eff_on, "assistant.efficiency.toggle", "efficiency.enabled"))
	var es := s._stepper(UIKit.i(eff, "interval", 60), "秒", IDLE_SECONDS, "assistant.efficiency.interval",
		"efficiency.interval", "多久没动就传送", 5, 3600)
	if not eff_on:
		es.modulate.a = 0.6
	er.add_child(es)
	ec.add_child(er)
	ec.add_child(UIKit.wrap_label("这么久没有移动也没打到东西，就自动随机传送。先用随机传送卷轴，用不了时用一张随机传送符。", 11, UIKit.COL_MUTED))
	page.add_child(ec.get_parent())

# ── 技能 ────────────────────────────────────────────────────────────────────

static func page_skills(s: AssistantSheet, page: VBoxContainer) -> void:
	page.add_child(UIKit.wrap_label("助手按快捷栏的 F1–F10 放技能。先把技能放到快捷栏，再在这里选用哪个键。", 12, UIKit.COL_MUTED))
	_skill_group(s, page, "攻击技能", "attack", UIKit.arr(s._asst, "attackSkills"), ATTACK_SECONDS)
	_skill_group(s, page, "辅助技能", "support", UIKit.arr(s._asst, "supportSkills"), SUPPORT_SECONDS)

static func _skill_group(s: AssistantSheet, page: VBoxContainer, title: String, group: String, rows: Array, seconds: Array) -> void:
	var quick: Array = UIKit.arr(s._snap, "quickSkills")
	var names := quick_names(s._snap)
	var card := s._card(title)
	for row_v in rows:
		var row: Dictionary = row_v
		var idx := UIKit.i(row, "idx")
		var slot := UIKit.i(row, "quickSlot")
		var skill: String = names[slot] if slot >= 0 and slot < names.size() else ""
		var on := UIKit.b(row, "enabled")
		var id := "assistant.skill.%s.%d" % [group, idx]
		var path := "skill.%s.%d" % [group, idx]
		var r := s._row()
		var sw := s._set_switch("第 %d 招" % (idx + 1), on, "%s.toggle" % id, "%s.enabled" % path, 42.0)
		sw.size_flags_horizontal = Control.SIZE_FILL
		sw.custom_minimum_size.x = 160
		r.add_child(sw)
		var kb := UIKit.btn("%s  %s" % [UIKit.s(row, "label"), skill if skill != "" else "（空的）"], "%s.key" % id, "default", 13, 42.0)
		kb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		kb.alignment = HORIZONTAL_ALIGNMENT_LEFT
		kb.clip_text = true
		if skill != "" and slot >= 0 and slot < quick.size() and typeof(quick[slot]) == TYPE_DICTIONARY:
			UIKit.attach_btn_icon(kb, UIKit.s(quick[slot], "icon"))
		kb.pressed.connect(func() -> void:
			var opts: Array = []
			for k in range(10):
				var nm: String = names[k] if k < names.size() else ""
				opts.append({
					"label": "F%d  %s" % [k + 1, nm if nm != "" else "（空的）"],
					"value": k,
					"icon": UIKit.s(quick[k], "icon") if nm != "" and k < quick.size() and typeof(quick[k]) == TYPE_DICTIONARY else "",
				})
			s._open_picker({
				"title": "%s第 %d 招用哪个键" % [title, idx + 1], "choices": opts, "current": slot,
				"path": "%s.key" % path, "columns": 2, "hud": "%s.key" % id,
			})
		)
		r.add_child(kb)
		r.add_child(s._small("每"))
		r.add_child(s._stepper(UIKit.i(row, "intervalSec", 3), "秒", seconds, "%s.interval" % id,
			"%s.interval" % path, "隔几秒放一次", 1, 3600))
		if not on:
			kb.modulate.a = 0.6
		card.add_child(r)
	page.add_child(card.get_parent())

# ── 过滤 ────────────────────────────────────────────────────────────────────

static func page_filters(s: AssistantSheet, page: VBoxContainer) -> void:
	var legacy := UIKit.arr(s._asst, "legacyFilters")
	if not legacy.is_empty():
		_legacy_filters(s, page, legacy)
		return
	var filters_d := UIKit.dict(s._asst, "filters")
	var spec: Array = FILTERS[0]
	var seg := s._row(6)
	for f in FILTERS:
		var key: String = f[0]
		if key == s.filter_key:
			spec = f
		var is_on := UIKit.b(UIKit.dict(filters_d, key), "enabled")
		var b := UIKit.btn("%s%s" % [f[1], " · 开" if is_on else ""], "assistant.filter.tab.%s" % key, "gold" if key == s.filter_key else "default", 14, 42.0)
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.pressed.connect(func() -> void:
			s.filter_key = key
			s._rerender()
		)
		seg.add_child(b)
	page.add_child(seg)

	var cur := UIKit.dict(filters_d, s.filter_key)
	var on := UIKit.b(cur, "enabled")
	var names := split_lines(UIKit.s(cur, "text"))
	var fk := s.filter_key
	var draft_key := "filter.%s" % fk
	var save := func(next: Array, enable: bool) -> void:
		s._write_text("filter.%s.lines" % fk, "\n".join(PackedStringArray(next)))
		if enable and not on:
			s._write("filter.%s.enabled" % fk, 1)
	var add := func(extra: Array) -> void:
		var next := names.duplicate()
		for n in extra:
			if not next.has(n):
				next.append(n)
		if next.size() != names.size():
			save.call(next, true)

	var card := s._card()
	if fk == "combat":
		_grade_row(s, card)
	card.add_child(s._set_switch(str(spec[2]), on, "assistant.filter.%s.toggle" % fk, "filter.%s.enabled" % fk))
	if on and names.is_empty():
		card.add_child(UIKit.wrap_label("名单为空，%s。请填写全名或关闭名称过滤。" % spec[3], 12, UIKit.COL_DANGER, "assistant.filter.empty"))
	var ir := s._row()
	var submit := func() -> void:
		var typed := split_names(str(s.drafts.get(draft_key, "")))
		s.drafts.erase(draft_key)
		add.call(typed)
		s._rerender()
	ir.add_child(s._input(draft_key, "名字要写全，几个名字用逗号隔开", "assistant.filter.%s.input" % fk, submit))
	var ab := UIKit.btn("加进名单", "assistant.filter.%s.apply" % fk, "jade", 13, 42.0)
	ab.pressed.connect(submit)
	ir.add_child(ab)
	card.add_child(ir)

	var near: Array = []
	for n in UIKit.arr(UIKit.dict(s._asst, "nearby"), fk):
		if not names.has(str(n)):
			near.append(str(n))
	if not near.is_empty():
		card.add_child(UIKit.label("附近有，点一下就加", 12, UIKit.COL_MUTED))
		var nf := s._flow()
		for ni in range(near.size()):
			var nm: String = near[ni]
			var nb := UIKit.btn("+ %s" % nm, "assistant.filter.near.%d" % ni, "default", 13, 40.0)
			nb.pressed.connect(func() -> void: add.call([nm]))
			nf.add_child(nb)
		card.add_child(nf)
	page.add_child(card.get_parent())

	if names.is_empty():
		return
	var lc := s._card("名单（%d 个），点一下去掉" % names.size())
	var lf := s._flow()
	for li in range(names.size()):
		var nm: String = names[li]
		var xb := UIKit.btn("%s  ✕" % nm, "assistant.filter.name.%d" % li, "active", 13, 40.0)
		xb.pressed.connect(func() -> void:
			var next := names.duplicate()
			next.erase(nm)
			save.call(next, false)
		)
		lf.add_child(xb)
	lc.add_child(lf)
	page.add_child(lc.get_parent())

static func _legacy_filters(s: AssistantSheet, page: VBoxContainer, legacy: Array) -> void:
	page.add_child(UIKit.wrap_label("下面是旧版留下的过滤规则，新版用不了。先看一眼内容，再清掉；清完就能正常设置了。", 12, UIKit.COL_TEXT))
	for g_v in legacy:
		var g: Dictionary = g_v
		var kind := UIKit.i(g, "activity")
		if kind < 0 or kind >= LEGACY_KEYS.size():
			continue
		var card := s._card(UIKit.s(g, "title"))
		for d in UIKit.arr(g, "details"):
			card.add_child(UIKit.wrap_label(str(d), 11, UIKit.COL_MUTED))
		var key: String = LEGACY_KEYS[kind]
		var b := UIKit.btn("清掉「%s」的旧规则" % UIKit.s(g, "title"), "assistant.filter.legacy.%s" % key, "danger", 13, 42.0)
		b.size_flags_horizontal = Control.SIZE_SHRINK_BEGIN
		b.pressed.connect(func() -> void: s._write("filter.legacy.%s" % key, 1))
		card.add_child(b)
		page.add_child(card.get_parent())
