class_name SettingsExtras
extends RefCounted
## Rows of 系统设置 beside the option grid: 界面缩放, 五行说明, 复制日志, 教程.

const WUXING := "assets/ui/items/help-wuxing_f000.png"

static func scale_row(st: Dictionary) -> Control:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	row.add_child(UIKit.label("界面大小（缩小后按键也变小）", 12, UIKit.COL_GOLD))
	for pct_v in UIKit.arr(st, "uiScales"):
		var pct := int(pct_v)
		var on := UIKit.i(st, "uiScale", 100) == pct
		var b := UIKit.btn("%d%%" % pct, "settings.ui_scale.%d" % pct, "gold" if on else "default", 12, 38.0)
		b.pressed.connect(func() -> void: UIKit.act("set_ui_scale", "", pct))
		row.add_child(b)
	return row

## The two keys under the character's name; `host` carries the help page.
static func tools(host: Control) -> Control:
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 8)
	var help := UIKit.btn("五行说明", "settings.help.wuxing", "default", 14, 44.0)
	help.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	help.pressed.connect(func() -> void: _open_wuxing(host))
	row.add_child(help)
	var copy := copy_log_key("settings.copy_log", 44.0)
	copy.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	row.add_child(copy)
	return row

static func feedback_key(open_sheet: Callable) -> Button:
	var b := UIKit.btn("问题反馈", "settings.feedback", "gold", 14, 44.0)
	b.pressed.connect(func() -> void: open_sheet.call("feedback"))
	return b

static func guide_key(open_sheet: Callable) -> Button:
	var b := UIKit.btn("教程", "settings.guide", "default", 14, 44.0)
	b.pressed.connect(func() -> void: open_sheet.call("guide"))
	return b

static func copy_log_key(hud_id: String, h: float) -> Button:
	var b := UIKit.btn("复制日志", hud_id, "default", 14, h)
	b.pressed.connect(func() -> void:
		ClientLog.copy_to_clipboard()
		b.text = "已复制，去粘贴"
		UIKit.mark_dirty()
	)
	return b

## The desktop's 五行说明 page, the same picture from the game's files.
static func _open_wuxing(host: Control) -> void:
	var shade := ColorRect.new()
	shade.color = Color(0, 0, 0, 0.82)
	shade.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	shade.mouse_filter = Control.MOUSE_FILTER_STOP
	UIKit.tag_hud(shade, "help.wuxing")
	host.add_child(shade)
	var close := func() -> void:
		shade.queue_free()
		UIKit.mark_dirty()
	shade.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.pressed and ev.button_index == MOUSE_BUTTON_LEFT:
			shade.accept_event()
			close.call()
	)
	var page := TextureRect.new()
	page.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	page.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	page.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	page.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR
	page.mouse_filter = Control.MOUSE_FILTER_IGNORE
	shade.add_child(page)
	var missing := UIKit.label("正在读取…", 14, UIKit.COL_TEXT, "help.wuxing.state")
	missing.position = Vector2(24, 20)
	shade.add_child(missing)
	UIKit.load_texture(page, WUXING, func(tex: Texture2D) -> void:
		if is_instance_valid(missing):
			missing.text = "" if tex != null else "这一页读不出来"
	)
	var x := UIKit.btn("✕ 关闭", "help.wuxing.close", "danger", 14, 44.0)
	x.set_anchors_and_offsets_preset(Control.PRESET_TOP_RIGHT)
	x.offset_left = -104.0
	x.offset_right = -16.0
	x.offset_top = 12.0
	x.offset_bottom = 56.0
	x.pressed.connect(close)
	shade.add_child(x)
	UIKit.mark_dirty()
