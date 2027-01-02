extends Node

var bridge: Node = null
var audio_mgr: AudioManager = null
var pregame_view: PregameView = null
var outer_hud: OuterHud = null
var sheet_host: Control = null
var chat_drawer: ChatDrawer = null
var dialogue_host: Control = null
var keyboard_lift := KeyboardLift.new()
var prompt_host: Control = null
var player_menu: PlayerMenu = null
var message_strip: MessageStrip = null
var wait_plaque := WaitPlaque.new()
var exit_menu: ExitMenu = null

var primary_sheets := PrimarySheets.new()
var secondary_sheets := SecondarySheets.new()
var utility_sheets := UtilitySheets.new()
var v3_page := V3Page.new()

var snap: Dictionary = {}
var last_rev: int = 0
## When this frame's work and its drawing began (`frame_cost`).
var process_at: int = 0
var pre_draw_at: int = 0
var active_sheet: String = ""
var sheet_needs_rebuild: bool = false
var last_convo_sig: String = ""
var last_prompt_sig: String = ""
var hud_export_timer: float = 0.0
var back_press := BackPress.new()
var deferred_scrolls: Array[String] = []
var active_ui_touches: Dictionary = {}
var ui_press_safety_sec: float = 0.0
var logic_boot_ok_sent := false
var last_built_sheet: String = ""

var prev_has_shop: bool = false
var prev_has_storage: bool = false
var prev_has_workshop: bool = false
var prev_has_trade: bool = false
var prev_has_vending_buyer: bool = false
## The last page of 3.0 the server had opened.
var v3_open_count: int = 0

func _ready() -> void:
	get_tree().set_auto_accept_quit(false)
	get_tree().set_quit_on_go_back(false)
	ClientLog.start()
	# Window pictures are drawn smaller than they are (`interface_art.rs`).
	get_viewport().canvas_item_default_texture_filter = Viewport.DEFAULT_CANVAS_ITEM_TEXTURE_FILTER_LINEAR_WITH_MIPMAPS

	if ClassDB.class_exists("XlqyBridge"):
		bridge = ClassDB.instantiate("XlqyBridge")
		bridge.name = "XlqyBridge"
		add_child(bridge)
	else:
		push_error("XlqyBridge GDExtension class not registered!")
		return

	UIKit.bridge = bridge
	ClientLog.tell_last_end(bridge)
	audio_mgr = AudioManager.new()
	audio_mgr.name = "AudioManager"
	add_child(audio_mgr)

	var world_stage: Node2D = $WorldStage
	world_stage.bridge = bridge
	# The map and the actors are drawn larger than they are: no smaller sizes there.
	world_stage.texture_filter = CanvasItem.TEXTURE_FILTER_LINEAR

	var system_fonts := SystemGlyphs.load_fonts()
	var font: FontFile = bridge.load_cjk_font()
	if font != null:
		font.fallbacks = system_fonts
		world_stage.world_font = font
	# The windows and the HUD: the engine's own font has no Chinese.
	ThemeDB.fallback_font.fallbacks = system_fonts
	var ui_theme := UIKit.theme()
	get_window().theme = ui_theme

	var ui_layer: CanvasLayer = $UILayer

	pregame_view = PregameView.new()
	pregame_view.bridge = bridge
	pregame_view.theme = ui_theme
	ui_layer.add_child(pregame_view)

	outer_hud = OuterHud.new()
	outer_hud.bridge = bridge
	outer_hud.visible = false
	outer_hud.theme = ui_theme
	outer_hud.request_sheet.connect(_on_request_sheet)
	outer_hud.toggle_more_requested.connect(func() -> void:
		outer_hud.set_more_open(not outer_hud.more_open)
	)
	ui_layer.add_child(outer_hud)

	if DisplayServer.get_name() == "headless":
		# E2E on a host: no window gives a size, so take the layout's own.
		get_window().size = Vector2i(1280, 576)

	player_menu = PlayerMenu.new()
	player_menu.theme = ui_theme
	player_menu.chosen.connect(_on_player_menu_chosen)
	ui_layer.add_child(player_menu)

	sheet_host = _make_overlay_host("SheetHost")
	sheet_host.theme = ui_theme
	ui_layer.add_child(sheet_host)

	chat_drawer = ChatDrawer.new()
	chat_drawer.visible = false
	chat_drawer.theme = ui_theme
	chat_drawer.on_close_cb = func() -> void: set_active_sheet("")
	ui_layer.add_child(chat_drawer)
	secondary_sheets.whisper = func(pname: String) -> void:
		chat_drawer.whisper(pname)
	utility_sheets.whisper = secondary_sheets.whisper
	utility_sheets.assistant.open_sheet = set_active_sheet
	utility_sheets.open_sheet = set_active_sheet

	exit_menu = ExitMenu.new()
	exit_menu.theme = ui_theme
	exit_menu.chosen.connect(_on_exit_chosen)
	ui_layer.add_child(exit_menu)

	dialogue_host = _make_overlay_host("DialogueHost")
	dialogue_host.theme = ui_theme
	ui_layer.add_child(dialogue_host)

	prompt_host = _make_overlay_host("PromptHost")
	prompt_host.theme = ui_theme
	ui_layer.add_child(prompt_host)

	message_strip = MessageStrip.new()
	message_strip.theme = ui_theme
	ui_layer.add_child(message_strip)
	wait_plaque.theme = ui_theme
	ui_layer.add_child(wait_plaque)

	get_viewport().size_changed.connect(func() -> void: UIKit.mark_dirty())
	RenderingServer.frame_pre_draw.connect(_on_frame_pre_draw)
	RenderingServer.frame_post_draw.connect(_on_frame_post_draw)

	# Sync initial frame-0 snapshot immediately
	_poll_snapshot_delta()

