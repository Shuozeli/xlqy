class_name SettingsSheet
extends RefCounted

## 系统设置 · 画面与账号 sheet.

static func build(host: Control, snap: Dictionary, open_sheet: Callable, on_close: Callable) -> void:
	var st := UIKit.dict(snap, "settings")
	var zoom_pct := UIKit.i(st, "zoomPct", 100)
	var cur_locale := UIKit.s(st, "locale", "zh")
	var hero := UIKit.dict(snap, "hero")

	var sh := UIKit.make_sheet("sheet.settings", "系统设置 · 画面与账号", [], "", Callable(), on_close)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 14)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)

	var left := PageKit.list("", 8, 580.0)
	split.add_child(left[0])
	var lv: VBoxContainer = left[1]

	lv.add_child(UIKit.label("游戏世界视野缩放（保持严格 1:1 像素不拉伸）", 12, UIKit.COL_GOLD))
	var z_row := HBoxContainer.new()
	z_row.add_theme_constant_override("separation", 6)
	for pct in [50, 60, 70, 80, 90, 100]:
		var cap_p: int = pct
		var zb := UIKit.btn("%d%%" % pct, "settings.zoom.%d" % pct, "gold" if zoom_pct == pct else "default", 12, 38.0)
		zb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		zb.pressed.connect(func() -> void: UIKit.act("set_zoom", "", cap_p))
		z_row.add_child(zb)
	lv.add_child(z_row)

	var fps_row := HBoxContainer.new()
	fps_row.add_theme_constant_override("separation", 8)
	fps_row.add_child(UIKit.label("帧率上限（30 帧更省电）", 12, UIKit.COL_GOLD))
	for fps in [60, 30]:
		var cap_fps: int = fps
		var fb := UIKit.btn("%d 帧" % fps, "settings.fps.%d" % fps, "gold" if UIKit.i(st, "frameCap", 60) == fps else "default", 12, 38.0)
		fb.pressed.connect(func() -> void: UIKit.act("set_frame_cap", "", cap_fps))
		fps_row.add_child(fb)
	lv.add_child(fps_row)

	lv.add_child(SettingsExtras.scale_row(st))

	# 自定义按键布局 (HudLayoutEditor): drag the combat keys; saved on this device.
	lv.add_child(UIKit.label("战斗按键布局（拖动摆放，保存在本机）", 12, UIKit.COL_GOLD))
	var lay_row := HBoxContainer.new()
	lay_row.add_theme_constant_override("separation", 6)
	var lay_edit := UIKit.btn("调整按键位置", "settings.hud_layout.edit", "default", 12, 38.0)
	lay_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lay_edit.pressed.connect(func() -> void:
		on_close.call()
		(Engine.get_main_loop() as SceneTree).call_group("outer_hud", "enter_layout_edit")
	)
	lay_row.add_child(lay_edit)
	var lay_reset := UIKit.btn("恢复默认布局", "settings.hud_layout.reset", "default", 12, 38.0)
	lay_reset.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lay_reset.pressed.connect(func() -> void:
		(Engine.get_main_loop() as SceneTree).call_group("outer_hud", "reset_layout")
	)
	lay_row.add_child(lay_reset)
	lv.add_child(lay_row)

	var loc_row := HBoxContainer.new()
	loc_row.add_theme_constant_override("separation", 8)
	loc_row.add_child(UIKit.label("界面语言 / Language:", 12, UIKit.COL_GOLD))
	var zh_b := UIKit.btn("简体中文", "settings.locale.zh", "gold" if cur_locale == "zh" else "default", 12, 38.0)
	zh_b.pressed.connect(func() -> void: UIKit.act("set_locale", "zh"))
	var en_b := UIKit.btn("English", "settings.locale.en", "gold" if cur_locale == "en" else "default", 12, 38.0)
	en_b.pressed.connect(func() -> void: UIKit.act("set_locale", "en"))
	loc_row.add_child(zh_b)
	loc_row.add_child(en_b)
	lv.add_child(loc_row)

	var opt_grid := GridContainer.new()
	opt_grid.columns = 2
	opt_grid.add_theme_constant_override("h_separation", 8)
	opt_grid.add_theme_constant_override("v_separation", 8)
	opt_grid.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_child(opt_grid)
	var opts := UIKit.arr(st, "options")
	for idx in range(opts.size()):
		var opt: Dictionary = opts[idx]
		var oidx := UIKit.i(opt, "idx", idx)
		var chk := UIKit.b(opt, "checked")
		var ob := UIKit.btn("%s %s" % ["☑" if chk else "☐", UIKit.s(opt, "label")], "settings.opt.%d" % oidx, "active" if chk else "default", 14, 44.0)
		ob.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ob.alignment = HORIZONTAL_ALIGNMENT_LEFT
		ob.pressed.connect(func() -> void: UIKit.act("toggle_opt", "", oidx))
		opt_grid.add_child(ob)
	lv.add_child(UIKit.wrap_label("「发送错误报告」：包含异常自动上报与排查问题时的按需脱敏诊断日志收集，仅发送出错位置、游戏版本、设备型号、安卓版本、内存及脱敏运行记录，严格隐藏账号、密码、角色名、聊天和个人路径；关闭后两者同时停止。", 11, UIKit.COL_MUTED))
	var reset_b := UIKit.btn("恢复默认设置", "settings.reset", "default", 13, 42.0)
	reset_b.pressed.connect(func() -> void: UIKit.act("settings_reset"))
	lv.add_child(reset_b)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 10)
	split.add_child(rv)

	rv.add_child(UIKit.label("当前角色：%s\n所在地图：%s" % [UIKit.s(hero, "name"), UIKit.s(hero, "map")], 13, UIKit.COL_MUTED))
	rv.add_child(SettingsExtras.tools(host))
	rv.add_child(SettingsExtras.feedback_key(open_sheet))
	rv.add_child(SettingsExtras.guide_key(open_sheet))
	var spacer := Control.new()
	spacer.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_child(spacer)

	var quit_b := UIKit.btn("退出游戏", "settings.quit", "default", 15, 48.0)
	quit_b.pressed.connect(func() -> void:
		UIKit.act("logout", "quit")
		on_close.call()
	)
	var rest_b := UIKit.btn("🧘 原地打坐调息", "settings.rest", "jade", 15, 48.0)
	rest_b.pressed.connect(func() -> void:
		UIKit.act("rest")
		on_close.call()
	)
	var out_b := UIKit.btn("返回登录界面", "settings.logout", "danger", 15, 48.0)
	out_b.pressed.connect(func() -> void:
		UIKit.act("logout", "login")
		on_close.call()
	)
	rv.add_child(rest_b)
	rv.add_child(quit_b)
	rv.add_child(out_b)
