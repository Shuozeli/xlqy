class_name ChatDrawer
extends Control

## The tabs by the numbers the snapshot uses: a channel's own number, -1 for
## the overview, then 系统 and 掉落.
const TABS := [
	{"id": -1, "label": "综合"},
	{"id": 0, "label": "世界"},
	{"id": 1, "label": "本图"},
	{"id": 2, "label": "附近"},
	{"id": 3, "label": "队伍"},
	{"id": 4, "label": "帮派"},
	{"id": 5, "label": "私聊"},
	{"id": 6, "label": "系统"},
	{"id": 7, "label": "掉落"},
]
const PRIVATE := 5
const SYSTEM := 6
const SEND_CHANNELS := 6
const MENTION_BACK := Color("8c1814")
const PHRASE_TEXTS := ["组队刷怪啦！", "求大侠带过任务", "收强化宝石", "杭州城集合"]

var on_close_cb: Callable
var tab: int = -1
var single_line := true
var send_ch: int = 0
var target_name: String = ""
var draft_text: String = ""
var mention_row: HFlowContainer = null
var last_lines_sig: String = ""
var last_chat_data: Dictionary = {}
## What the game said last. A tap changes the page at once; the game's answer
## counts again as soon as it differs from the one before.
var told := {}

var built_chrome: bool = false
var tab_btns: Dictionary = {}
var talks_scroll: ScrollContainer = null
var talks_row: HBoxContainer = null
var talks_sig: String = ""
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
var search_edit: LineEdit = null
var people_btn: Button = null
## Goes back to the newest line; it says so when one came in meanwhile.
var newest_btn: Button = null
var newest_known: int = 0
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
	send_ch = clampi(ch_id, 0, SEND_CHANNELS - 1)
	UIKit.act("chat_channel", "", send_ch)
	_sync_controls()

func open_tab(id: int) -> void:
	tab = id
	if id >= 0 and id < SEND_CHANNELS:
		send_ch = id
	UIKit.act("chat_tab", "", id)
	_show_newest()
	_sync_controls()

## 私聊 with one person: the lines with him, and the next line goes to him.
func whisper(pname: String) -> void:
	tab = PRIVATE
	send_ch = PRIVATE
	target_name = pname
	UIKit.act("chat_partner", pname)
	_show_newest()
	_sync_controls()

## Whether the game says something new about `key`.
func _news(chat: Dictionary, key: String) -> bool:
	var value: Variant = chat.get(key)
	var changed: bool = not told.has(key) or told[key] != value
	told[key] = value
	return changed

func sync_chat(chat: Dictionary) -> void:
	_ensure_chrome()
	last_chat_data = chat
	if _news(chat, "tab"):
		tab = UIKit.i(chat, "tab", -1)
	if _news(chat, "channelId"):
		send_ch = clampi(UIKit.i(chat, "channelId"), 0, SEND_CHANNELS - 1)
	if _news(chat, "target"):
		target_name = UIKit.s(chat, "target")
	_sync_controls()
	_sync_sent(UIKit.dict(chat, "controls"))
	# A place, a phrase or something to show was put into the line.
	if _news(chat, "inserted") and UIKit.i(chat, "inserted") > 0:
		_put_draft(UIKit.s(chat, "draft"))
	_sync_extras()
	_sync_talks(chat)
	if _news(chat, "mentions"):
		_show_mentions(UIKit.arr(chat, "mentions"))

	if _news(chat, "search") and not search_edit.has_focus():
		search_edit.text = UIKit.s(chat, "search")

	var lines := UIKit.arr(chat, "lines")
	var people: Variant = chat.get("people")
	var sig := "%d|%d|%d|%s|%d" % [tab, lines.hash(), hash(people), UIKit.b(chat, "older"), UIKit.i(chat, "textSize")]
	if sig == last_lines_sig:
		return
	last_lines_sig = sig
	if people is Array:
		_rebuild_people(people)
	else:
		_note_newest(lines)
		_rebuild_lines(lines)

## The names to choose from while "@…" is being written.
func _show_mentions(names: Array) -> void:
	UIKit.clear_children(mention_row)
	mention_row.visible = not names.is_empty()
	for k in range(names.size()):
		var who := str(names[k])
		var key := UIKit.btn("@" + who, "chat.mention.%d" % k, "jade", 13, 38.0)
		key.pressed.connect(func() -> void: UIKit.act("chat_mention", who))
		mention_row.add_child(key)

