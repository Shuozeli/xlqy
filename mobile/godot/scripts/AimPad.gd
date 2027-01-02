class_name AimPad
extends Control
## Points a held key at a place in the world: what Ctrl, Shift, Alt and the
## right mouse button do on the desktop. Hold 攻击, a skill, 跳跃 or 指挥 for
## a moment, then tap the place; or slide from the key to the place and let go.
## A second tap on the key, 取消 or Back gives up. Covers the screen behind the
## HUD keys, and takes taps only while a key waits for its place.

const HOLD_SECS := 0.4
## A finger this far outside the key is aiming, not holding.
const RIM := 26.0
const JUMP_D := 60.0
const COMPANION_D := 56.0
## Key centres in the wheel's box, above 骑乘.
const JUMP_AT := Vector2(99, 236)
const COMPANION_AT := Vector2(99, 170)
const JUMP_SECS := 3
const HINTS := {
	"attack": "点目标或地面，强制攻击",
	"skill": "点目标或地面，施放技能",
	"jump": "点要跳到的地方",
	"companion": "点宠物要打的目标，或要去的地方",
}

var bridge: Node = null
var jump_btn: RoundButton = null
var companion_btn: RoundButton = null
var banner: PanelContainer = null
var hint: Label = null

var key: BaseButton = null
var kind := ""
var slot := 0
var armed := false
## The finger is still down since it touched the key.
var held := false
var held_since := 0
## ... and has been outside it: back on the key it gives up.
var left_key := false
var at := Vector2.INF
var serial := 0
var muted: BaseButton = null

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	set_anchors_and_offsets_preset(Control.PRESET_FULL_RECT)

## The two keys of this pad, the holds of the wheel's own keys and the hint.
func build(wheel: SkillWheel, host: Control) -> void:
	jump_btn = RoundButton.new().setup(JUMP_D, "跳跃", "hud.jump", false, 14).with_glyph("jump")
	jump_btn.set_center(JUMP_AT)
	jump_btn.pressed.connect(func() -> void: UIKit.act("jump"))
	wheel.add_child(jump_btn)
	watch(jump_btn, "jump")
	companion_btn = RoundButton.new().setup(COMPANION_D, "指挥", "hud.companion", false, 13).with_glyph("paw", "fox")
	companion_btn.set_center(COMPANION_AT)
	companion_btn.visible = false
	# An order always needs a place: one tap is enough to ask for it.
	companion_btn.pressed.connect(func() -> void: _arm(companion_btn, "companion", 0))
	wheel.add_child(companion_btn)
	watch(companion_btn, "companion")
	watch(wheel.attack_btn, "attack", func() -> int:
		return -1 if wheel.skill_cycle_on else 0)
	for index in range(wheel.skill_btns.size()):
		var skill := wheel.skill_btns[index]
		watch(skill, "skill", func() -> int:
			return wheel.skill_page * 4 + index if skill.get_meta("has_skill", false) else -1)

	banner = UIKit.card_panel(UIKit.COL_BG_DARK, UIKit.COL_GOLD, 8, 12, 6, "hud.aim")
	banner.anchor_left = 0.5
	banner.anchor_right = 0.5
	banner.offset_top = 150
	banner.grow_horizontal = Control.GROW_DIRECTION_BOTH
	banner.visible = false
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 12)
	hint = UIKit.label("", 15, UIKit.COL_GOLD)
	row.add_child(hint)
	var stop := UIKit.btn("取消", "hud.aim.cancel", "default", 14, 40.0)
	stop.pressed.connect(cancel)
	row.add_child(stop)
	banner.add_child(row)
	host.add_child(banner)

func sync(hud: Dictionary) -> void:
	if hud.is_empty():
		return
	jump_btn.set_cooldown(UIKit.i(hud, "jumpCd"), JUMP_SECS)
	var has_companion := UIKit.b(hud, "companion")
	if companion_btn.visible != has_companion:
		companion_btn.visible = has_companion
		if not has_companion and kind == "companion":
			cancel()
		UIKit.mark_dirty()