func _make_overlay_host(node_name: String) -> Control:
	var c := Control.new()
	c.name = node_name
	c.set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)
	c.mouse_filter = Control.MOUSE_FILTER_IGNORE
	return c

func _notification(what: int) -> void:
	if what == NOTIFICATION_WM_GO_BACK_REQUEST:
		var fresh := back_press.is_new("request", Time.get_ticks_msec())
		if fresh and not _handle_back():
			_quit()
	elif what == NOTIFICATION_WM_CLOSE_REQUEST:
		_quit()
	elif what == NOTIFICATION_APPLICATION_PAUSED:
		if bridge != null:
			bridge.set_app_paused(true)
	elif what == NOTIFICATION_APPLICATION_RESUMED:
		if bridge != null:
			bridge.set_app_paused(false)

## Quit after the 单机版 has saved and stopped its local server.
func _quit() -> void:
	if bridge != null:
		bridge.prepare_quit()
	get_tree().quit()

func _input(event: InputEvent) -> void:
	if event is InputEventScreenTouch:
		var st := event as InputEventScreenTouch
		if st.pressed:
			active_ui_touches[st.index] = true
			ui_press_safety_sec = 1.5
		else:
			active_ui_touches.erase(st.index)
	elif event is InputEventScreenDrag:
		# A finger still moving is still there, however long the drag.
		if active_ui_touches.has((event as InputEventScreenDrag).index):
			ui_press_safety_sec = 1.5
	elif event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_LEFT:
			# A press elsewhere closes the menu. A key under it still works, but
			# the world does not: a tap to get rid of the menu is no attack, and
			# does not let go of the target.
			if mb.pressed:
				var closes: bool = player_menu != null and player_menu.visible and not player_menu.get_global_rect().has_point(mb.position)
				if closes:
					player_menu.close()
				$WorldStage.skip_press = closes
				active_ui_touches[-1] = true
				ui_press_safety_sec = 1.5
			else:
				active_ui_touches.erase(-1)

func _is_ui_pointer_busy() -> bool:
	return not active_ui_touches.is_empty() and ui_press_safety_sec > 0.0

func _unhandled_input(event: InputEvent) -> void:
	if event is InputEventKey:
		var ke := event as InputEventKey
		if ke.keycode != KEY_ESCAPE and ke.keycode != KEY_BACK:
			return
		if not ke.pressed:
			back_press.key_released(Time.get_ticks_msec())
		elif not ke.echo:
			get_viewport().set_input_as_handled()
			if not back_press.is_new("key", Time.get_ticks_msec()):
				return
			# Nothing left to close before the game: Back leaves the app, as
			# the GO_BACK notification means to. In the world a stray Back
			# never closes the game.
			if not _handle_back() and not UIKit.b(snap, "inGame", false):
				_quit()

