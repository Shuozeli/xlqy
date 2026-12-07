class_name ChatDrawer
extends Control

const CHANNELS := [
	{"id": -1, "label": "全部"},
	{"id": 0, "label": "世界"},
	{"id": 2, "label": "附近"},
	{"id": 3, "label": "组队"},
	{"id": 4, "label": "帮派"},
	{"id": 5, "label": "私聊"},
	{"id": 6, "label": "系统"},
]

const SEND_CHANNELS := [
	{"id": 0, "label": "世界"},
	{"id": 1, "label": "本图"},
	{"id": 2, "label": "附近"},
	{"id": 3, "label": "组队"},
	{"id": 4, "label": "帮派"},
	{"id": 5, "label": "私聊"},
]

const QUICK_PHRASES := ["组队刷怪啦！", "求大侠带过任务", "收强化宝石", "杭州城集合"]

var on_close_cb: Callable
var filter_ch: int = -1
var send_ch: int = 0
var target_name: String = ""
var draft_text: String = ""
var last_lines_sig: String = ""
var last_chat_data: Dictionary = {}

var built_chrome: bool = false
var tab_btns: Dictionary = {}
var lines_box: VBoxContainer = null
var ch_cycle_btn: Button = null
var target_edit: LineEdit = null
var input_edit: LineEdit = null

func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_ensure_chrome()

func set_send_channel(ch_id: int) -> void:
	send_ch = clampi(ch_id, 0, 5)
	_sync_controls()

func sync_chat(chat: Dictionary) -> void:
	_ensure_chrome()
	last_chat_data = chat
	if target_name == "" and UIKit.s(chat, "target") != "":
		target_name = UIKit.s(chat, "target")
	_sync_controls()

	var lines := UIKit.arr(chat, "lines")
	var last_txt := ""
	if not lines.is_empty() and typeof(lines[lines.size() - 1]) == TYPE_DICTIONARY:
		last_txt = UIKit.s(lines[lines.size() - 1], "text")
	var sig := "%d|%d|%s" % [filter_ch, lines.size(), last_txt]
	if sig == last_lines_sig:
		return
	last_lines_sig = sig
	_rebuild_lines(lines)

func _sync_controls() -> void:
	var cur_ch_label := "世界"
	for sc in SEND_CHANNELS:
		if sc["id"] == send_ch:
			cur_ch_label = sc["label"]
	if ch_cycle_btn != null and is_instance_valid(ch_cycle_btn):
		ch_cycle_btn.text = "频道:%s" % cur_ch_label
	if target_edit != null and is_instance_valid(target_edit):
		var want_vis := (send_ch == 5)
		if target_edit.visible != want_vis:
			target_edit.visible = want_vis
			UIKit.mark_dirty()
		if want_vis and not target_edit.has_focus() and target_edit.text != target_name:
			target_edit.text = target_name
	for cid in tab_btns.keys():
		var tb: Button = tab_btns[cid]
		if is_instance_valid(tb):
			var is_act := (filter_ch == int(cid))
			if is_act:
				UIKit.apply_btn_style(tb, Color(0.38, 0.29, 0.13, 0.98), UIKit.COL_GOLD, UIKit.COL_GOLD)
			else:
				UIKit.apply_btn_style(tb, Color(0.15, 0.20, 0.27, 0.96), Color(0.925, 0.776, 0.455, 0.48), UIKit.COL_TEXT)

func _send_msg(override_text: String = "") -> void:
	if input_edit != null and is_instance_valid(input_edit):
		draft_text = input_edit.text
	if target_edit != null and is_instance_valid(target_edit) and target_edit.visible:
		target_name = target_edit.text
	var msg := (override_text if override_text != "" else draft_text).strip_edges()
	if msg == "":
		return
	if send_ch == 5 and target_name.strip_edges() != "":
		UIKit.act("chat_target", target_name.strip_edges())
	UIKit.act("chat_send", msg, send_ch)
	if override_text == "":
		draft_text = ""
		if input_edit != null and is_instance_valid(input_edit):
			input_edit.text = ""