func _put_draft(text: String) -> void:
	draft_text = text
	if input_edit != null and is_instance_valid(input_edit):
		input_edit.text = text
		input_edit.caret_column = text.length()
		UIKit.mark_dirty()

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
	if ch_cycle_btn != null and is_instance_valid(ch_cycle_btn):
		ch_cycle_btn.text = "频道:%s" % TABS[send_ch + 1]["label"]
	if target_edit != null and is_instance_valid(target_edit):
		var want_vis := (send_ch == PRIVATE)
		if target_edit.visible != want_vis:
			target_edit.visible = want_vis
			UIKit.mark_dirty()
		if want_vis and not target_edit.has_focus() and target_edit.text != target_name:
			target_edit.text = target_name
	var unread := UIKit.i(last_chat_data, "unread")
	for cid in tab_btns.keys():
		var tb: Button = tab_btns[cid]
		if not is_instance_valid(tb):
			continue
		if int(cid) == PRIVATE:
			tb.text = "私聊 %d" % mini(unread, 99) if unread > 0 else "私聊"
		_style_tab(tb, tab == int(cid) and not _shows_people())
	if is_instance_valid(people_btn):
		_style_tab(people_btn, _shows_people())

func _shows_people() -> bool:
	return last_chat_data.get("people") is Array

static func _style_tab(key: Button, open: bool) -> void:
	if open:
		UIKit.apply_btn_style(key, Color(0.38, 0.29, 0.13, 0.98), UIKit.COL_GOLD, UIKit.COL_GOLD)
	else:
		UIKit.apply_btn_style(key, Color(0.15, 0.20, 0.27, 0.96), Color(0.925, 0.776, 0.455, 0.48), UIKit.COL_TEXT)

## On the 私聊 tab: everybody the player has private lines with. On the 系统
## tab: the kinds of line it can be narrowed to.
func _sync_talks(chat: Dictionary) -> void:
	if talks_scroll == null or not is_instance_valid(talks_scroll):
		return
	var talks := UIKit.arr(chat, "talks")
	var system := tab == SYSTEM and not _shows_people()
	talks_scroll.visible = system or tab == PRIVATE and not talks.is_empty() and not _shows_people()
	var open := UIKit.s(chat, "partner")
	var kinds := UIKit.dict(chat, "kinds")
	var sig := "%s|%s|%d|%d" % [system, open, talks.hash(), kinds.hash()]
	if sig == talks_sig:
		return
	talks_sig = sig
	UIKit.clear_children(talks_row)
	if system:
		_fill_kinds(UIKit.i(kinds, "only", -1), UIKit.arr(kinds, "tab"))
		return
	var all := UIKit.btn("全部", "chat.partner.all", "active" if open == "" else "default", 13, 38.0)
	all.pressed.connect(func() -> void: UIKit.act("chat_partner", ""))
	talks_row.add_child(all)
	for k in range(talks.size()):
		var talk: Array = talks[k]
		var pname := str(talk[0])
		var unread := int(talk[1])
		var text := "%s %d" % [pname, mini(unread, 99)] if unread > 0 else pname
		var b := UIKit.btn(text, "chat.partner.%d" % k, "active" if open == pname else "default", 13, 38.0)
		b.mouse_filter = Control.MOUSE_FILTER_PASS
		b.pressed.connect(func() -> void: whisper(pname))
		talks_row.add_child(b)
	UIKit.mark_dirty()

func _fill_kinds(only: int, kinds: Array) -> void:
	for k in range(-1, kinds.size()):
		var text: String = "全部" if k < 0 else str(kinds[k])
		var key := UIKit.btn(text, "chat.kind.%d" % k, "active" if only == k else "default", 13, 38.0)
		key.mouse_filter = Control.MOUSE_FILTER_PASS
		key.pressed.connect(func() -> void: UIKit.act("chat_kind", "", k))
		talks_row.add_child(key)
	UIKit.mark_dirty()

func _sync_extras() -> void:
	if extras_box == null or not is_instance_valid(extras_box):
		return
	extras.sync(extras_box, last_chat_data, send_ch, func(text: String) -> void:
		UIKit.act("chat_draft", text)
		_put_draft(text)
	, whisper)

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

