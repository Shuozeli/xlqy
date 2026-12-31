class_name ChatExtras
extends RefCounted

## What stands above the chat lines when asked for: the menu of a name, the
## question before 清屏, the channel switches and colours, earlier messages.

const SWITCHES := ["世界", "本图", "附近", "队伍", "帮派", "私聊", "系统"]
const COLORED := 6

## "" | "channels" | "history"
var panel: String = ""
var _sig: String = ""

## `pick_text` fills the input, `pick_target` aims 私聊 at a name.
func sync(host: Control, chat: Dictionary, send_ch: int, pick_text: Callable, pick_target: Callable) -> void:
	var controls := UIKit.dict(chat, "controls")
	var kinds := UIKit.dict(chat, "kinds")
	var sig := "%s|%d|%d|%d|%s|%d" % [panel, send_ch, controls.hash(), kinds.hash(), UIKit.b(chat, "loot"), UIKit.i(chat, "textSize")]
	if sig == _sig and host.get_child_count() > 0:
		return
	_sig = sig
	UIKit.clear_children(host)
	if UIKit.has_dict(controls, "menu"):
		_build_menu(host, UIKit.dict(controls, "menu"), pick_target)
	if UIKit.b(controls, "askClear"):
		_build_clear(host)
	match panel:
		"channels":
			_build_channels(host, chat, controls, send_ch)
		"history":
			_build_history(host, controls, pick_text, pick_target)

func toggle(which: String) -> void:
	panel = "" if panel == which else which

## Leaving the page answers what is still open with 取消.
func close(chat: Dictionary) -> void:
	panel = ""
	var controls := UIKit.dict(chat, "controls")
	if UIKit.has_dict(controls, "menu"):
		UIKit.act("chat_menu_close")
	if UIKit.b(controls, "askClear"):
		UIKit.act("chat_clear_decide", "", 0)

static func _card(host: Control, hud_id: String) -> VBoxContainer:
	var card := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_GOLD, 8, 10, 6, hud_id)
	host.add_child(card)
	var col := VBoxContainer.new()
	col.add_theme_constant_override("separation", 6)
	card.add_child(col)
	return col

func _build_menu(host: Control, menu: Dictionary, pick_target: Callable) -> void:
	var pname := UIKit.s(menu, "name")
	var row := PageKit.row()
	_card(host, "chat.menu").add_child(row)
	var lbl := UIKit.label(pname, 14, UIKit.COL_GOLD, "chat.menu.name")
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(lbl)
	var labels := UIKit.arr(menu, "actions")
	for k in range(labels.size()):
		var b := UIKit.btn(str(labels[k]), "chat.menu.%d" % k, "jade" if k == 0 else "default", 13, PageKit.ROW_H)
		b.pressed.connect(func() -> void:
			UIKit.act("chat_menu_act", "", k)
			if k == 0:
				pick_target.call(pname)
		)
		row.add_child(b)
	var close_b := UIKit.btn("关闭", "chat.menu.close", "subtle", 13, PageKit.ROW_H)
	close_b.pressed.connect(func() -> void: UIKit.act("chat_menu_close"))
	row.add_child(close_b)

func _build_clear(host: Control) -> void:
	var row := PageKit.row()
	_card(host, "chat.clear_ask").add_child(row)
	var lbl := UIKit.label("确定要清空吗？这台手机上保存的七天聊天记录也会清掉。", 13, UIKit.COL_TEXT)
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(lbl)
	var no := UIKit.btn("取消", "chat.clear_no", "default", 13, PageKit.ROW_H)
	no.pressed.connect(func() -> void: UIKit.act("chat_clear_decide", "", 0))
	row.add_child(no)
	var yes := UIKit.btn("清屏", "chat.clear_yes", "danger", 13, PageKit.ROW_H)
	yes.pressed.connect(func() -> void: UIKit.act("chat_clear_decide", "", 1))
	row.add_child(yes)

