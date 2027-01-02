class_name PregameView
extends Control

const SECTS := [
	{
		"prof": 0,
		"prefix": "warrior",
		"name": "释家 · 武士",
		"tag": "近战爆发 · 金刚护体",
		"desc": "外功刚猛，气血雄厚，冲锋陷阵一夫当关。",
	},
	{
		"prof": 1,
		"prefix": "mage",
		"name": "儒家 · 法师",
		"tag": "五行群攻 · 呼风唤雨",
		"desc": "执掌火电冰三系玄法，远程范围毁天灭地。",
	},
	{
		"prof": 2,
		"prefix": "taoist",
		"name": "道家 · 道士",
		"tag": "御剑召唤 · 济世疗伤",
		"desc": "通晓符咒剑术与灵兽召唤，攻守兼备续战无双。",
	},
]

const POETIC_NAMES := [
	"云起沧澜", "剑指天涯", "清风揽月", "醉卧星河", "烟雨江南",
	"凌霄剑客", "墨染青衫", "听雪寻梅", "逍遥书生", "明月松间",
	"青鸾踏雪", "紫霞仙子", "洛水惊鸿", "星河入梦", "素手抚琴",
]

const HERO_FRAME_COUNTS := {
	"warrior-male": [10, 24],
	"warrior-female": [10, 29],
	"mage-male": [16, 19],
	"mage-female": [11, 20],
	"taoist-male": [11, 29],
	"taoist-female": [11, 25],
}

var bridge: Node = null
var bg_rect: TextureRect = null
var hero_tex_rect: TextureRect = null
var current_bg_uri: String = ""
var current_hero_arch: String = ""
var hero_anim_elapsed: float = 0.0
var hero_playing_action: bool = true
var last_sig: String = ""
var register_card := RegisterCard.new()
var show_pwd: bool = false

# Live updatable refs inside current screen so typing never loses focus!
var status_lbl: Label = null
var account_edit: LineEdit = null
var password_edit: LineEdit = null
var create_name_edit: LineEdit = null
var delete_edit: LineEdit = null
var outdated_reason_lbl: Label = null
# Logic updater (docs/mobile-redesign.md §13), polled from the bridge.
var update_view: Dictionary = {}
var update_poll_sec := 0.0
var update_lbl: Label = null
var update_hint: Label = null
var recheck_btn: Button = null
var restart_in_sec := -1.0
var last_session: Dictionary = {}
# 单机版 (docs/mobile-redesign.md §15): progress while the local server starts.
var offline_lbl: Label = null

func _ready() -> void:
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	mouse_filter = Control.MOUSE_FILTER_STOP

func _process(delta: float) -> void:
	if not visible or bridge == null:
		return
	update_poll_sec -= delta
	if update_poll_sec <= 0.0:
		update_poll_sec = 0.25
		_poll_logic_update()
	if restart_in_sec >= 0.0:
		restart_in_sec -= delta
		if restart_in_sec < 0.0:
			# A new process loads the update (the running library cannot unload).
			OS.set_restart_on_exit(true, OS.get_cmdline_args())
			bridge.prepare_quit()
			get_tree().quit()
	if current_bg_uri != "" and bg_rect != null and is_instance_valid(bg_rect) and bg_rect.texture == null:
		var btex: Texture2D = bridge.get_texture(current_bg_uri)
		if btex != null:
			bg_rect.texture = btex
	if current_hero_arch != "" and hero_tex_rect != null and is_instance_valid(hero_tex_rect):
		hero_anim_elapsed += delta
		var counts: Array = HERO_FRAME_COUNTS.get(current_hero_arch, [10, 20])
		var stand_n: int = counts[0]
		var act_n: int = counts[1]
		var act_dur: float = float(act_n) * 0.08
		var uri: String = ""
		if hero_playing_action and hero_anim_elapsed < act_dur:
			var f_idx := clampi(int(hero_anim_elapsed / 0.08), 0, act_n - 1)
			uri = "assets/ui/character-creation/heroes/%s_action_f%03d.png" % [current_hero_arch, f_idx]
		else:
			hero_playing_action = false
			var s_idx := int(hero_anim_elapsed / 0.16) % stand_n
			uri = "assets/ui/character-creation/heroes/%s_standing_f%03d.png" % [current_hero_arch, s_idx]
		var htex: Texture2D = bridge.get_texture(uri)
		if htex == null:
			htex = bridge.get_texture("assets/ui/character-creation/heroes/%s_standing_f000.png" % current_hero_arch)
		if htex != null:
			hero_tex_rect.texture = htex

func _poll_logic_update() -> void:
	var view: Dictionary = bridge.logic_update_view()
	var phase := UIKit.s(view, "phase", "off")
	var changed := view != update_view
	update_view = view
	if changed and not last_session.is_empty():
		sync_session(last_session)
	if changed and is_instance_valid(update_lbl):
		update_lbl.text = _update_text()
	if phase == "ready" and restart_in_sec < 0.0:
		restart_in_sec = 1.2