func _on_request_sheet(sheet_name: Variant) -> void:
	outer_hud.set_more_open(false)
	var next_s := "" if sheet_name == null else str(sheet_name)
	set_active_sheet(next_s)

func _on_player_menu_chosen(action: Dictionary, pname: String) -> void:
	UIKit.act("player_menu_act", UIKit.s(action, "id"))
	var sheet := UIKit.s(action, "window")
	if sheet == "chat":
		secondary_sheets.whisper.call(pname)
	if sheet != "":
		set_active_sheet(sheet)

func _trade_active() -> bool:
	return UIKit.b(UIKit.dict(UIKit.dict(snap, "social"), "trade"), "active")

func set_active_sheet(next_sheet: String) -> void:
	if _trade_active():
		# Closing the trade window cancels the trade, as on the desktop. Only the
		# chat page may stand before it, and closing that leads back to it.
		if active_sheet == "chat" and next_sheet == "":
			next_sheet = "social"
		elif active_sheet in ["social", "guild"] and not next_sheet in ["social", "guild", "chat"]:
			UIKit.act("trade_leave")
	if active_sheet == next_sheet:
		return
	if active_sheet == "activity":
		UIKit.act("activity_close")
	active_sheet = next_sheet
	outer_hud.aim.cancel()
	# A window takes nearly the whole screen: no keys shining through it.
	outer_hud.modulate.a = 1.0 if next_sheet == "" else 0.0
	# The key of a window closes it again: it must not take a closed one for open.
	outer_hud.active_sheet_name = next_sheet
	UIKit.prev_hud_rects.clear()
	UIKit.prev_hud_texts.clear()
	message_strip.clear()
	if next_sheet != "":
		player_menu.close()
		primary_sheets.on_open_sheet(next_sheet)
		secondary_sheets.on_open_sheet(next_sheet)
		utility_sheets.on_open_sheet(next_sheet)
	if bridge != null:
		bridge.set_active_sheet(active_sheet if active_sheet != "" else "none")
	sheet_needs_rebuild = true
	_sync_sheet_layers(true)
	_sync_ui_blocking()
	UIKit.mark_dirty()

func rerender_active_sheet() -> void:
	UIKit.prev_hud_rects.clear()
	UIKit.prev_hud_texts.clear()
	sheet_needs_rebuild = true
	_sync_sheet_layers(true)
	UIKit.mark_dirty()

## Also right when a window closes: the next snapshot may be far off in a quiet
## place, and until then a tap on the world would do nothing.
func _sync_ui_blocking() -> void:
	$WorldStage.ui_blocking = (
		active_sheet != ""
		or UIKit.has_dict(snap, "convo")
		or UIKit.has_dict(snap, "prompt")
	)
	if $WorldStage.ui_blocking:
		outer_hud.aim.cancel()

func _process(delta: float) -> void:
	if bridge == null:
		return

	if ui_press_safety_sec > 0.0:
		ui_press_safety_sec = maxf(0.0, ui_press_safety_sec - delta)
		if ui_press_safety_sec <= 0.0:
			active_ui_touches.clear()

	if bridge.is_measuring():
		bridge.note_cost("draw_calls", int(Performance.get_monitor(Performance.RENDER_TOTAL_DRAW_CALLS_IN_FRAME)))
	process_at = Time.get_ticks_usec()
	bridge.tick(delta)
	ClientLog.hand_over(bridge)
	if audio_mgr != null:
		audio_mgr.poll(bridge)
	UIKit.pump_async_textures()
	FrameArt.pump()

	if bridge.consume_back_request():
		_handle_back()
	if bridge.consume_close_request():
		_quit()

	_poll_snapshot_delta()
	_note_cost("main", process_at)
	if sheet_needs_rebuild and not _is_ui_pointer_busy():
		_sync_sheet_layers()
	message_strip.place(_title_gap())
	wait_plaque.follow(str(bridge.waiting_note()))
	keyboard_lift.follow($UILayer, DisplayServer.virtual_keyboard_get_height(), DisplayServer.window_get_size().y)
	_apply_pending_input_fills()

	if bridge.is_e2e_active():
		var scrolls: PackedStringArray = bridge.take_hud_scrolls()
		for hid in scrolls:
			if not deferred_scrolls.has(hid):
				deferred_scrolls.append(hid)
		if not deferred_scrolls.is_empty():
			var still_pending: Array[String] = []
			for hid in deferred_scrolls:
				if not UIKit.scroll_to_hud(hid) and UIKit.hud_controls.has(hid):
					still_pending.append(hid)
			deferred_scrolls = still_pending
		hud_export_timer += delta
		var vp := get_viewport()
		var vp_sz := vp.get_visible_rect().size
		var win_sz := Vector2(DisplayServer.window_get_size())
		if win_sz.x <= 0.0 or win_sz.y <= 0.0:
			win_sz = Vector2(get_window().size)  # headless: no real window
		bridge.update_render_report(vp_sz.x, vp_sz.y, win_sz.x, win_sz.y, Engine.get_frames_per_second())
		if DisplayServer.get_name() == "headless":
			_on_frame_post_draw()  # draws nothing, so the signal never comes

