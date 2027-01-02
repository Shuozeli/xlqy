class_name SkillWheel
extends Control
## The bottom-right combat wheel: one large round 攻击 key in the corner, the
## four quick-skill keys of the current page on an arc around it, and two
## small round keys (换目标, page 1/3) left of them. 切换 puts the window keys in
## the place of all of these (`set_menu_open`). Cooldowns are
## circular sweeps (`RoundButton`). Every key is a direct child placed by
## position, so the layout editor can move each one on its own.

signal open_skills_requested()

const WHEEL_SIZE := Vector2(420, 330)
const ATTACK_D := 110.0
const SKILL_D := 70.0
const SMALL_D := 50.0
## Attack centre, from the wheel's bottom-right corner.
const ATTACK_INSET := Vector2(81, 69)
const SKILL_RADIUS := 106.0
## Arc angles in degrees, screen space (180 = left, 270 = straight up).
const SKILL_ANGLES := [160.0, 202.0, 244.0, 286.0]
const CYCLE_AT := Vector2(164, 302)
const PAGE_AT := Vector2(176, 212)
## Compact toggle pill beside the skill arc & attack cluster (clear of all round keys).
const CYCLE_MODE_AT := Vector2(210, 146)
const CYCLE_MODE_SIZE := Vector2(72, 40)
const ATTACK_HOLD_INTERVAL := 0.28
const PREFS_PATH := "user://hud_prefs.cfg"
const PREFS_SECTION := "combat"
const PREFS_KEY_CYCLE := "attack_skill_cycle"
## F1-F10, four to a page.
const SLOTS := 10
const PAGES := 3

var skill_page: int = 0
var attack_btn: RoundButton = null
var attack_cycle_btn: Button = null
var skill_btns: Array[RoundButton] = []
var page_btn: RoundButton = null
var cycle_btn: RoundButton = null
var last_quick: Array = []
var menu_open := false
var skill_cycle_on := false
var _attack_held := false
var _attack_fired_on_down := false
var _attack_hold_cd := 0.0

func _init() -> void:
	mouse_filter = Control.MOUSE_FILTER_IGNORE

static func arc_point(center: Vector2, radius: float, deg: float) -> Vector2:
	var a := deg_to_rad(deg)
	return center + Vector2(cos(a), sin(a)) * radius

func attack_center() -> Vector2:
	return WHEEL_SIZE - ATTACK_INSET

func build() -> void:
	var ac := attack_center()

	skill_btns.clear()
	for ai in range(4):
		var sb := RoundButton.new().setup(SKILL_D, "＋\nF%d" % (ai + 1), "hud.skill.%d" % ai, false, 14)
		sb.set_center(arc_point(ac, SKILL_RADIUS, SKILL_ANGLES[ai]))
		var cap_ai := ai
		sb.pressed.connect(func() -> void:
			var slot_idx := skill_page * 4 + cap_ai
			if sb.get_meta("has_skill", false):
				UIKit.act("quick_skill", "", slot_idx)
			else:
				open_skills_requested.emit()
		)
		add_child(sb)
		skill_btns.append(sb)

	cycle_btn = RoundButton.new().setup(SMALL_D, "", "hud.cycle_target", false, 18).with_glyph("aim")
	cycle_btn.set_center(CYCLE_AT)
	cycle_btn.pressed.connect(func() -> void: UIKit.act("cycle_target"))
	add_child(cycle_btn)

	page_btn = RoundButton.new().setup(SMALL_D, "1/3", "hud.skill_page", false, 14)
	page_btn.set_center(PAGE_AT)
	page_btn.pressed.connect(func() -> void:
		skill_page = (skill_page + 1) % PAGES
		sync_skills(last_quick)
		UIKit.mark_dirty()
	)
	add_child(page_btn)

	attack_btn = RoundButton.new().setup(ATTACK_D, "攻击", "hud.attack", true, 17).with_glyph("swords")
	attack_btn.set_center(ac)
	attack_btn.button_down.connect(_on_attack_down)
	attack_btn.button_up.connect(_on_attack_up)
	attack_btn.pressed.connect(_on_attack_pressed)
	add_child(attack_btn)

	attack_cycle_btn = UIKit.btn("连招", "hud.attack_cycle", "subtle", 13, CYCLE_MODE_SIZE.y)
	attack_cycle_btn.custom_minimum_size = CYCLE_MODE_SIZE
	attack_cycle_btn.size = CYCLE_MODE_SIZE
	attack_cycle_btn.position = CYCLE_MODE_AT - CYCLE_MODE_SIZE * 0.5
	attack_cycle_btn.pressed.connect(_toggle_skill_cycle)
	add_child(attack_cycle_btn)

	skill_cycle_on = _load_skill_cycle_pref()
	_sync_cycle_visuals()
	UIKit.act("set_attack_cycle", "", 1 if skill_cycle_on else 0)