func _update_text() -> String:
	match UIKit.s(update_view, "phase", "off"):
		"downloading":
			return "正在下载新版本 … %d%%" % UIKit.i(update_view, "percent", 0)
		"ready":
			return "更新完成，正在重新启动游戏 …"
		_:
			return "正在检查更新 …"

func _add_update_actions(parent: VBoxContainer) -> void:
	update_hint = UIKit.wrap_label("", 13, UIKit.COL_TEXT, "version.how_to_update")
	parent.add_child(update_hint)
	recheck_btn = UIKit.btn("重新检测", "version.recheck", "gold", 14, 42.0)
	recheck_btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	recheck_btn.pressed.connect(_request_recheck)
	parent.add_child(recheck_btn)

func _request_recheck() -> void:
	if recheck_btn.disabled:
		return
	# A fast failure can return exactly the same error between two polls.
	# Show the tap immediately and let the next snapshot settle it.
	update_view = update_view.merged({"phase": "checking", "error": ""}, true)
	_refresh_update_actions(outdated_reason_lbl != null)
	UIKit.act("session_recheck_version")

func _refresh_update_actions(required: bool) -> void:
	if update_hint == null:
		return
	var phase := UIKit.s(update_view, "phase", "off")
	var checking := phase == "checking"
	var failed := phase in ["failed", "apk_too_old", "rolled_back"]
	update_hint.visible = required or checking or failed
	recheck_btn.visible = required or failed
	recheck_btn.disabled = checking
	if checking:
		update_hint.text = "正在检查更新，请稍候…"
		return
	if not update_hint.visible:
		return
	var reason := UIKit.s(update_view, "error", "")
	if phase == "latest":
		reason = "暂未找到兼容的更新，请稍后重新检测。"
	elif phase == "off":
		reason = "此客户端无法自动更新。"
	elif reason.is_empty():
		reason = "自动更新失败，请重新检测。"
	if required:
		reason += "\n手动更新请从 QQ 群下载新版安卓包覆盖安装，请勿卸载。"
	update_hint.text = reason

func _is_outdated_status(st: String) -> bool:
	var s_trim := st.strip_edges()
	var lower := s_trim.to_lower()
	return (
		s_trim.contains("版本已经过期")
		or s_trim.contains("版本已过期")
		or s_trim.contains("更新客户端")
		or lower.contains("outdated")
		or lower.contains("update your client")
	)

## 单机版 is chosen but its local server is not ready yet.
func _offline_pending(session: Dictionary) -> bool:
	if UIKit.s(session, "playMode", "") != "offline":
		return false
	var off: Dictionary = session.get("offline", {})
	return UIKit.s(off, "phase", "off") != "ready"

func _offline_text(session: Dictionary) -> String:
	var off: Dictionary = session.get("offline", {})
	match UIKit.s(off, "phase", "off"):
		"extracting":
			return "首次进入单机版，正在解压游戏数据 … %d%%" % UIKit.i(off, "percent", 0)
		"starting":
			return "正在启动单机服务器 …"
		"stopping":
			return "正在保存单机存档 …"
		"failed":
			return UIKit.s(off, "error", "单机服务器启动失败")
		_:
			return "正在准备单机版 …"

func sync_session(session: Dictionary) -> void:
	last_session = session
	if update_view.is_empty() and bridge != null:
		update_view = bridge.logic_update_view()
	var gate := UIKit.s(session, "versionGate", "checking")
	var status_str := UIKit.s(session, "status", "")
	var is_outdated := (gate == "outdated") or _is_outdated_status(status_str)
	var update_phase := UIKit.s(update_view, "phase", "off")

	var mode := "login"
	# Only a running download takes the screen; a check runs behind the
	# current screen, so a slow or failed check never hides the login.
	if update_phase == "downloading" or update_phase == "ready":
		mode = "updating"
	elif _offline_pending(session) and UIKit.s(session, "screen", "login") == "login":
		mode = "offline"
	elif is_outdated:
		mode = "outdated"
	elif gate == "checking":
		mode = "checking"
	else:
		var scr := UIKit.s(session, "screen", "login")
		if scr == "select" or scr == "entering":
			mode = "select"
		elif scr == "create":
			mode = "create"
		else:
			mode = "login"

	var chars: Array = UIKit.arr(session, "characters")
	var del_open := session.get("deletePrompt", null) != null
	var rel_sig := ""
	if bridge != null:
		rel_sig = bridge.current_release()
	var off_sig: Dictionary = session.get("offline", {})
	var struct_sig := "%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s|%s" % [
		mode,
		UIKit.s(session, "playMode", ""),
		UIKit.s(off_sig, "phase", "off"),
		str(UIKit.b(off_sig, "available", false)),
		chars.size(),
		UIKit.i(session, "selected", 0),
		UIKit.s(session, "archetype", "warrior-male"),
		str(UIKit.b(session, "busy", false)),
		str(UIKit.b(session, "rememberAccount", false)),
		str(UIKit.b(session, "rememberLogin", false)),
		str(del_open),
		rel_sig,
		"%s%s" % [RegisterCard.is_open(session), UIKit.b(RegisterCard.form_of(session), "sending", false)],
	]

	if struct_sig != last_sig:
		last_sig = struct_sig
		_rebuild(mode, session)
	else:
		_refresh_live(mode, session)
	_refresh_update_actions(mode == "outdated")