## Let `target` aim when it is held. `pick_slot` names the skill slot, or -1
## when the key has nothing to aim.
func watch(target: BaseButton, what: String, pick_slot: Callable = Callable()) -> void:
	target.gui_input.connect(func(ev: InputEvent) -> void:
		if ev is InputEventMouseButton and ev.button_index == MOUSE_BUTTON_LEFT:
			if ev.pressed:
				_press(target, what, pick_slot.call() if pick_slot.is_valid() else 0)
			else:
				_release(ev.global_position)
		elif ev is InputEventMouseMotion and held and target == key:
			at = ev.global_position
			if not _on_key(at):
				left_key = true
				if not armed:
					_arm(key, kind, slot)
			queue_redraw()
	)

func _press(target: BaseButton, what: String, picked: int) -> void:
	var again := armed and target == key
	cancel()
	if again:
		_mute(target)
		return
	if picked < 0 or target.disabled:
		return
	key = target
	kind = what
	slot = picked
	held = true
	held_since = Time.get_ticks_msec()
	left_key = false
	at = Vector2.INF
	serial += 1
	var mine := serial
	get_tree().create_timer(HOLD_SECS).timeout.connect(func() -> void:
		if serial == mine and held and not armed:
			_arm(key, kind, slot)
	)

func _release(point: Vector2) -> void:
	# On a slow frame the finger comes up before the timer is looked at.
	if held and not armed and Time.get_ticks_msec() - held_since >= int(HOLD_SECS * 1000.0):
		_arm(key, kind, slot)
	if muted != null:
		muted.set_deferred("disabled", false)
		muted = null
	if not held:
		return
	held = false
	if not armed:
		return
	if not _on_key(point):
		_fire(point)
	elif left_key:
		cancel()

## The press that armed the key must not count as a tap on it as well.
func _mute(target: BaseButton) -> void:
	muted = target
	target.disabled = true

func _arm(target: BaseButton, what: String, picked: int) -> void:
	key = target
	kind = what
	slot = picked
	armed = true
	if held:
		_mute(target)
	mouse_filter = Control.MOUSE_FILTER_STOP
	hint.text = HINTS[what]
	banner.visible = true
	queue_redraw()
	UIKit.mark_dirty()

func cancel() -> void:
	held = false
	if not armed:
		return
	armed = false
	at = Vector2.INF
	mouse_filter = Control.MOUSE_FILTER_IGNORE
	banner.visible = false
	queue_redraw()
	UIKit.mark_dirty()

func _fire(point: Vector2) -> void:
	if bridge != null:
		# The world is not scaled with the interface (`WorldStage.ui_scale`).
		var scale_by := get_window().content_scale_factor
		var view := get_viewport_rect().size * scale_by
		point *= scale_by
		bridge.world_aim(kind, slot, point.x, point.y, view.x, view.y)
	cancel()

func _on_key(point: Vector2) -> bool:
	var box := key.get_global_rect()
	return point.distance_to(box.get_center()) <= box.size.x * 0.5 + RIM

func _gui_input(ev: InputEvent) -> void:
	if not armed:
		return
	if ev is InputEventMouseButton and ev.button_index == MOUSE_BUTTON_LEFT:
		at = ev.global_position
		if ev.pressed:
			queue_redraw()
		else:
			_fire(at)
		accept_event()
	elif ev is InputEventMouseMotion and at != Vector2.INF:
		at = ev.global_position
		queue_redraw()

func _draw() -> void:
	if not armed:
		return
	var box := key.get_global_rect()
	draw_arc(box.get_center(), box.size.x * 0.5 + 5.0, 0.0, TAU, 48, UIKit.COL_GOLD, 3.0, true)
	if at == Vector2.INF or (held and _on_key(at)):
		return
	draw_arc(at, 30.0, 0.0, TAU, 40, Color(0, 0, 0, 0.6), 5.0, true)
	draw_arc(at, 30.0, 0.0, TAU, 40, UIKit.COL_GOLD, 2.5, true)
	for k in range(4):
		var way := Vector2.UP.rotated(PI * 0.5 * k)
		draw_line(at + way * 18.0, at + way * 42.0, UIKit.COL_GOLD, 2.5, true)