func _load_skill_cycle_pref() -> bool:
	var cfg := ConfigFile.new()
	if cfg.load(PREFS_PATH) != OK:
		return false
	return bool(cfg.get_value(PREFS_SECTION, PREFS_KEY_CYCLE, false))

func _save_skill_cycle_pref(enabled: bool) -> void:
	var cfg := ConfigFile.new()
	cfg.load(PREFS_PATH)
	cfg.set_value(PREFS_SECTION, PREFS_KEY_CYCLE, enabled)
	cfg.save(PREFS_PATH)

func _toggle_skill_cycle() -> void:
	skill_cycle_on = not skill_cycle_on
	if not skill_cycle_on:
		_attack_held = false
		_attack_fired_on_down = false
	_save_skill_cycle_pref(skill_cycle_on)
	_sync_cycle_visuals()
	UIKit.act("set_attack_cycle", "", 1 if skill_cycle_on else 0)
	UIKit.mark_dirty()

func _sync_cycle_visuals() -> void:
	if attack_cycle_btn != null:
		if skill_cycle_on:
			attack_cycle_btn.text = "连招·开"
			UIKit.apply_btn_style(
				attack_cycle_btn,
				Color(0.10, 0.42, 0.31, 0.97),
				UIKit.COL_JADE,
				Color(0.92, 1.0, 0.95),
				18,
				8,
				5
			)
		else:
			attack_cycle_btn.text = "连招"
			UIKit.apply_btn_style(
				attack_cycle_btn,
				Color(0.10, 0.13, 0.19, 0.90),
				UIKit.COL_GOLD_DIM,
				UIKit.COL_MUTED,
				18,
				8,
				5
			)
	if attack_btn != null:
		attack_btn.text = "连招" if skill_cycle_on else "攻击"
		attack_btn.accent_jade = skill_cycle_on
		attack_btn.queue_redraw()

func _on_attack_down() -> void:
	if not skill_cycle_on:
		_attack_held = false
		_attack_fired_on_down = false
		return
	_attack_held = true
	_attack_fired_on_down = true
	_attack_hold_cd = ATTACK_HOLD_INTERVAL
	UIKit.act("attack")

func _on_attack_up() -> void:
	_attack_held = false

func _on_attack_pressed() -> void:
	if _attack_fired_on_down:
		_attack_fired_on_down = false
		return
	UIKit.act("attack")

func _process(delta: float) -> void:
	if not _attack_held:
		return
	if not skill_cycle_on or menu_open or attack_btn == null or not attack_btn.is_visible_in_tree():
		_attack_held = false
		return
	_attack_hold_cd -= delta
	if _attack_hold_cd <= 0.0:
		_attack_hold_cd = ATTACK_HOLD_INTERVAL
		UIKit.act("attack")

## The window keys are up: no combat key shows.
func set_menu_open(v: bool) -> void:
	menu_open = v
	if v:
		_attack_held = false
	for key in [attack_btn, attack_cycle_btn, cycle_btn, page_btn]:
		key.visible = not v
	sync_skills(last_quick)

## Movable keys for the layout editor: name -> Control.
func movables() -> Dictionary:
	var out := {
		"attack": attack_btn,
		"attack_cycle": attack_cycle_btn,
		"cycle_target": cycle_btn,
		"skill_page": page_btn,
	}
	for ai in range(skill_btns.size()):
		out["skill.%d" % ai] = skill_btns[ai]
	return out

## Refresh the four keys of the current page from `quickSkills` (10 slots).
func sync_skills(q_skills: Array) -> void:
	last_quick = q_skills
	var page_off := skill_page * 4
	page_btn.text = "%d/%d" % [skill_page + 1, PAGES]
	page_btn.queue_redraw()
	for ai in range(skill_btns.size()):
		var s_idx := page_off + ai
		var sb := skill_btns[ai]
		sb.visible = s_idx < SLOTS and not menu_open
		if not sb.visible:
			continue
		var sk_v: Variant = q_skills[s_idx] if s_idx < q_skills.size() else null
		if typeof(sk_v) == TYPE_DICTIONARY:
			var sk: Dictionary = sk_v
			var cd := UIKit.i(sk, "cd", 0)
			sb.set_meta("has_skill", true)
			sb.text = "%s\n%s" % [UIKit.s(sk, "name").substr(0, 2), ("%ds" % cd) if cd > 0 else "F%d" % (s_idx + 1)]
			sb.set_cooldown(cd, UIKit.i(sk, "cdMax", cd))
			sb.show_icon(UIKit.s(sk, "icon", UIKit.s(sk, "id")))
		else:
			sb.set_meta("has_skill", false)
			sb.text = "＋\nF%d" % (s_idx + 1)
			sb.set_cooldown(0, 0)
			sb.show_icon("")
		sb.queue_redraw()