## A new account is told on the login page, until the login has news of its own.
static func _status_text(session: Dictionary) -> String:
	var status := UIKit.s(session, "status", "")
	return status if status != "" else UIKit.s(RegisterCard.form_of(session), "note", "")

func _refresh_live(mode: String, session: Dictionary) -> void:
	if status_lbl != null and is_instance_valid(status_lbl):
		status_lbl.text = _status_text(session)
	if mode == "login":
		register_card.refresh(session)
	if mode == "offline" and offline_lbl != null and is_instance_valid(offline_lbl):
		offline_lbl.text = _offline_text(session)
	if mode == "login":
		var acc := UIKit.s(session, "account", "")
		var pwd := UIKit.s(session, "password", "")
		if account_edit != null and is_instance_valid(account_edit) and not account_edit.has_focus() and account_edit.text != acc:
			account_edit.text = acc
		if password_edit != null and is_instance_valid(password_edit) and not password_edit.has_focus() and password_edit.text != pwd:
			password_edit.text = pwd
	elif mode == "create":
		var cname := UIKit.s(session, "newCharacterName", "")
		if create_name_edit != null and is_instance_valid(create_name_edit) and not create_name_edit.has_focus() and create_name_edit.text != cname:
			create_name_edit.text = cname
	elif mode == "outdated":
		if outdated_reason_lbl != null and is_instance_valid(outdated_reason_lbl):
			var r := UIKit.s(session, "outdatedReason", "")
			if r == "":
				r = UIKit.s(session, "status", "客户端版本已经过期，请更新客户端")
			outdated_reason_lbl.text = r

## Flush Android OEM IME composition buffers and push latest field values before login.
func _submit_login() -> void:
	if account_edit != null and is_instance_valid(account_edit):
		var was_focused := account_edit.has_focus()
		if was_focused:
			account_edit.release_focus()
		if was_focused or account_edit.text != UIKit.s(last_session, "account", ""):
			UIKit.act("session_account", account_edit.text)
	if password_edit != null and is_instance_valid(password_edit):
		var was_focused := password_edit.has_focus()
		if was_focused:
			password_edit.release_focus()
		if was_focused or password_edit.text != UIKit.s(last_session, "password", ""):
			UIKit.act("session_password", password_edit.text)
	UIKit.act("session_login")

func _add_backdrop(bg_asset: String, root_hud_id: String = "") -> MarginContainer:
	UIKit.clear_children(self)
	status_lbl = null
	account_edit = null
	password_edit = null
	create_name_edit = null
	delete_edit = null
	outdated_reason_lbl = null
	update_lbl = null
	update_hint = null
	recheck_btn = null
	current_hero_arch = ""

	var base_bg := ColorRect.new()
	base_bg.color = Color(0.05, 0.06, 0.09, 1.0)
	base_bg.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	if root_hud_id != "":
		UIKit.tag_hud(base_bg, root_hud_id)
	add_child(base_bg)

	bg_rect = TextureRect.new()
	bg_rect.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	bg_rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	bg_rect.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_COVERED
	bg_rect.mouse_filter = Control.MOUSE_FILTER_IGNORE
	current_bg_uri = bg_asset
	if bridge != null and bg_asset != "":
		bg_rect.texture = bridge.get_texture(bg_asset)
	add_child(bg_rect)

	var scrim := ColorRect.new()
	scrim.color = Color(0.03, 0.05, 0.08, 0.54)
	scrim.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	scrim.mouse_filter = Control.MOUSE_FILTER_IGNORE
	add_child(scrim)

	var margin := MarginContainer.new()
	margin.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	margin.add_theme_constant_override("margin_left", 36)
	margin.add_theme_constant_override("margin_right", 36)
	margin.add_theme_constant_override("margin_top", 18)
	margin.add_theme_constant_override("margin_bottom", 18)
	add_child(margin)
	return margin

