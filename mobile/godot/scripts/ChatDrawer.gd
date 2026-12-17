class_name ChatDrawer
extends Control

const CHANNELS := [
	{"id": -1, "label": "全部"},
	{"id": 0, "label": "世界"},
	{"id": 1, "label": "本图"},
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
var single_line := true
var send_ch: int = 0
var target_name: String = ""
var draft_text: String = ""
var last_lines_sig: String = ""
var last_chat_data: Dictionary = {}

var built_chrome: bool = false
var tab_btns: Dictionary = {}
var lines_scroll: ScrollContainer = null
var lines_box: VBoxContainer = null
var ch_cycle_btn: Button = null
var target_edit: LineEdit = null
var input_edit: LineEdit = null

## Where the list goes once the next rebuild is laid out: the newest line, or
## the offset the player was reading at.
var follow_newest: bool = true
var keep_offset: int = 0
var settling: bool = false
var awaiting_layout: bool = false
## The newest line is on screen; it stays there when a panel takes room.
var at_newest: bool = true

var extras := ChatExtras.new()
var extras_box: VBoxContainer = null
var notice_lbl: Label = null
var last_enabled: Array = []
## The line on its way to the reducer: it stays in the box until it is taken.
var waiting_text: String = ""
var send_serial: int = 0
var sent_at_ms: int = -1000

func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	_ensure_chrome()

func _notification(what: int) -> void:
	if what != NOTIFICATION_VISIBILITY_CHANGED:
		return
	if visible:
		_show_newest()
	else:
		extras.close(last_chat_data)

## The next sync rebuilds the list and shows its last line.
func _show_newest() -> void:
	follow_newest = true
	last_lines_sig = ""

func set_send_channel(ch_id: int) -> void:
	send_ch = clampi(ch_id, 0, 5)
	_sync_controls()

func sync_chat(chat: Dictionary) -> void:
	_ensure_chrome()
	last_chat_data = chat
	if target_name == "" and UIKit.s(chat, "target") != "":
		target_name = UIKit.s(chat, "target")
	_sync_controls()
	_sync_sent(UIKit.dict(chat, "controls"))
	last_enabled = UIKit.arr(UIKit.dict(chat, "controls"), "enabled")
	_sync_extras()

	var lines := UIKit.arr(chat, "lines")
	var sig := "%d|%d|%d" % [filter_ch, lines.hash(), last_enabled.hash()]
	if sig == last_lines_sig:
		return
	last_lines_sig = sig
	_rebuild_lines(lines)

## 单句聊天: on, the keyboard goes away after a line; off, it stays for the next.
func _after_send() -> void:
	if input_edit == null or not is_instance_valid(input_edit):
		return
	if single_line:
		input_edit.release_focus()
	else:
		input_edit.grab_focus()
		input_edit.edit()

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

func _sync_extras() -> void:
	if extras_box == null or not is_instance_valid(extras_box):
		return
	extras.sync(extras_box, last_chat_data, send_ch, func(text: String) -> void:
		draft_text = text
		if is_instance_valid(input_edit):
			input_edit.text = text
			UIKit.mark_dirty()
	, func(pname: String) -> void:
		target_name = pname
		send_ch = 5
		_sync_controls()
		_sync_extras()
	)

## A taken line leaves the box; a refused one stays, with the reason under it.
func _sync_sent(controls: Dictionary) -> void:
	var serial := UIKit.i(controls, "sendSerial")
	if serial == send_serial:
		return
	send_serial = serial
	var refusal := UIKit.s(controls, "sendRefusal")
	_show_notice("没有发出去：%s" % refusal if refusal != "" else "")
	if refusal == "" and draft_text.strip_edges() == waiting_text:
		draft_text = ""
		if is_instance_valid(input_edit):
			input_edit.text = ""
	waiting_text = ""

func _show_notice(text: String) -> void:
	if notice_lbl == null or not is_instance_valid(notice_lbl):
		return
	notice_lbl.text = text
	notice_lbl.visible = text != ""
	UIKit.mark_dirty()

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
	# A second tap before the answer would come back as 发言间隔时间太短.
	var now := Time.get_ticks_msec()
	if now - sent_at_ms < 400:
		return
	sent_at_ms = now
	waiting_text = msg if override_text == "" else ""
	UIKit.act("chat_send", msg, send_ch)
	_show_newest()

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
				on_close_cb.call()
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
			_show_newest()
			sync_chat(last_chat_data)
		)
		tab_btns[cid] = tb
		hr.add_child(tb)

	for def in [["channels", "频道设置", "chat.channels_btn"], ["history", "历史", "chat.history_btn"]]:
		var which: String = def[0]
		var pb := UIKit.btn(def[1], def[2], "default", 13, 38.0)
		pb.pressed.connect(func() -> void:
			extras.toggle(which)
			_sync_extras()
		)
		hr.add_child(pb)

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
	extras_box = VBoxContainer.new()
	extras_box.add_theme_constant_override("separation", 6)
	body.add_child(extras_box)
	var scroll := ScrollContainer.new()
	scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(scroll)
	lines_scroll = scroll
	scroll.get_v_scroll_bar().value_changed.connect(func(_v: float) -> void:
		if not settling:
			at_newest = _at_newest()
	)
	scroll.resized.connect(func() -> void:
		if at_newest and is_visible_in_tree():
			follow_newest = true
			_settle_scroll()
	)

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

	notice_lbl = UIKit.wrap_label("", 13, UIKit.COL_DANGER, "chat.notice")
	notice_lbl.visible = false
	body.add_child(notice_lbl)

	var in_row := HBoxContainer.new()
	in_row.add_theme_constant_override("separation", 8)
	body.add_child(in_row)

	ch_cycle_btn = UIKit.btn("频道:世界", "chat.send_ch", "active", 14, 46.0)
	ch_cycle_btn.pressed.connect(func() -> void:
		send_ch = (send_ch + 1) % 6
		_sync_controls()
		_sync_extras()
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
	input_edit.text_submitted.connect(func(_v: String) -> void: _after_send())
	in_row.add_child(input_edit)

	var send_b := UIKit.btn("发送", "chat.send", "gold", 15, 46.0)
	send_b.custom_minimum_size = Vector2(88, 46)
	send_b.pressed.connect(func() -> void: _send_msg())
	send_b.pressed.connect(_after_send)
	in_row.add_child(send_b)
	_sync_controls()

func _rebuild_lines(lines: Array) -> void:
	if lines_box == null or not is_instance_valid(lines_box):
		return
	# A rebuild before the last one is laid out keeps that one's target: the
	# scroll bar does not know the new lines yet.
	if not settling:
		keep_offset = lines_scroll.scroll_vertical
		follow_newest = follow_newest or _at_newest()
	settling = true
	UIKit.clear_children(lines_box)
	var visible_count := 0
	var last_row: Button = null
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
		var txt := UIKit.s(line, "label")
		var row_b := UIKit.btn(txt, "", "default", 13, 38.0)
		row_b.alignment = HORIZONTAL_ALIGNMENT_LEFT
		# A button keeps a finger's drag to itself; the list must get it to scroll.
		row_b.mouse_filter = Control.MOUSE_FILTER_PASS
		row_b.add_theme_color_override("font_color", Color.from_string(UIKit.s(line, "color"), UIKit.COL_TEXT))
		if UIKit.b(line, "menu"):
			row_b.pressed.connect(func() -> void: UIKit.act("chat_menu", from_s))
		lines_box.add_child(row_b)
		last_row = row_b

	if visible_count == 0:
		var off := filter_ch >= 0 and filter_ch < last_enabled.size() and not bool(last_enabled[filter_ch])
		lines_box.add_child(UIKit.label("这个频道关着，点「频道设置」打开" if off else "当前频道暂无消息", 12, UIKit.COL_MUTED, "chat.empty"))
	else:
		UIKit.tag_hud(last_row, "chat.newest")
	_settle_scroll()

func _at_newest() -> bool:
	var bar := lines_scroll.get_v_scroll_bar()
	return bar.value >= bar.max_value - bar.page - 8.0

## The container sorts its new children at the end of the frame, so the range
## is right only after that.
func _settle_scroll() -> void:
	if awaiting_layout:
		return
	if not is_inside_tree():
		settling = false
		return
	awaiting_layout = true
	settling = true
	await get_tree().process_frame
	await get_tree().process_frame
	awaiting_layout = false
	settling = false
	if lines_scroll == null or not is_instance_valid(lines_scroll):
		return
	lines_scroll.scroll_vertical = int(lines_scroll.get_v_scroll_bar().max_value) if follow_newest else keep_offset
	follow_newest = false
	at_newest = _at_newest()
	UIKit.mark_dirty()