func _on_frame_pre_draw() -> void:
	if bridge != null and bridge.is_measuring():
		pre_draw_at = Time.get_ticks_usec()
		_note_cost("before_render", process_at)

func _on_frame_post_draw() -> void:
	if bridge != null and bridge.is_measuring():
		_note_cost("render", pre_draw_at)
	if bridge == null or not bridge.is_e2e_active() or bridge.is_measuring():
		return
	if UIKit.layout_dirty or hud_export_timer >= 0.20:
		hud_export_timer = 0.0
		UIKit.export_hud_to_bridge(get_viewport())

func _poll_snapshot_delta() -> void:
	var started := Time.get_ticks_usec()
	var raw := str(bridge.poll_snapshot_json(last_rev))
	if raw == "":
		return
	_apply_snapshot_delta(raw)
	_note_cost("hud", started)

func _note_cost(part: String, started: int) -> void:
	if bridge.is_measuring():
		bridge.note_cost(part, Time.get_ticks_usec() - started)

func _apply_snapshot_delta(raw: String) -> void:
	if not logic_boot_ok_sent:
		# The logic runs: Boot.gd stops counting this version's starts.
		logic_boot_ok_sent = true
		bridge.logic_boot_ok()

	var started := Time.get_ticks_usec()
	var parsed: Variant = JSON.parse_string(raw)
	_note_cost("hud.parse", started)
	if typeof(parsed) != TYPE_DICTIONARY:
		return
	var delta_d: Dictionary = parsed
	last_rev = UIKit.i(delta_d, "rev", last_rev)

	var was_in_game := UIKit.b(snap, "inGame", false)
	var now_in_game := UIKit.b(delta_d, "inGame", was_in_game)
	if snap.is_empty() or was_in_game != now_in_game:
		snap = delta_d.duplicate()
		if not now_in_game:
			active_sheet = ""
			outer_hud.modulate.a = 1.0
			outer_hud.set_more_open(false)
			prev_has_shop = false
			prev_has_storage = false
			prev_has_workshop = false
			prev_has_trade = false
			prev_has_vending_buyer = false
	else:
		# A minimap without its places only says what moved.
		var mm := UIKit.dict(delta_d, "minimap")
		if not mm.is_empty() and not mm.has("npcs"):
			var known := UIKit.dict(snap, "minimap")
			known.merge(mm, true)
			delta_d["minimap"] = known
		for k in delta_d.keys():
			snap[k] = delta_d[k]
	UIKit.lazy_snap = snap
	for k in UIKit.arr(delta_d, "lazy"):
		UIKit.stale_sections[k] = true
		snap[k] = null
		delta_d[k] = null

	if not now_in_game or not UIKit.has_dict(snap, "hero"):
		if not pregame_view.visible:
			pregame_view.visible = true
			pregame_view.last_sig = ""
			UIKit.mark_dirty()
		outer_hud.visible = false
		chat_drawer.visible = false
		UIKit.clear_children(sheet_host)
		UIKit.clear_children(dialogue_host)
		UIKit.clear_children(prompt_host)
		player_menu.dismiss()
		message_strip.clear()
		last_convo_sig = ""
		last_prompt_sig = ""
		exit_menu.close()
		_set_ui_scale(1.0)
		$WorldStage.visible = false
		$WorldStage.ui_blocking = true
		pregame_view.sync_session(UIKit.dict(snap, "session"))
		return

	# In-game UI
	var entered := pregame_view.visible
	if not $WorldStage.visible:
		$WorldStage.visible = true
	if pregame_view.visible:
		pregame_view.visible = false
		UIKit.mark_dirty()
	if not outer_hud.visible:
		outer_hud.visible = true
		UIKit.mark_dirty()

	# Server-pushed auto-open sheet rules (mirrors `main.tsx` 1:1)
	var has_shop := UIKit.has_dict(snap, "shop")
	var has_storage := UIKit.b(UIKit.dict(snap, "storage"), "open")
	# 欧冶子's window, or his older 强化 question: both need the box on screen.
	var has_workshop := UIKit.b(UIKit.dict(snap, "workshop"), "atSmith")
	var has_trade := _trade_active()
	var has_vending_buyer := UIKit.b(UIKit.dict(snap, "vending"), "buyerOpen")

	if has_shop and not prev_has_shop:
		set_active_sheet("shop")
	elif not has_shop and prev_has_shop and active_sheet == "shop":
		set_active_sheet("")

	if has_storage and not prev_has_storage:
		set_active_sheet("storage")
	elif not has_storage and prev_has_storage and active_sheet == "storage":
		set_active_sheet("")

	if has_workshop and not prev_has_workshop:
		set_active_sheet("craft")
	if has_trade and not prev_has_trade:
		set_active_sheet("social")
	elif not has_trade and prev_has_trade and secondary_sheets.social_tab == "trade" and active_sheet in ["social", "guild"]:
		set_active_sheet("")
	if has_vending_buyer and not prev_has_vending_buyer:
		set_active_sheet("vending")

	# A 秘境卷轴 or 天兽令 used from the bag opens its page.
	var v3_hud := UIKit.dict(snap, "v3Hud")
	var open_count := UIKit.i(v3_hud, "openCount")
	if open_count != v3_open_count:
		v3_open_count = open_count
		if UIKit.s(v3_hud, "openSheet") != "":
			set_active_sheet(UIKit.s(v3_hud, "openSheet"))

	prev_has_shop = has_shop
	prev_has_storage = has_storage
	prev_has_workshop = has_workshop
	prev_has_trade = has_trade
	prev_has_vending_buyer = has_vending_buyer

	if delta_d.has("settings"):
		Engine.max_fps = UIKit.i(UIKit.dict(snap, "settings"), "frameCap", 60)
	if entered or delta_d.has("settings"):
		_apply_look(UIKit.dict(snap, "settings"))

	started = Time.get_ticks_usec()
	outer_hud.sync_hud(snap, active_sheet, delta_d)
	_note_cost("hud.sync", started)
	if delta_d.has("hud"):
		message_strip.sync(UIKit.dict(UIKit.dict(snap, "hud"), "log"), active_sheet != "" or exit_menu.visible)
	if delta_d.has("playerMenu"):
		player_menu.sync(UIKit.dict(snap, "playerMenu"))

	if _delta_affects_sheet(active_sheet, delta_d):
		sheet_needs_rebuild = true
	_sync_sheet_layers()
	_sync_dialogue_and_prompt()
	_sync_ui_blocking()

