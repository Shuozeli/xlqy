class_name FeedbackPage
extends RefCounted
## 问题反馈 (docs/feedback.md): a text for the operator, from 系统设置. The page
## stays while the player types; an answer only changes its lines.

const MAX_CHARS := 500

var _edit: TextEdit = null
var _count: Label = null
var _notice: Label = null
var _send: Button = null

func build(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var state := UIKit.dict(snap, "feedback")
	var sh := UIKit.make_sheet("sheet.feedback", "问题反馈", [], "", Callable(), on_close)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]
	body.add_child(UIKit.wrap_label("请写下你在做什么、看到了什么。角色名、等级、所在位置和下面这行信息会一起发送，请不要写密码。", 12, UIKit.COL_MUTED))

	_edit = TextEdit.new()
	_edit.text = UIKit.s(state, "draft")
	_edit.placeholder_text = "在这里写…"
	_edit.wrap_mode = TextEdit.LINE_WRAPPING_BOUNDARY
	_edit.custom_minimum_size = Vector2(80, 110)
	_edit.size_flags_vertical = Control.SIZE_EXPAND_FILL
	_edit.add_theme_font_size_override("font_size", UIKit.fs(14))
	_edit.add_theme_color_override("font_color", UIKit.COL_TEXT)
	_edit.add_theme_color_override("font_placeholder_color", UIKit.COL_MUTED)
	_edit.add_theme_stylebox_override("normal", UIKit.style_box(Color(0.05, 0.07, 0.10, 0.96), UIKit.COL_GOLD_DIM, 7, 1, 9, 5))
	_edit.add_theme_stylebox_override("focus", UIKit.style_box(Color(0.07, 0.10, 0.14, 0.98), UIKit.COL_GOLD, 7, 1, 9, 5))
	UIKit.tag_hud(_edit, "feedback.text")
	_edit.text_changed.connect(_on_text)
	body.add_child(_edit)

	var facts := _facts(UIKit.s(state, "release"))
	body.add_child(UIKit.wrap_label(facts, 11, UIKit.COL_MUTED))

	var row := PageKit.row(10)
	body.add_child(row)
	_count = UIKit.label("", 12, UIKit.COL_MUTED)
	row.add_child(_count)
	_notice = UIKit.label("", 13, UIKit.COL_GOLD, "feedback.notice")
	_notice.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(_notice)
	_send = UIKit.btn("发送", "feedback.send", "gold", 15, 46.0)
	_send.custom_minimum_size.x = 140.0
	_send.pressed.connect(func() -> void:
		if is_instance_valid(_edit):
			_edit.release_focus()
		UIKit.act("feedback_send", facts)
	)
	row.add_child(_send)
	_show(state)

## Returns whether the open page shows `snap` without being built again.
func sync_live(snap: Dictionary) -> bool:
	if not is_instance_valid(_edit) or not _edit.is_inside_tree():
		return false
	var state := UIKit.dict(snap, "feedback")
	# The text goes away only when the server has it.
	if UIKit.b(state, "stored") and _edit.text != "":
		_edit.text = ""
	_show(state)
	UIKit.mark_dirty()
	return true

func _show(state: Dictionary) -> void:
	var sending := UIKit.b(state, "sending")
	_count.text = "%d/%d" % [_edit.text.length(), MAX_CHARS]
	_notice.text = UIKit.s(state, "notice")
	_edit.editable = not sending
	_send.text = "正在发送…" if sending else "发送"
	_send.disabled = not UIKit.b(state, "canSend")

func _on_text() -> void:
	if _edit.text.length() > MAX_CHARS:
		var line := _edit.get_caret_line()
		var column := _edit.get_caret_column()
		_edit.text = _edit.text.left(MAX_CHARS)
		_edit.set_caret_line(mini(line, _edit.get_line_count() - 1))
		_edit.set_caret_column(column)
	UIKit.act("feedback_edit", _edit.text)

## What is sent along, one line, shown as it is.
static func _facts(release: String) -> String:
	var size := DisplayServer.window_get_size()
	return "android %s · Android %s · %s · %s · %d fps · %dx%d" % [
		release,
		OS.get_version(),
		OS.get_model_name(),
		RenderingServer.get_video_adapter_name(),
		roundi(Engine.get_frames_per_second()),
		size.x,
		size.y,
	]
