class_name RegisterCard
extends RefCounted

## The registration form of the login page, in the place of the login fields.
## The rules and the texts are the desktop's (`session/register.rs`).

const ROWS := [
	["account", "账号", "3–30 位字母/数字/_"],
	["qq", "联系 QQ", "必填：5–12 位纯数字"],
	["password", "密码", "6–30 位登录密码"],
	["password_again", "确认密码", "再次输入密码"],
]

var note_lbl: Label = null

static func form_of(session: Dictionary) -> Dictionary:
	return UIKit.dict(session, "register")

static func is_open(session: Dictionary) -> bool:
	return UIKit.b(form_of(session), "open", false)

## Fills `cv` with the boxes and keys.
func build(cv: VBoxContainer, session: Dictionary) -> void:
	var form := form_of(session)
	var sending := UIKit.b(form, "sending", false)
	for at in ROWS.size():
		var row: Array = ROWS[at]
		var id := str(row[0])
		if id == "qq" and not UIKit.b(form, "needsQq", true):
			continue
		var line := HBoxContainer.new()
		line.add_theme_constant_override("separation", 8)
		var name_lbl := UIKit.label(str(row[1]), 14, UIKit.COL_MUTED)
		name_lbl.custom_minimum_size = Vector2(64, 0)
		line.add_child(name_lbl)
		var box := UIKit.line_edit(UIKit.s(form, id, ""), str(row[2]), "register.%s" % id, id.begins_with("password"), 44.0)
		box.editable = not sending
		box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		if id == "qq":
			box.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_NUMBER
		box.text_changed.connect(func(v: String) -> void: UIKit.act("session_register_edit", v, at))
		line.add_child(box)
		cv.add_child(line)

	note_lbl = UIKit.wrap_label("", 13, UIKit.COL_MUTED, "register.note")
	cv.add_child(note_lbl)
	refresh(session)

	var keys := HBoxContainer.new()
	keys.add_theme_constant_override("separation", 8)
	var send := UIKit.btn("注册中…" if sending else "立即注册", "register.submit", "gold", 16, 50.0)
	send.disabled = sending
	send.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	send.pressed.connect(func() -> void: UIKit.act("session_register_submit"))
	keys.add_child(send)
	var back := UIKit.btn("返回登录", "register.back", "default", 14, 50.0)
	back.disabled = sending
	back.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	back.pressed.connect(func() -> void: UIKit.act("session_register_close"))
	keys.add_child(back)
	cv.add_child(keys)

func refresh(session: Dictionary) -> void:
	if note_lbl == null or not is_instance_valid(note_lbl):
		return
	var form := form_of(session)
	var note := UIKit.s(form, "note", "")
	if note == "":
		note = "注册账号需填写 QQ 号（仅用于找回与核验）" if UIKit.b(form, "needsQq", true) else "单机版账号只保存在这台手机上"
		note_lbl.add_theme_color_override("font_color", UIKit.COL_MUTED)
	else:
		note_lbl.add_theme_color_override("font_color", UIKit.COL_JADE if UIKit.b(form, "good", false) else Color(1.0, 0.58, 0.58))
	note_lbl.text = note