## What 系统设置 changes on screen. Out of the world the pages keep 100%.
func _apply_look(st: Dictionary) -> void:
	var look := UIKit.dict(st, "look")
	outer_hud.apply_look(look)
	chat_drawer.single_line = UIKit.b(look, "singleLineChat", true)
	_set_ui_scale(UIKit.i(st, "uiScale", 100) / 100.0)

func _set_ui_scale(factor: float) -> void:
	if is_equal_approx($WorldStage.ui_scale, factor):
		return
	get_window().content_scale_factor = factor
	$WorldStage.ui_scale = factor
	UIKit.mark_dirty()

func _on_exit_chosen(id: String) -> void:
	match id:
		"settings":
			set_active_sheet("settings")
		"login", "quit":
			UIKit.act("logout", id)

func _delta_affects_sheet(sheet_id: String, delta_d: Dictionary) -> bool:
	if sheet_id == "":
		return false
	match sheet_id:
		"chat":
			return delta_d.has("chat")
		"tasks":
			return delta_d.has("tasks")
		"character":
			return delta_d.has("character") or delta_d.has("hero")
		"skills":
			return delta_d.has("skills") or delta_d.has("quickSkills") or delta_d.has("skillCooldowns")
		"bag":
			return delta_d.has("bag") or delta_d.has("equip") or delta_d.has("quickItems") or delta_d.has("character") or delta_d.has("shop") or delta_d.has("craft")
		"craft":
			if delta_d.has("v3Page"):
				return true
			match UIKit.s(UIKit.dict(snap, "v3Page"), "tab"):
				"make":
					return delta_d.has("craft") or delta_d.has("bag") or delta_d.has("equip")
				"recycle":
					return delta_d.has("recycle")
			return false
		"filter", "farm", "altar":
			return delta_d.has("v3Page") or (active_sheet == "filter" and delta_d.has("bag"))
		"map":
			# Both can arrive together while the character walks.
			if delta_d.has("guide"):
				secondary_sheets.sync_map_guide(snap)
			return delta_d.has("minimap") and not secondary_sheets.sync_map_live(snap)
		"shop":
			return delta_d.has("shop") or delta_d.has("bag") or delta_d.has("equip")
		"storage":
			return delta_d.has("storage") or delta_d.has("bag")
		"social", "guild":
			return delta_d.has("social") or delta_d.has("bag")
		"vending":
			return delta_d.has("vending") or delta_d.has("bag")
		"activity":
			return delta_d.has("activity")
		"mail":
			return delta_d.has("mailbox")
		"assistant":
			if delta_d.has("assistant") or delta_d.has("quickSkills"):
				return not utility_sheets.assistant.sync_live(snap)
			return false
		"ranking":
			return delta_d.has("ranking")
		"log":
			return delta_d.has("playerLog")
		"settings":
			return delta_d.has("settings")
		"guide":
			return false
		"feedback":
			return delta_d.has("feedback") and not utility_sheets.feedback.sync_live(snap)
	return true