func _build_hero_stage(archetype: String, caption: String, hint: String) -> Control:
	current_hero_arch = archetype
	hero_anim_elapsed = 0.0
	hero_playing_action = true

	var stage := VBoxContainer.new()
	stage.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	stage.size_flags_vertical = Control.SIZE_EXPAND_FILL
	stage.alignment = BoxContainer.ALIGNMENT_CENTER
	stage.add_theme_constant_override("separation", 6)
	UIKit.tag_hud(stage, "pregame.hero_stage")

	var cap_lbl := UIKit.label(caption, 14, UIKit.COL_GOLD)
	cap_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	stage.add_child(cap_lbl)

	hero_tex_rect = TextureRect.new()
	hero_tex_rect.custom_minimum_size = Vector2(240, 260)
	# As large as the page has room for.
	hero_tex_rect.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	hero_tex_rect.size_flags_vertical = Control.SIZE_EXPAND_FILL
	hero_tex_rect.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	hero_tex_rect.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	if bridge != null:
		hero_tex_rect.texture = bridge.get_texture("assets/ui/character-creation/heroes/%s_standing_f000.png" % archetype)
	stage.add_child(hero_tex_rect)

	var replay_btn := UIKit.btn(hint, "pregame.hero_replay", "default", 11, 28.0)
	replay_btn.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	replay_btn.pressed.connect(func() -> void:
		hero_anim_elapsed = 0.0
		hero_playing_action = true
		UIKit.act("session_hero_voice", archetype)
	)
	stage.add_child(replay_btn)
	return stage