func _ensure_chrome() -> void:
	if built_chrome and lines_box != null and is_instance_valid(lines_box):
		return
	built_chrome = true
	UIKit.clear_children(self)
	tab_btns.clear()

	var sh := UIKit.make_sheet(
		"sheet.chat",
		"江湖传音",
		[],
		"",
		Callable(),
		func() -> void:
			if on_close_cb.is_valid():
				on_close_cb.call(),
		1100.0,
		526.0
	)
	add_child(sh["root"])
	var hr: HBoxContainer = sh["header_right"]
	for ch in CHANNELS:
		var cid: int = ch["id"]
		var tb := UIKit.btn(ch["label"], "chat.tab.%d" % cid, "active" if filter_ch == cid else "default", 13, 38.0)
		tb.pressed.connect(func() -> void:
			filter_ch = cid
			if cid >= 0 and cid <= 5:
				send_ch = cid
			last_lines_sig = ""
			sync_chat(last_chat_data)
		)
		tab_btns[cid] = tb
		hr.add_child(tb)

	var clr := UIKit.btn("清屏", "chat.clear", "default", 13, 38.0)
	clr.pressed.connect(func() -> void: UIKit.act("chat_clear"))
	hr.add_child(clr)

	var cls2 := UIKit.btn("收起", "chat.close", "default", 13, 38.0)
	cls2.pressed.connect(func() -> void:
		if on_close_cb.is_valid():
			on_close_cb.call()
	)
	hr.add_child(cls2)

	var body: VBoxContainer = sh["body"]
	var scroll := ScrollContainer.new()
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(scroll)

	lines_box = VBoxContainer.new()
	lines_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lines_box.add_theme_constant_override("separation", 6)
	scroll.add_child(lines_box)

	var qp_row := HBoxContainer.new()
	qp_row.add_theme_constant_override("separation", 8)
	body.add_child(qp_row)
	for phrase in QUICK_PHRASES:
		var pb := UIKit.btn(phrase, "", "default", 13, 38.0)
		var p_str: String = phrase
		pb.pressed.connect(func() -> void: _send_msg(p_str))
		qp_row.add_child(pb)

	var in_row := HBoxContainer.new()
	in_row.add_theme_constant_override("separation", 8)
	body.add_child(in_row)

	ch_cycle_btn = UIKit.btn("频道:世界", "chat.send_ch", "active", 14, 46.0)
	ch_cycle_btn.pressed.connect(func() -> void:
		send_ch = (send_ch + 1) % 6
		_sync_controls()
	)
	in_row.add_child(ch_cycle_btn)

	target_edit = UIKit.line_edit(target_name, "私聊对象", "chat.target", false, 46.0)
	target_edit.custom_minimum_size = Vector2(120, 46)
	target_edit.visible = (send_ch == 5)
	target_edit.text_changed.connect(func(v: String) -> void: target_name = v)
	in_row.add_child(target_edit)

	input_edit = UIKit.line_edit(draft_text, "输入聊天内容…", "chat.input", false, 46.0)
	input_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	input_edit.text_changed.connect(func(v: String) -> void: draft_text = v)
	input_edit.text_submitted.connect(func(_v: String) -> void: _send_msg())
	in_row.add_child(input_edit)

	var send_b := UIKit.btn("发送", "chat.send", "gold", 15, 46.0)
	send_b.custom_minimum_size = Vector2(88, 46)
	send_b.pressed.connect(func() -> void: _send_msg())
	in_row.add_child(send_b)
	_sync_controls()

func _rebuild_lines(lines: Array) -> void:
	if lines_box == null or not is_instance_valid(lines_box):
		return
	UIKit.clear_children(lines_box)
	var visible_count := 0
	for l_item in lines:
		if typeof(l_item) != TYPE_DICTIONARY:
			continue
		var line: Dictionary = l_item
		var lch := UIKit.i(line, "ch", 0)
		var show := (filter_ch == -1) or (filter_ch == 6 and lch >= 6) or (lch == filter_ch)
		if not show:
			continue
		visible_count += 1
		var from_s := UIKit.s(line, "from")
		var txt := "[%s] %s%s" % [
			UIKit.s(line, "chTag", "世"),
			("%s: " % from_s) if from_s != "" else "",
			UIKit.s(line, "text"),
		]
		var row_b := UIKit.btn(txt, "", "default", 13, 38.0)
		row_b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		if from_s != "":
			row_b.pressed.connect(func() -> void:
				send_ch = 5
				target_name = from_s
				_sync_controls()
			)
		lines_box.add_child(row_b)

	if visible_count == 0:
		lines_box.add_child(UIKit.label("当前频道暂无消息", 12, UIKit.COL_MUTED))