func _sync_sheet_layers(force: bool = false) -> void:
	if active_sheet == "chat":
		UIKit.clear_children(sheet_host, true)
		var was_vis := chat_drawer.visible
		chat_drawer.visible = true
		if force or not was_vis or not _is_ui_pointer_busy():
			chat_drawer.sync_chat(UIKit.dict(snap, "chat"))
		sheet_needs_rebuild = false
		return

	if chat_drawer.visible:
		chat_drawer.visible = false
		UIKit.mark_dirty()

	if active_sheet == "":
		if sheet_host.get_child_count() > 0:
			UIKit.clear_children(sheet_host, true)
		last_built_sheet = ""
		sheet_needs_rebuild = false
		return

	if not sheet_needs_rebuild:
		return
	if (
		not force
		and sheet_host.get_child_count() > 0
		and last_built_sheet == active_sheet
		and _is_ui_pointer_busy()
	):
		return
	sheet_needs_rebuild = false
	last_built_sheet = active_sheet

	# 地图 and 仙侣助手 keep their lists in place themselves.
	var kept := {} if active_sheet in ["map", "assistant"] else UIKit.kept_scrolls(sheet_host)
	var close_cb := func() -> void: set_active_sheet("")
	var open_cb := func(s: String) -> void: set_active_sheet(s)
	var rerender_cb := func() -> void: rerender_active_sheet()

	match active_sheet:
		"tasks":
			primary_sheets.build_tasks(sheet_host, snap, close_cb, rerender_cb)
		"character":
			primary_sheets.build_character(sheet_host, snap, close_cb, open_cb)
		"skills":
			primary_sheets.build_skills(sheet_host, snap, close_cb, rerender_cb)
		"bag":
			primary_sheets.build_bag(sheet_host, snap, close_cb, open_cb, rerender_cb)
		"craft":
			secondary_sheets.build_craft(sheet_host, snap, close_cb, open_cb, rerender_cb)
		"filter", "farm", "altar":
			var page := v3_page.build(sheet_host, snap, active_sheet, close_cb, open_cb)
			v3_page.fill(page["body"], page["page"])
		"map":
			secondary_sheets.build_map_search(sheet_host, snap, bridge, close_cb, rerender_cb)
		"shop":
			if UIKit.has_dict(snap, "shop"):
				secondary_sheets.build_shop(sheet_host, snap, close_cb, rerender_cb, open_cb)
			else:
				UIKit.clear_children(sheet_host)
		"storage":
			secondary_sheets.build_storage(sheet_host, snap, close_cb, rerender_cb)
		"social", "guild":
			secondary_sheets.build_social(
				sheet_host,
				snap,
				"guild" if active_sheet == "guild" else "team",
				open_cb,
				close_cb,
				rerender_cb
			)
		"vending":
			secondary_sheets.build_vending(sheet_host, snap, open_cb, close_cb, rerender_cb)
		"activity", "mail", "assistant", "ranking", "log", "settings", "feedback", "guide":
			utility_sheets.build_utility(sheet_host, active_sheet, snap, close_cb)
	if not kept.is_empty():
		UIKit.restore_scrolls(sheet_host, kept)