func _rebuild(mode: String, session: Dictionary) -> void:
	var rel := ""
	if bridge != null:
		rel = bridge.current_release()
	if rel == "":
		rel = "xlqy@mobile"

	if mode == "checking":
		var m := _add_backdrop("assets/ui/session/login-background-generated.png", "version.checking_panel")
		var center := CenterContainer.new()
		center.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		center.size_flags_vertical = Control.SIZE_EXPAND_FILL
		m.add_child(center)
		var v := VBoxContainer.new()
		v.alignment = BoxContainer.ALIGNMENT_CENTER
		v.add_theme_constant_override("separation", 8)
		center.add_child(v)
		v.add_child(UIKit.label("✦ 原生 Godot 4.7 引擎 · 移动触控版", 12, UIKit.COL_GOLD))
		v.add_child(UIKit.label("仙侣奇缘 · 贰", 34, UIKit.COL_TEXT))
		v.add_child(UIKit.label("正在与服务器核验客户端版本…", 14, UIKit.COL_JADE))
		v.add_child(UIKit.label("当前构建：%s" % rel, 12, UIKit.COL_MUTED))
		return

	if mode == "offline":
		var om := _add_backdrop("assets/ui/session/login-background-generated.png", "offline.panel")
		var ocard := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 12, 18, 16, "offline.card")
		FrameArt.dress(ocard, "window")
		ocard.custom_minimum_size = Vector2(420, 0)
		ocard.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		ocard.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		om.add_child(ocard)
		var ov := VBoxContainer.new()
		ov.add_theme_constant_override("separation", 10)
		ocard.add_child(ov)
		ov.add_child(UIKit.label("单机版", 18, UIKit.COL_GOLD))
		offline_lbl = UIKit.wrap_label(_offline_text(session), 14, UIKit.COL_TEXT, "offline.progress")
		ov.add_child(offline_lbl)
		ov.add_child(UIKit.wrap_label("单机版在本机运行，不需要网络；存档只保存在这台手机上。", 12, UIKit.COL_MUTED))
		var off: Dictionary = session.get("offline", {})
		var orow := HBoxContainer.new()
		orow.add_theme_constant_override("separation", 8)
		if UIKit.s(off, "phase", "off") == "failed":
			var retry_b := UIKit.btn("重试", "offline.retry", "gold", 14, 44.0)
			retry_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			retry_b.pressed.connect(func() -> void: UIKit.act("session_offline_retry"))
			orow.add_child(retry_b)
		var online_b := UIKit.btn("切换到联网版", "offline.switch_online", "default", 14, 44.0)
		online_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		online_b.pressed.connect(func() -> void: UIKit.act("session_switch_play_mode"))
		orow.add_child(online_b)
		ov.add_child(orow)
		return

	if mode == "updating":
		var um := _add_backdrop("assets/ui/session/login-background-generated.png", "update.panel")
		var ucard := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 12, 18, 16, "update.card")
		FrameArt.dress(ucard, "window")
		ucard.custom_minimum_size = Vector2(420, 0)
		ucard.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
		ucard.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		um.add_child(ucard)
		var uv := VBoxContainer.new()
		uv.add_theme_constant_override("separation", 10)
		ucard.add_child(uv)
		uv.add_child(UIKit.label("正在更新游戏", 18, UIKit.COL_GOLD))
		update_lbl = UIKit.wrap_label(_update_text(), 14, UIKit.COL_TEXT, "update.progress")
		uv.add_child(update_lbl)
		uv.add_child(UIKit.wrap_label("只更新游戏程序，不用重新安装。", 12, UIKit.COL_MUTED))
		return

	if mode == "outdated":
		var m := _add_backdrop("assets/ui/session/login-background-generated.png", "version.outdated_panel")
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 36)
		row.alignment = BoxContainer.ALIGNMENT_CENTER
		m.add_child(row)

		var brand := VBoxContainer.new()
		brand.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		brand.alignment = BoxContainer.ALIGNMENT_CENTER
		brand.add_theme_constant_override("separation", 8)
		brand.add_child(UIKit.label("✦ 版本门禁保护", 12, UIKit.COL_GOLD))
		brand.add_child(UIKit.label("仙侣奇缘 · 贰", 36, UIKit.COL_TEXT))
		brand.add_child(UIKit.label("更新客户端后即可连接服务器", 13, UIKit.COL_MUTED))
		row.add_child(brand)

		var card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 12, 18, 16, "version.card")
		FrameArt.dress(card, "window")
		card.custom_minimum_size = Vector2(420, 0)
		card.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(card)

		var cv := VBoxContainer.new()
		cv.add_theme_constant_override("separation", 10)
		card.add_child(cv)

		cv.add_child(UIKit.label("需要更新客户端", 18, UIKit.COL_GOLD))

		var reason := UIKit.s(session, "outdatedReason", "")
		if reason == "":
			reason = UIKit.s(session, "status", "")
		if reason == "":
			reason = "客户端版本已经过期，请更新客户端"
		outdated_reason_lbl = UIKit.wrap_label(reason, 13, Color(1.0, 0.91, 0.63), "version.reason")
		cv.add_child(outdated_reason_lbl)

		var running := UIKit.i(update_view, "running_seq", 0)
		var version := "安装包 %s" % rel
		if running > 0:
			version += " · 运行构建 %d" % running
		cv.add_child(UIKit.wrap_label(version, 11, UIKit.COL_MUTED))
		_add_update_actions(cv)
		# 单机版 runs this build's own server: an outdated client still plays.
		var off_o: Dictionary = session.get("offline", {})
		if UIKit.b(off_o, "available", false):
			var solo_b := UIKit.btn("进入单机版", "version.offline", "jade", 14, 42.0)
			solo_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			solo_b.pressed.connect(func() -> void: UIKit.act("session_switch_play_mode"))
			cv.add_child(solo_b)
		return

	if mode == "login":
		var m := _add_backdrop("assets/ui/session/login-background-generated.png")
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 40)
		row.alignment = BoxContainer.ALIGNMENT_CENTER
		m.add_child(row)

		var brand := VBoxContainer.new()
		brand.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		brand.alignment = BoxContainer.ALIGNMENT_CENTER
		brand.add_theme_constant_override("separation", 8)
		brand.add_child(UIKit.label("✦ 原生 Godot 4.7 引擎 · 移动触控版", 12, UIKit.COL_GOLD))
		brand.add_child(UIKit.label("仙侣奇缘 · 贰", 38, UIKit.COL_TEXT))
		brand.add_child(UIKit.label("九州云起 · 仗剑长歌 · 指尖重逢", 14, UIKit.COL_MUTED))

		var rel_row := HBoxContainer.new()
		rel_row.add_theme_constant_override("separation", 8)
		rel_row.add_child(UIKit.label(rel, 11, UIKit.COL_MUTED, "login.release_tag"))
		rel_row.add_child(SettingsExtras.copy_log_key("login.copy_log", 38.0))
		brand.add_child(rel_row)
		_add_update_actions(brand)
		row.add_child(brand)

		var card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 12, 20, 16, "login.panel")
		FrameArt.dress(card, "window")
		card.custom_minimum_size = Vector2(410, 0)
		card.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(card)

		var cv := VBoxContainer.new()
		cv.add_theme_constant_override("separation", 10)
		card.add_child(cv)

		var head := HBoxContainer.new()
		head.add_child(UIKit.label("江湖通行证", 18, UIKit.COL_GOLD))
		var sp := Control.new()
		sp.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		head.add_child(sp)
		var solo := UIKit.s(session, "playMode", "") == "offline"
		head.add_child(UIKit.label("● 单机模式" if solo else "● 专线畅通", 12, UIKit.COL_JADE, "login.mode_badge"))
		cv.add_child(head)

		if RegisterCard.is_open(session):
			register_card.build(cv, session)
			return

		var busy := UIKit.b(session, "busy", false)

		var acc_row := HBoxContainer.new()
		acc_row.add_theme_constant_override("separation", 8)
		acc_row.add_child(UIKit.label("账号", 14, UIKit.COL_MUTED))
		account_edit = UIKit.line_edit(UIKit.s(session, "account", ""), "输入通行证账号", "login.account", false, 44.0)
		account_edit.max_length = 30
		account_edit.editable = not busy
		account_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		account_edit.text_changed.connect(func(v: String) -> void: UIKit.act("session_account", v))
		account_edit.text_submitted.connect(func(_v: String) -> void:
			if not busy:
				_submit_login()
		)
		acc_row.add_child(account_edit)
		cv.add_child(acc_row)

		var pwd_row := HBoxContainer.new()
		pwd_row.add_theme_constant_override("separation", 8)
		pwd_row.add_child(UIKit.label("密码", 14, UIKit.COL_MUTED))
		password_edit = UIKit.line_edit(UIKit.s(session, "password", ""), "输入登录密码", "login.password", not show_pwd, 44.0)
		password_edit.max_length = 30
		password_edit.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_PASSWORD
		password_edit.editable = not busy
		password_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		password_edit.text_changed.connect(func(v: String) -> void: UIKit.act("session_password", v))
		password_edit.text_submitted.connect(func(_v: String) -> void:
			if not busy:
				_submit_login()
		)
		pwd_row.add_child(password_edit)
		var toggle_pwd := UIKit.btn("隐藏" if show_pwd else "显示", "login.show_password", "default", 13, 44.0)
		toggle_pwd.pressed.connect(func() -> void:
			show_pwd = not show_pwd
			if password_edit != null and is_instance_valid(password_edit):
				password_edit.secret = not show_pwd
				password_edit.virtual_keyboard_type = LineEdit.KEYBOARD_TYPE_PASSWORD
				toggle_pwd.text = "隐藏" if show_pwd else "显示"
		)
		pwd_row.add_child(toggle_pwd)
		cv.add_child(pwd_row)

		var chk_row := HBoxContainer.new()
		chk_row.add_theme_constant_override("separation", 8)
		var rem_acc := UIKit.b(session, "rememberAccount", false)
		var rem_login := UIKit.b(session, "rememberLogin", false)
		var b_rem := UIKit.btn("%s 记住账号" % ("☑" if rem_acc else "☐"), "login.remember", "active" if rem_acc else "default", 13, 40.0)
		b_rem.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b_rem.pressed.connect(func() -> void:
			if not busy:
				UIKit.act("session_toggle_remember")
		)
		var b_reml := UIKit.btn("%s 下次自动登录" % ("☑" if rem_login else "☐"), "login.remember_login", "active" if rem_login else "default", 13, 40.0)
		b_reml.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b_reml.pressed.connect(func() -> void:
			if not busy:
				UIKit.act("session_toggle_remember_login")
		)
		chk_row.add_child(b_rem)
		chk_row.add_child(b_reml)
		cv.add_child(chk_row)

		var sub_b := UIKit.btn("正在连接服务器…" if busy else "踏入江湖 · 登录", "login.submit", "gold", 17, 52.0)
		sub_b.disabled = busy
		sub_b.pressed.connect(func() -> void: _submit_login())
		cv.add_child(sub_b)

		var act_row := HBoxContainer.new()
		act_row.add_theme_constant_override("separation", 8)
		var reg_b := UIKit.btn("注册新账号", "login.register", "jade", 14, 44.0)
		reg_b.disabled = busy
		reg_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		reg_b.pressed.connect(func() -> void: UIKit.act("session_register"))
		act_row.add_child(reg_b)

		if busy:
			var can_b := UIKit.btn("取消连接", "login.cancel", "danger", 14, 44.0)
			can_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			can_b.pressed.connect(func() -> void: UIKit.act("session_back_login"))
			act_row.add_child(can_b)
		else:
			var clr_b := UIKit.btn("清空输入", "login.clear", "default", 14, 44.0)
			clr_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			clr_b.pressed.connect(func() -> void:
				if account_edit != null and is_instance_valid(account_edit):
					account_edit.text = ""
				if password_edit != null and is_instance_valid(password_edit):
					password_edit.text = ""
				UIKit.act("session_clear")
			)
			act_row.add_child(clr_b)
		cv.add_child(act_row)

		# 联网版 / 单机版 switch, worded like the desktop login screen.
		var pm := UIKit.s(session, "playMode", "")
		if pm != "":
			var mode_row := HBoxContainer.new()
			mode_row.add_theme_constant_override("separation", 8)
			var cur_lbl := UIKit.label("当前：%s" % ("单机版" if pm == "offline" else "联网版"), 12, UIKit.COL_MUTED, "login.play_mode")
			cur_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			mode_row.add_child(cur_lbl)
			var sw_b := UIKit.btn("联网版" if pm == "offline" else "单机版", "login.play_mode_switch", "default", 13, 40.0)
			sw_b.disabled = busy
			sw_b.pressed.connect(func() -> void: UIKit.act("session_switch_play_mode"))
			mode_row.add_child(sw_b)
			cv.add_child(mode_row)

		status_lbl = UIKit.wrap_label(_status_text(session), 12, Color(1.0, 0.78, 0.55))
		cv.add_child(status_lbl)
		return

	if mode == "select":
		var m := _add_backdrop("assets/ui/session/character-background.jpg")
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 28)
		m.add_child(row)

		var chars: Array = UIKit.arr(session, "characters")
		var sel_idx := UIKit.i(session, "selected", 0)
		var sel_char: Variant = chars[sel_idx] if (sel_idx >= 0 and sel_idx < chars.size()) else (chars[0] if not chars.is_empty() else null)

		if sel_char != null:
			var sc: Dictionary = sel_char
			var cap := "%s · Lv.%d %s · %s" % [
				UIKit.s(sc, "name"),
				UIKit.i(sc, "level", 1),
				UIKit.s(sc, "sectLabel"),
				UIKit.s(sc, "map", "杭州城"),
			]
			row.add_child(_build_hero_stage(UIKit.s(sc, "archetype", "warrior-male"), cap, "轻触侠客预览武学招式"))
		else:
			var empty_stage := CenterContainer.new()
			empty_stage.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			empty_stage.add_child(UIKit.label("尚无角色 · 请在右侧创建侠客", 15, UIKit.COL_GOLD))
			row.add_child(empty_stage)

		var card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 12, 18, 14, "select.panel")
		FrameArt.dress(card, "window")
		card.custom_minimum_size = Vector2(390, 0)
		card.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(card)

		var cv := VBoxContainer.new()
		cv.add_theme_constant_override("separation", 8)
		card.add_child(cv)

		var head := HBoxContainer.new()
		head.add_child(UIKit.label("选择侠客", 18, UIKit.COL_GOLD))
		var sp := Control.new()
		sp.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		head.add_child(sp)
		head.add_child(UIKit.label("%d / 4 位" % chars.size(), 13, UIKit.COL_MUTED))
		cv.add_child(head)

		for slot_i in range(4):
			if slot_i < chars.size():
				var ch: Dictionary = chars[slot_i]
				var is_sel := (slot_i == sel_idx)
				var slot_txt := "%s  Lv.%d  (%s·%s·%s)" % [
					UIKit.s(ch, "name"),
					UIKit.i(ch, "level", 1),
					UIKit.s(ch, "sectLabel"),
					UIKit.s(ch, "genderLabel"),
					UIKit.s(ch, "map", "初入江湖"),
				]
				var sb := UIKit.btn(slot_txt, "select.slot.%d" % slot_i, "active" if is_sel else "default", 14, 48.0)
				var captured_slot := slot_i
				sb.pressed.connect(func() -> void: UIKit.act("session_select_char", "", captured_slot))
				cv.add_child(sb)
			else:
				var eb := UIKit.btn("＋ 创建新角色", "select.create_slot.%d" % slot_i, "default", 13, 44.0)
				eb.pressed.connect(func() -> void: UIKit.act("session_open_create"))
				cv.add_child(eb)

		var busy := UIKit.b(session, "busy", false)
		var enter_b := UIKit.btn("正在踏入江湖…" if busy else "进入江湖", "select.enter", "gold", 17, 50.0)
		enter_b.disabled = (sel_char == null) or busy
		enter_b.pressed.connect(func() -> void: UIKit.act("session_enter_char"))
		cv.add_child(enter_b)

		var bot_row := HBoxContainer.new()
		bot_row.add_theme_constant_override("separation", 8)
		var cr_b := UIKit.btn("新建", "select.create", "jade", 14, 44.0)
		cr_b.disabled = chars.size() >= 4
		cr_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		cr_b.pressed.connect(func() -> void: UIKit.act("session_open_create"))
		bot_row.add_child(cr_b)

		var del_b := UIKit.btn("删除", "select.delete", "danger", 14, 44.0)
		del_b.disabled = (sel_char == null)
		del_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		del_b.pressed.connect(func() -> void: UIKit.act("session_open_delete"))
		bot_row.add_child(del_b)

		var bk_b := UIKit.btn("返回", "select.back", "default", 14, 44.0)
		bk_b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		bk_b.pressed.connect(func() -> void: UIKit.act("session_back_login"))
		bot_row.add_child(bk_b)
		cv.add_child(bot_row)

		status_lbl = UIKit.wrap_label(UIKit.s(session, "status", ""), 12, Color(1.0, 0.78, 0.55))
		cv.add_child(status_lbl)

		if session.get("deletePrompt", null) != null and sel_char != null:
			var sc_dict: Dictionary = sel_char
			var overlay := ColorRect.new()
			overlay.color = Color(0, 0, 0, 0.65)
			overlay.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
			add_child(overlay)
			var cc := CenterContainer.new()
			cc.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
			overlay.add_child(cc)
			var dcard := UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_DANGER, 12, 18, 14, "delete.modal")
			FrameArt.dress(dcard, "window")
			dcard.custom_minimum_size = Vector2(360, 0)
			cc.add_child(dcard)
			var dv := VBoxContainer.new()
			dv.add_theme_constant_override("separation", 10)
			dcard.add_child(dv)
			dv.add_child(UIKit.label("确认删除角色", 17, UIKit.COL_GOLD))
			dv.add_child(UIKit.wrap_label("请输入要删除的角色昵称「%s」以确认：" % UIKit.s(sc_dict, "name"), 12, UIKit.COL_TEXT))
			delete_edit = UIKit.line_edit("", UIKit.s(sc_dict, "name"), "delete.input", false, 38.0)
			delete_edit.text_changed.connect(func(v: String) -> void: UIKit.act("session_delete_name", v))
			dv.add_child(delete_edit)
			var dr := HBoxContainer.new()
			dr.add_theme_constant_override("separation", 8)
			var d_can := UIKit.btn("取消", "delete.cancel", "default", 13, 36.0)
			d_can.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			d_can.pressed.connect(func() -> void: UIKit.act("session_delete_cancel"))
			var d_ok := UIKit.btn("确认删除", "delete.confirm", "danger", 13, 36.0)
			d_ok.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			d_ok.pressed.connect(func() -> void: UIKit.act("session_delete_submit"))
			dr.add_child(d_can)
			dr.add_child(d_ok)
			dv.add_child(dr)
		return

	if mode == "create":
		var m := _add_backdrop("assets/ui/character-creation/background-generated-v3.png")
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 20)
		m.add_child(row)

		var arch := UIKit.s(session, "archetype", "warrior-male")
		var is_female := arch.ends_with("-female")
		var cur_prefix := arch.split("-")[0] if arch.contains("-") else "warrior"
		var cur_sect: Dictionary = SECTS[0]
		for s_item in SECTS:
			if s_item["prefix"] == cur_prefix:
				cur_sect = s_item

		# Left: Sect & Gender picker
		var left_card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD_DIM, 12, 14, 12, "create.sect_panel")
		FrameArt.dress(left_card, "window")
		left_card.custom_minimum_size = Vector2(260, 0)
		left_card.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(left_card)
		var lv := VBoxContainer.new()
		lv.add_theme_constant_override("separation", 8)
		left_card.add_child(lv)
		lv.add_child(UIKit.label("选择门派", 17, UIKit.COL_GOLD))

		for sect in SECTS:
			var pfx: String = sect["prefix"]
			var active := (pfx == cur_prefix)
			var sb := UIKit.btn("%s\n%s" % [sect["name"], sect["tag"]], "create.sect.%s" % pfx, "active" if active else "default", 13, 58.0)
			sb.pressed.connect(func() -> void:
				var key := "%s-%s" % [pfx, "female" if is_female else "male"]
				UIKit.act("session_archetype", key)
			)
			lv.add_child(sb)

		var gen_row := HBoxContainer.new()
		gen_row.add_theme_constant_override("separation", 8)
		var gm := UIKit.btn("♂ 男侠", "create.gender.male", "gold" if not is_female else "default", 14, 44.0)
		gm.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		gm.pressed.connect(func() -> void: UIKit.act("session_archetype", "%s-male" % cur_prefix))
		var gf := UIKit.btn("♀ 女侠", "create.gender.female", "gold" if is_female else "default", 14, 44.0)
		gf.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		gf.pressed.connect(func() -> void: UIKit.act("session_archetype", "%s-female" % cur_prefix))
		gen_row.add_child(gm)
		gen_row.add_child(gf)
		lv.add_child(gen_row)

		# Center: Animated Hero
		row.add_child(_build_hero_stage(arch, "%s · %s" % [cur_sect["name"], "女侠" if is_female else "男侠"], "点击侠客施展门派绝学"))

		# Right: Lore & Name & Submit
		var right_card := UIKit.card_panel(UIKit.COL_BG_CARD, UIKit.COL_GOLD, 12, 18, 14, "create.info_panel")
		FrameArt.dress(right_card, "window")
		right_card.custom_minimum_size = Vector2(320, 0)
		right_card.size_flags_vertical = Control.SIZE_SHRINK_CENTER
		row.add_child(right_card)
		var rv := VBoxContainer.new()
		rv.add_theme_constant_override("separation", 10)
		right_card.add_child(rv)
		rv.add_child(UIKit.label(str(cur_sect["name"]), 18, UIKit.COL_GOLD))
		rv.add_child(UIKit.wrap_label(str(cur_sect["desc"]), 13, UIKit.COL_MUTED))

		var name_row := HBoxContainer.new()
		name_row.add_theme_constant_override("separation", 8)
		create_name_edit = UIKit.line_edit(UIKit.s(session, "newCharacterName", ""), "输入侠客名号", "create.name", false, 44.0)
		create_name_edit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		create_name_edit.text_changed.connect(func(v: String) -> void: UIKit.act("session_char_name", v))
		name_row.add_child(create_name_edit)
		var rnd_b := UIKit.btn("🎲 随机", "create.random_name", "jade", 14, 44.0)
		rnd_b.pressed.connect(func() -> void:
			var base: String = POETIC_NAMES[randi() % POETIC_NAMES.size()]
			var nxt := "%s%d" % [base, 10 + (randi() % 89)]
			if create_name_edit != null and is_instance_valid(create_name_edit):
				create_name_edit.text = nxt
			UIKit.act("session_char_name", nxt)
		)
		name_row.add_child(rnd_b)
		rv.add_child(name_row)

		var create_sub := UIKit.btn("创立侠客 · 踏入江湖", "create.submit", "gold", 17, 50.0)
		create_sub.pressed.connect(func() -> void: UIKit.act("session_create_submit"))
		rv.add_child(create_sub)

		var back_sel := UIKit.btn("返回角色选择", "create.back", "default", 14, 44.0)
		back_sel.pressed.connect(func() -> void: UIKit.act("session_back_select"))
		rv.add_child(back_sel)

		status_lbl = UIKit.wrap_label(UIKit.s(session, "status", ""), 12, Color(1.0, 0.78, 0.55))
		rv.add_child(status_lbl)