func _send_msg() -> void:
	if input_edit != null and is_instance_valid(input_edit):
		draft_text = input_edit.text
	if target_edit != null and is_instance_valid(target_edit) and target_edit.visible:
		target_name = target_edit.text
	var msg := draft_text.strip_edges()
	if msg == "":
		return
	if send_ch == PRIVATE and target_name.strip_edges() != "":
		UIKit.act("chat_target", target_name.strip_edges())
	# A second tap before the answer would come back as 发言间隔时间太短.
	var now := Time.get_ticks_msec()
	if now - sent_at_ms < 400:
		return
	sent_at_ms = now
	waiting_text = msg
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
	for def in TABS:
		var cid: int = def["id"]
		var tb := UIKit.btn(def["label"], "chat.tab.%d" % cid, "active" if tab == cid else "default", 13, 38.0)
		tb.pressed.connect(func() -> void: open_tab(cid))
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

	people_btn = UIKit.btn("附近的人", "chat.people", "default", 13, 38.0)
	people_btn.pressed.connect(func() -> void: UIKit.act("chat_people"))
	hr.add_child(people_btn)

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
	talks_scroll = ScrollContainer.new()
	talks_scroll.vertical_scroll_mode = ScrollContainer.SCROLL_MODE_DISABLED
	talks_scroll.visible = false
	PageKit.enable_touch_drag(talks_scroll)
	talks_row = HBoxContainer.new()
	talks_row.add_theme_constant_override("separation", 6)
	talks_scroll.add_child(talks_row)
	body.add_child(talks_scroll)
	var lines_parts := PageKit.list("", 6)
	var scroll: ScrollContainer = lines_parts[0]
	scroll.horizontal_scroll_mode = ScrollContainer.SCROLL_MODE_AUTO
	var stack := MarginContainer.new()
	stack.size_flags_vertical = Control.SIZE_EXPAND_FILL
	stack.add_child(scroll)
	newest_btn = UIKit.btn("回到最新", "chat.to_newest", "gold", 13, 38.0)
	newest_btn.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	newest_btn.size_flags_vertical = Control.SIZE_SHRINK_END
	newest_btn.visible = false
	newest_btn.pressed.connect(func() -> void:
		follow_newest = true
		_settle_scroll()
	)
	stack.add_child(newest_btn)
	body.add_child(stack)
	lines_scroll = scroll
	scroll.get_v_scroll_bar().value_changed.connect(func(_v: float) -> void:
		if not settling:
			at_newest = _at_newest()
			_sync_newest(false)
	)
	scroll.resized.connect(func() -> void:
		if at_newest and is_visible_in_tree():
			follow_newest = true
			_settle_scroll()
	)
	# A line can still grow after it was laid out (its text wraps, its keys come
	# in): the list stays at the end.
	scroll.get_v_scroll_bar().changed.connect(func() -> void:
		if at_newest and not settling and not _at_newest():
			follow_newest = true
			_settle_scroll()
	)

	lines_box = lines_parts[1]

	var qp_row := HBoxContainer.new()
	qp_row.add_theme_constant_override("separation", 8)
	body.add_child(qp_row)
	# They go into the line, which is then sent like any other.
	var here := UIKit.btn("我的坐标", "chat.my_place", "default", 13, 38.0)
	here.pressed.connect(func() -> void: UIKit.act("chat_my_place"))
	qp_row.add_child(here)
	for k in range(PHRASE_TEXTS.size()):
		var pb := UIKit.btn(PHRASE_TEXTS[k], "chat.phrase.%d" % k, "default", 13, 38.0)
		pb.pressed.connect(func() -> void: UIKit.act("chat_insert", PHRASE_TEXTS[k]))
		qp_row.add_child(pb)

	search_edit = UIKit.line_edit("", "搜索", "chat.search", false, 38.0)
	search_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	search_edit.clear_button_enabled = true
	search_edit.text_changed.connect(func(v: String) -> void:
		UIKit.act("chat_search", v)
		_show_newest()
	)
	qp_row.add_child(search_edit)

	mention_row = HFlowContainer.new()
	mention_row.add_theme_constant_override("h_separation", 8)
	mention_row.visible = false
	body.add_child(mention_row)

	notice_lbl = UIKit.wrap_label("", 13, UIKit.COL_DANGER, "chat.notice")
	notice_lbl.visible = false
	body.add_child(notice_lbl)

	var in_row := HBoxContainer.new()
	in_row.add_theme_constant_override("separation", 8)
	body.add_child(in_row)

	ch_cycle_btn = UIKit.btn("频道:世界", "chat.send_ch", "active", 14, 46.0)
	ch_cycle_btn.pressed.connect(func() -> void:
		set_send_channel((send_ch + 1) % SEND_CHANNELS)
		_sync_extras()
	)
	in_row.add_child(ch_cycle_btn)

	target_edit = UIKit.line_edit(target_name, "私聊对象", "chat.target", false, 46.0)
	target_edit.custom_minimum_size = Vector2(120, 46)
	target_edit.visible = (send_ch == PRIVATE)
	target_edit.text_changed.connect(func(v: String) -> void: target_name = v)
	in_row.add_child(target_edit)

	input_edit = UIKit.line_edit(draft_text, "输入聊天内容…", "chat.input", false, 46.0)
	input_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	input_edit.text_changed.connect(func(v: String) -> void:
		draft_text = v
		UIKit.act("chat_draft", v)
	)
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
	var last_row: Button = null
	if UIKit.b(last_chat_data, "older"):
		var older := UIKit.btn("看更早的", "chat.older", "subtle", 13, 38.0)
		older.pressed.connect(func() -> void: UIKit.act("chat_older"))
		lines_box.add_child(older)
	var font_px := UIKit.i(last_chat_data, "textSize", 12) + 1
	for l_item in lines:
		if typeof(l_item) != TYPE_DICTIONARY:
			continue
		if l_item.has("day"):
			lines_box.add_child(_day_row(UIKit.s(l_item, "day")))
		else:
			last_row = _add_line(l_item, font_px)
	if last_row == null:
		var searched := UIKit.s(last_chat_data, "search").strip_edges() != ""
		lines_box.add_child(UIKit.label("没有找到" if searched else "这里还没有消息", 12, UIKit.COL_MUTED, "chat.empty"))
	else:
		UIKit.tag_hud(last_row, "chat.newest")
	_settle_scroll()