## The free part of the open window's title row.
func _title_gap() -> Control:
	if exit_menu.visible:
		return exit_menu.strip_gap
	var host: Control = chat_drawer if active_sheet == "chat" else sheet_host
	if active_sheet == "" or host.get_child_count() == 0 or not host.get_child(0).has_meta("title_gap"):
		return null
	return host.get_child(0).get_meta("title_gap")

func _sync_dialogue_and_prompt() -> void:
	if UIKit.has_dict(snap, "convo"):
		var convo := UIKit.dict(snap, "convo")
		var csig := JSON.stringify(convo)
		if csig != last_convo_sig:
			last_convo_sig = csig
			secondary_sheets.build_dialogue(dialogue_host, convo)
	elif last_convo_sig != "":
		last_convo_sig = ""
		UIKit.clear_children(dialogue_host, true)

	if UIKit.has_dict(snap, "prompt"):
		var pr := UIKit.dict(snap, "prompt")
		var psig := JSON.stringify(pr)
		if psig != last_prompt_sig:
			last_prompt_sig = psig
			utility_sheets.build_prompt(prompt_host, pr)
	elif last_prompt_sig != "":
		last_prompt_sig = ""
		utility_sheets.forget_prompt()
		UIKit.clear_children(prompt_host, true)

## E2E without a device: one finger from (x0, y0) to (x1, y1) in `ms`, through
## the engine's own input like a finger on the glass.
func _sim_swipe(v: PackedFloat64Array) -> void:
	if v.size() < 5:
		return
	var from := Vector2(v[0], v[1])
	var to := Vector2(v[2], v[3])
	var press := InputEventScreenTouch.new()
	press.pressed = true
	press.position = from
	Input.parse_input_event(press)
	var began := Time.get_ticks_msec()
	var last := from
	while true:
		await get_tree().process_frame
		var part := minf(1.0, (Time.get_ticks_msec() - began) / maxf(1.0, v[4]))
		var at := from.lerp(to, part)
		if at != last:
			var drag := InputEventScreenDrag.new()
			drag.position = at
			drag.relative = at - last
			Input.parse_input_event(drag)
			last = at
		if part >= 1.0:
			break
	var release := InputEventScreenTouch.new()
	release.position = to
	Input.parse_input_event(release)