func _build_channels(host: Control, chat: Dictionary, controls: Dictionary, send_ch: int) -> void:
	var col := _card(host, "chat.channels")
	var sw := PageKit.row()
	col.add_child(sw)
	sw.add_child(UIKit.label("综合里显示", 12, UIKit.COL_MUTED))
	var enabled := UIKit.arr(controls, "enabled")
	for k in range(mini(SWITCHES.size(), enabled.size())):
		var on := bool(enabled[k])
		var b := UIKit.btn("%s %s" % [SWITCHES[k], "开" if on else "关"], "chat.switch.%d" % k, "active" if on else "subtle", 12, PageKit.ROW_H)
		b.pressed.connect(func() -> void: UIKit.act("chat_filter", "", k))
		sw.add_child(b)
	var loot := UIKit.b(chat, "loot")
	var lb := UIKit.btn("掉落 %s" % ("开" if loot else "关"), "chat.switch.7", "active" if loot else "subtle", 12, PageKit.ROW_H)
	lb.pressed.connect(func() -> void: UIKit.act("chat_loot"))
	sw.add_child(lb)
	var size_b := UIKit.btn("字号 %d" % UIKit.i(chat, "textSize", 12), "chat.text_size", "default", 12, PageKit.ROW_H)
	size_b.pressed.connect(func() -> void: UIKit.act("chat_text_size"))
	sw.add_child(size_b)
	_build_box_kinds(col, UIKit.dict(chat, "kinds"))
	if send_ch < 0 or send_ch >= COLORED:
		return
	col.add_child(UIKit.label("「%s」频道的颜色（先在下面换发言频道，可以改别的频道）" % SWITCHES[send_ch], 12, UIKit.COL_MUTED))
	var colors := UIKit.arr(controls, "colors")
	var current := int(colors[send_ch]) if send_ch < colors.size() else -1
	var palette := UIKit.arr(chat, "palette")
	var grid := GridContainer.new()
	grid.columns = 14
	grid.add_theme_constant_override("h_separation", 6)
	grid.add_theme_constant_override("v_separation", 6)
	col.add_child(grid)
	for k in range(palette.size()):
		var color := Color.from_string(str(palette[k]), Color.WHITE)
		var b := UIKit.btn("✓" if k == current else "", "chat.color.%d" % k, "default", 13, 38.0)
		b.custom_minimum_size = Vector2(60, 38)
		UIKit.apply_btn_style(b, color, UIKit.COL_GOLD if k == current else color.darkened(0.4), Color.BLACK if color.get_luminance() > 0.4 else Color.WHITE, 8, 4, 4)
		b.pressed.connect(func() -> void: UIKit.act("chat_color", "", send_ch, k))
		grid.add_child(b)

## Which system lines stand on the screen above the chat key. The 系统 tab
## keeps all of them.
static func _build_box_kinds(col: Control, kinds: Dictionary) -> void:
	var row := PageKit.row()
	col.add_child(row)
	row.add_child(UIKit.label("屏幕上的系统消息", 12, UIKit.COL_MUTED))
	var preset := UIKit.i(kinds, "preset", -1)
	var presets := UIKit.arr(kinds, "presets")
	var all_lbl := str(presets[0]) if presets.size() > 0 else "全部"
	var short_lbl := str(presets[1]) if presets.size() > 1 else "精简"
	var imp_lbl := str(presets[2]) if presets.size() > 2 else "仅重要"
	var all_b := UIKit.btn(all_lbl, "chat.box.preset.0", "active" if preset == 0 else "subtle", 12, PageKit.ROW_H)
	all_b.pressed.connect(func() -> void: UIKit.act("chat_box_preset", "", 0))
	row.add_child(all_b)
	var short := UIKit.b(kinds, "short")
	var short_b := UIKit.btn("%s %s" % [short_lbl, "开" if short else "关"], "chat.box.short", "active" if short else "subtle", 12, PageKit.ROW_H)
	short_b.pressed.connect(func() -> void: UIKit.act("chat_box_short"))
	row.add_child(short_b)
	var imp_b := UIKit.btn(imp_lbl, "chat.box.preset.2", "active" if preset == 2 else "subtle", 12, PageKit.ROW_H)
	imp_b.pressed.connect(func() -> void: UIKit.act("chat_box_preset", "", 2))
	row.add_child(imp_b)
	var list := UIKit.arr(kinds, "box")
	for k in range(list.size()):
		var on := bool(list[k][1])
		var b := UIKit.btn("%s %s" % [str(list[k][0]), "开" if on else "关"], "chat.box.kind.%d" % k, "active" if on else "subtle", 12, PageKit.ROW_H)
		b.pressed.connect(func() -> void: UIKit.act("chat_box_kind", "", k))
		row.add_child(b)
	var clear_b := UIKit.btn("清空", "chat.box.clear", "default", 12, PageKit.ROW_H)
	clear_b.pressed.connect(func() -> void: UIKit.act("chat_box_clear"))
	row.add_child(clear_b)

func _build_history(host: Control, controls: Dictionary, pick_text: Callable, pick_target: Callable) -> void:
	var col := _card(host, "chat.history")
	var sent := UIKit.arr(controls, "sent")
	var targets := UIKit.arr(controls, "targets")
	if sent.is_empty() and targets.is_empty():
		col.add_child(UIKit.label("还没有说过话", 12, UIKit.COL_MUTED))
		return
	_picks(col, "说过的话", sent, "chat.history.sent", pick_text)
	_picks(col, "私聊过的人", targets, "chat.history.target", pick_target)

static func _picks(col: Control, title: String, texts: Array, hud_id: String, pick: Callable) -> void:
	if texts.is_empty():
		return
	col.add_child(UIKit.label(title, 12, UIKit.COL_MUTED))
	var flow := HFlowContainer.new()
	flow.add_theme_constant_override("h_separation", 6)
	flow.add_theme_constant_override("v_separation", 6)
	col.add_child(flow)
	for k in range(texts.size()):
		var text := str(texts[k])
		var b := UIKit.btn(PageKit.cut(text, 24), "%s.%d" % [hud_id, k], "default", 12, 38.0)
		b.pressed.connect(func() -> void: pick.call(text))
		flow.add_child(b)