## Whether a line came in below the ones being read.
func _note_newest(lines: Array) -> void:
	var newest: int = hash(lines.back()) if not lines.is_empty() else 0
	if newest != newest_known:
		newest_known = newest
		_sync_newest(not at_newest)

func _sync_newest(news: bool) -> void:
	if at_newest or _shows_people():
		newest_btn.visible = false
		newest_btn.text = "回到最新"
		return
	newest_btn.visible = true
	if news:
		newest_btn.text = "有新消息"

static func _day_row(day: String) -> Label:
	var lbl := UIKit.label(day, 12, UIKit.COL_MUTED, "chat.day")
	lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	return lbl

## 附近的人: a tap on a name opens its menu.
func _rebuild_people(people: Array) -> void:
	UIKit.clear_children(lines_box)
	newest_btn.visible = false
	if people.is_empty():
		lines_box.add_child(UIKit.label("附近没有人", 12, UIKit.COL_MUTED, "chat.empty"))
	for k in range(people.size()):
		var who: Dictionary = people[k]
		var pname := UIKit.s(who, "name")
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 6)
		var text := "%s  %d级 %s" % [pname, UIKit.i(who, "level"), UIKit.s(who, "prof")]
		var key := UIKit.btn(text, "chat.person.%d" % k, "default", 14, 38.0)
		key.alignment = HORIZONTAL_ALIGNMENT_LEFT
		key.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		key.mouse_filter = Control.MOUSE_FILTER_PASS
		key.pressed.connect(func() -> void: UIKit.act("chat_menu", pname))
		row.add_child(key)
		var talk := UIKit.btn("私聊", "chat.person.%d.talk" % k, "jade", 13, 38.0)
		talk.mouse_filter = Control.MOUSE_FILTER_PASS
		talk.pressed.connect(func() -> void: whisper(pname))
		row.add_child(talk)
		lines_box.add_child(row)
	UIKit.mark_dirty()

## A tap on the line opens the menu of who said it; the keys behind it walk to
## a place in it or open what it shows.
func _add_line(line: Dictionary, font_px: int) -> Button:
	var from_s := UIKit.s(line, "from")
	var row_b := UIKit.btn(UIKit.s(line, "label"), "", "default", font_px, 38.0)
	row_b.alignment = HORIZONTAL_ALIGNMENT_LEFT
	row_b.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	row_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	# A button keeps a finger's drag to itself; the list must get it to scroll.
	row_b.mouse_filter = Control.MOUSE_FILTER_PASS
	row_b.add_theme_color_override("font_color", Color.from_string(UIKit.s(line, "color"), UIKit.COL_TEXT))
	if UIKit.b(line, "mention"):
		# Somebody speaks to me.
		row_b.add_theme_color_override("font_color", Color.WHITE)
		row_b.add_theme_stylebox_override("normal", UIKit.style_box(MENTION_BACK))
	if UIKit.b(line, "menu"):
		row_b.pressed.connect(func() -> void: UIKit.act("chat_menu", from_s))
	var links := UIKit.arr(line, "links")
	if links.is_empty():
		lines_box.add_child(row_b)
		return row_b
	var row := HBoxContainer.new()
	row.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_theme_constant_override("separation", 6)
	row.add_child(row_b)
	for link: Dictionary in links:
		var hint := UIKit.arr(link, "hint")
		var key := UIKit.btn(UIKit.s(link, "text"), "chat.link.item" if hint else "chat.link.place", "jade", 13, 38.0)
		key.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		key.mouse_filter = Control.MOUSE_FILTER_PASS
		key.pressed.connect(func() -> void:
			if hint:
				HintCard.show_card(key, hint)
			else:
				UIKit.act("chat_place", UIKit.s(link, "place"))
				if on_close_cb.is_valid():
					on_close_cb.call()
		)
		row.add_child(key)
	lines_box.add_child(row)
	return row_b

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
	_sync_newest(false)
	# The lines move to the new place at the end of this frame.
	await get_tree().process_frame
	UIKit.mark_dirty()