func _apply_pending_input_fills() -> void:
	var fills: Array = bridge.take_input_fills()
	if fills.is_empty():
		return
	for item in fills:
		if typeof(item) != TYPE_DICTIONARY:
			continue
		var d: Dictionary = item
		var hud_id := UIKit.s(d, "hudId")
		var val := UIKit.s(d, "value")
		if hud_id == "chat.send_ch":
			chat_drawer.set_send_channel(val.to_int())
			if active_sheet == "chat":
				chat_drawer.sync_chat(UIKit.dict(snap, "chat"))
			continue
		if hud_id == "ui.sim_swipe":
			_sim_swipe(val.split_floats(","))
			continue
		if hud_id == "world.sim_pinch":
			var parts := val.split(",")
			if parts.size() >= 2:
				var d0 := maxf(20.0, parts[0].to_float())
				var d1 := maxf(20.0, parts[1].to_float())
				var center := get_viewport().get_visible_rect().size * 0.5
				var vp := get_viewport()
				var t0_dn := InputEventScreenTouch.new()
				t0_dn.index = 0
				t0_dn.pressed = true
				t0_dn.position = center - Vector2(d0 * 0.5, 0.0)
				vp.push_input(t0_dn)
				var t1_dn := InputEventScreenTouch.new()
				t1_dn.index = 1
				t1_dn.pressed = true
				t1_dn.position = center + Vector2(d0 * 0.5, 0.0)
				vp.push_input(t1_dn)
				var dr0 := InputEventScreenDrag.new()
				dr0.index = 0
				dr0.position = center - Vector2(d1 * 0.5, 0.0)
				vp.push_input(dr0)
				var dr1 := InputEventScreenDrag.new()
				dr1.index = 1
				dr1.position = center + Vector2(d1 * 0.5, 0.0)
				vp.push_input(dr1)
				var t0_up := InputEventScreenTouch.new()
				t0_up.index = 0
				t0_up.pressed = false
				t0_up.position = dr0.position
				vp.push_input(t0_up)
				var t1_up := InputEventScreenTouch.new()
				t1_up.index = 1
				t1_up.pressed = false
				t1_up.position = dr1.position
				vp.push_input(t1_up)
			continue
		var ctrl_v: Variant = UIKit.input_controls.get(hud_id, null)
		if ctrl_v == null or not is_instance_valid(ctrl_v):
			# Fallback for pregame login/create fields before or across rebuilds
			if hud_id == "login.account":
				UIKit.act("session_account", val)
			elif hud_id == "login.password":
				UIKit.act("session_password", val)
			elif hud_id == "create.name":
				UIKit.act("session_char_name", val)
			elif hud_id == "delete.input":
				UIKit.act("session_delete_name", val)
			continue
		if ctrl_v is LineEdit:
			var le := ctrl_v as LineEdit
			le.text = val
			le.text_changed.emit(val)
		elif ctrl_v is TextEdit:
			var te := ctrl_v as TextEdit
			te.text = val
			te.text_changed.emit()

func _handle_back() -> bool:
	if snap.is_empty():
		return false
	if not UIKit.b(snap, "inGame", false):
		var sess := UIKit.dict(snap, "session")
		if sess.get("deletePrompt") != null:  # the name typed so far, a text
			UIKit.act("session_delete_cancel")
			return true
		var scr := UIKit.s(sess, "screen")
		if scr == "login" and RegisterCard.is_open(sess):
			UIKit.act("session_register_close")
			return true
		if scr == "create":
			UIKit.act("session_back_select")
			return true
		if scr == "select":
			UIKit.act("session_back_login")
			return true
		return false

	# First of all: a key that waits for a place is what the player does now. A
	# question or a dialogue that comes up meanwhile ends the waiting itself.
	if outer_hud.aim.armed:
		outer_hud.aim.cancel()
		return true
	if UIKit.has_dict(snap, "prompt"):
		var asked := UIKit.dict(snap, "prompt")
		if UIKit.s(asked, "kind") == "server_invite":
			UIKit.act("prompt_decide", "%s:%s" % [UIKit.s(asked, "subKind"), UIKit.s(asked, "target")], 0)
		else:
			UIKit.act("modal_cancel")
		return true
	if UIKit.has_dict(snap, "convo"):
		UIKit.act("dialogue_close")
		return true
	if exit_menu.visible:
		exit_menu.close()
		return true
	if player_menu.visible:
		player_menu.close()
		return true
	if active_sheet != "":
		if active_sheet == "bag" and UIKit.has_dict(snap, "shop"):
			set_active_sheet("shop")
			return true
		if active_sheet == "shop":
			UIKit.act("shop_close")
		elif active_sheet == "storage":
			UIKit.act("storage_close")
		elif active_sheet == "vending":
			UIKit.act("vending_close")
		elif active_sheet == "craft":
			secondary_sheets.craft.leave(snap)
		elif active_sheet == "assistant":
			if utility_sheets.assistant.handle_back():
				return true
		set_active_sheet("")
		return true
	if outer_hud.layout_editing:
		outer_hud.cancel_layout_edit()
		return true
	if outer_hud.more_open:
		outer_hud.set_more_open(false)
		return true
	# Nothing left to close: what leaving can mean, as Esc on the desktop.
	exit_menu.open()
	return true
