class_name TasksSheet
extends RefCounted

## 江湖榜文 · 任务 sheet: active quest tree + detail pane + 可接任务查询.

var tab: String = "active"
var sel_idx: int = 0
## Headings of the task tree the player has folded, by their path.
var folded: Dictionary = {}
## 剩余时间 of a timed task, counted down from the last server value.
var _timer_seen: Dictionary = {}

func open() -> void:
	tab = "active"
	sel_idx = 0

## A heading of the task tree; a tap folds what is under it.
func _heading(node: Dictionary, fold_id: String, index: int, rerender: Callable) -> Button:
	var is_folded := folded.has(fold_id)
	var text := "%s%s %s" % ["　".repeat(UIKit.i(node, "depth")), "▸" if is_folded else "▾", UIKit.s(node, "label")]
	var b := UIKit.btn(text, "tasks.group.%d" % index, "subtle", 13, 38.0)
	b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	b.add_theme_color_override("font_color", UIKit.COL_GOLD)
	# The list gets a finger's drag to scroll.
	b.mouse_filter = Control.MOUSE_FILTER_PASS
	b.pressed.connect(func() -> void:
		if is_folded:
			folded.erase(fold_id)
		else:
			folded[fold_id] = true
		rerender.call()
	)
	return b

## A button for each person of the step: the names in the text are links too,
## but small ones.
static func _npc_links(links: Array, go: Callable) -> Control:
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

func build(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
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
		tab,
		func(tid: String) -> void:
			tab = tid
			if tid == "query":
				UIKit.act("request_task_query")
			rerender.call(),
		on_close
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	if tab == "active":
		_build_active(body, tasks_d, quests, on_close, rerender)
	else:
		_build_query(body, query_rows, on_close)

func _build_active(body: VBoxContainer, tasks_d: Dictionary, quests: Array, on_close: Callable, rerender: Callable) -> void:
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)

	var left := PageKit.list("", 8, 380.0)
	split.add_child(left[0])
	var lv: VBoxContainer = left[1]

	if quests.is_empty():
		lv.add_child(UIKit.label("当前暂无进行中的任务", 13, UIKit.COL_MUTED))
	else:
		sel_idx = clampi(sel_idx, 0, quests.size() - 1)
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
				if folded.has(fold_id):
					folded_at = depth
				lv.add_child(_heading(node, fold_id, heading - 1, rerender))
				continue
			var q: Dictionary = quests[qi]
			var row_idx := UIKit.i(q, "idx", qi)
			var is_sel := (qi == sel_idx)
			var q_txt := UIKit.s(q, "title")
			if not UIKit.b(q, "done"):
				q_txt += "  [%s]" % UIKit.s(q, "status", "进行中")
			var rb := UIKit.btn(q_txt, "tasks.row.%d" % row_idx, "active" if is_sel else "default", 14, 48.0)
			rb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			var cap_qi := qi
			rb.pressed.connect(func() -> void:
				sel_idx = cap_qi
				rerender.call()
			)
			lv.add_child(rb)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 8)
	split.add_child(rv)

	if quests.is_empty():
		return

	var aq: Dictionary = quests[clampi(sel_idx, 0, quests.size() - 1)]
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
		rv.add_child(_npc_links(people, go_link))

	var desc := PageKit.list("task %d" % sel_idx, 5)
	rv.add_child(desc[0])
	var dv: VBoxContainer = desc[1]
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
	var q_idx := UIKit.i(aq, "idx", sel_idx)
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

static func _build_query(body: VBoxContainer, query_rows: Array, on_close: Callable) -> void:
	var parts := PageKit.list("", 8)
	body.add_child(parts[0])
	var qv: VBoxContainer = parts[1]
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
