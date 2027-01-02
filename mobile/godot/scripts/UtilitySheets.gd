class_name UtilitySheets
extends RefCounted

## 帮派榜 lists guilds, not people.
const GUILD_RANKING := 5

var assistant := AssistantSheet.new()
var activity := ActivitySheet.new()
var feedback := FeedbackPage.new()
var prompt := PromptSheet.new()
## Opens the chat page with a name to whisper to (set by `Main`).
var whisper: Callable
## Opens another sheet by its name (set by `Main`).
var open_sheet: Callable

func on_open_sheet(sheet_id: String) -> void:
	if sheet_id == "assistant":
		assistant.open()
	elif sheet_id == "activity":
		activity.open()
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
			activity.build(host, snap, on_close)
		"mail":
			MailSheet.build(host, snap, on_close)
		"ranking":
			_build_ranking(host, snap, on_close)
		"log":
			_build_log(host, snap, on_close)
		"settings":
			SettingsSheet.build(host, snap, open_sheet, on_close)
		"feedback":
			feedback.build(host, snap, on_close)
		"guide":
			GuidePage.build(host, on_close)

func _build_ranking(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var rk := UIKit.dict(snap, "ranking")
	var cat := UIKit.i(rk, "category", 0)
	# By the number of the original's page; its 财富 page (2) is gone.
	var cats := {
		0: "等级榜",
		1: "元神榜",
		3: "好感榜",
		4: "杀手榜",
		5: "帮派榜",
		7: "华中击杀",
		8: "装备收集",
	}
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

	var parts := PageKit.list("", 4)
	body.add_child(parts[0])
	var lv: VBoxContainer = parts[1]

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

func forget_prompt() -> void:
	prompt.forget()

func build_prompt(host: Control, data: Dictionary) -> void:
	prompt.build(host, data)
