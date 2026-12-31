extends Node2D

var bridge: Node = null:
	set(value):
		bridge = value
		_sync_vfx_halo_params()
var world_font: Font = null
var ui_blocking: bool = true
## This press has just closed the player menu and means nothing to the world.
var skip_press := false
## 界面缩放 (1.0 = 100%). The world keeps its size: this node undoes the scale.
var ui_scale: float = 1.0:
	set(value):
		ui_scale = value
		scale = Vector2.ONE / value

var active_touches: Dictionary = {}
var pinch_active: bool = false
var pinch_start_dist: float = 0.0
var pinch_start_zoom: float = 1.0
var pinch_cooldown_until_ms: int = 0

## Skill VFX layer with 3.0.8 alpha-halo removal shader (`vfx_halo.gdshader`).
## Strictly for skill VFX sprites — never applied to actors, terrain, or UI.
var _vfx := Node2D.new()
## The titles over the heads, after everything else in the world.
var _titles := Node2D.new()

func _ready() -> void:
	_vfx.name = "VfxLayer"
	_vfx.material = VfxHalo.material()
	_vfx.draw.connect(func() -> void:
		if bridge != null:
			bridge.draw_world_vfx(_vfx))
	add_child(_vfx)
	_sync_vfx_halo_params()
	_titles.material = TitleLetters.material()
	_titles.draw.connect(func() -> void:
		if bridge != null:
			bridge.draw_world_titles(_titles))
	add_child(_titles)

func _sync_vfx_halo_params() -> void:
	if bridge != null and bridge.has_method("vfx_halo_params"):
		var params: Vector2 = bridge.vfx_halo_params()
		VfxHalo.apply_params(params.x, params.y)

func _process(_delta: float) -> void:
	# Redraw 2D world at 60 FPS when visible in-game
	if visible:
		queue_redraw()
		_vfx.queue_redraw()
		_titles.queue_redraw()

func _draw() -> void:
	if bridge == null:
		return
	var vp_size: Vector2 = get_viewport_rect().size * ui_scale
	bridge.draw_world(self, vp_size.x, vp_size.y, world_font)

func _touch_pair_distance() -> float:
	var keys := active_touches.keys()
	if keys.size() < 2:
		return 0.0
	var p0: Vector2 = active_touches[keys[0]]
	var p1: Vector2 = active_touches[keys[1]]
	return p0.distance_to(p1)

func _unhandled_input(event: InputEvent) -> void:
	if bridge == null or ui_blocking or not visible:
		active_touches.clear()
		pinch_active = false
		return

	if event is InputEventMagnifyGesture:
		var mg := event as InputEventMagnifyGesture
		var cur_z: float = bridge.get_world_zoom()
		bridge.set_world_zoom(clampf(cur_z * mg.factor, 0.5, 2.0))
		pinch_cooldown_until_ms = Time.get_ticks_msec() + 180
		get_viewport().set_input_as_handled()
		return

	if event is InputEventScreenTouch:
		var st := event as InputEventScreenTouch
		if st.pressed:
			active_touches[st.index] = st.position
			if active_touches.size() >= 2:
				var d := _touch_pair_distance()
				if d >= 12.0:
					pinch_active = true
					pinch_start_dist = d
					pinch_start_zoom = bridge.get_world_zoom()
				pinch_cooldown_until_ms = Time.get_ticks_msec() + 220
				get_viewport().set_input_as_handled()
				return
		else:
			active_touches.erase(st.index)
			if pinch_active and active_touches.size() < 2:
				pinch_active = false
				pinch_cooldown_until_ms = Time.get_ticks_msec() + 220
				get_viewport().set_input_as_handled()
				return

	elif event is InputEventScreenDrag:
		var sd := event as InputEventScreenDrag
		if active_touches.has(sd.index):
			active_touches[sd.index] = sd.position
		if active_touches.size() >= 2:
			var cur_dist := _touch_pair_distance()
			if not pinch_active and cur_dist >= 12.0:
				pinch_active = true
				pinch_start_dist = cur_dist
				pinch_start_zoom = bridge.get_world_zoom()
			elif pinch_active and pinch_start_dist >= 12.0 and cur_dist >= 8.0:
				var next_zoom := clampf(pinch_start_zoom * (cur_dist / pinch_start_dist), 0.5, 2.0)
				bridge.set_world_zoom(next_zoom)
			pinch_cooldown_until_ms = Time.get_ticks_msec() + 220
			get_viewport().set_input_as_handled()
			return

	if event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.pressed and mb.button_index == MOUSE_BUTTON_LEFT:
			if pinch_active or active_touches.size() >= 2 or Time.get_ticks_msec() < pinch_cooldown_until_ms:
				get_viewport().set_input_as_handled()
				return
			if skip_press:
				get_viewport().set_input_as_handled()
				return
			var vp_size: Vector2 = get_viewport_rect().size * ui_scale
			var at := mb.position * ui_scale
			bridge.world_tap(at.x, at.y, vp_size.x, vp_size.y)
			get_viewport().set_input_as_handled()
