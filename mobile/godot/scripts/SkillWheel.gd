class_name SkillWheel
extends Control
## The bottom-right combat wheel: one large round 攻击 key in the corner, the
## four quick-skill keys of the current page on an arc around it, and two
## small round keys (换目标 ⇄, page 1/3) on an outer arc. Cooldowns are
## circular sweeps (`RoundButton`). Every key is a direct child placed by
## position, so the layout editor can move each one on its own.

signal open_skills_requested()

const WHEEL_SIZE := Vector2(420, 330)
const ATTACK_D := 132.0
const SKILL_D := 78.0
const SMALL_D := 56.0
## Attack centre, from the wheel's bottom-right corner.
const ATTACK_INSET := Vector2(78, 78)
const SKILL_RADIUS := 166.0
const OUTER_RADIUS := 242.0
## Arc angles in degrees, screen space (180 = left, 270 = straight up).
const SKILL_ANGLES := [180.0, 210.0, 240.0, 270.0]
const CYCLE_ANGLE := 196.0
const PAGE_ANGLE := 254.0
## F1-F10, four to a page.
const SLOTS := 10
const PAGES := 3

var bridge: Node = null
var skill_page: int = 0
var attack_btn: RoundButton = null
var skill_btns: Array[RoundButton] = []
var page_btn: RoundButton = null
var cycle_btn: RoundButton = null
var last_quick: Array = []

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

	cycle_btn = RoundButton.new().setup(SMALL_D, "⇄", "hud.cycle_target", false, 18)
	cycle_btn.set_center(arc_point(ac, OUTER_RADIUS, CYCLE_ANGLE))
	cycle_btn.pressed.connect(func() -> void: UIKit.act("cycle_target"))
	add_child(cycle_btn)

	page_btn = RoundButton.new().setup(SMALL_D, "1/3", "hud.skill_page", false, 14)
	page_btn.set_center(arc_point(ac, OUTER_RADIUS, PAGE_ANGLE))
	page_btn.pressed.connect(func() -> void:
		skill_page = (skill_page + 1) % PAGES
		sync_skills(last_quick)
		UIKit.mark_dirty()
	)
	add_child(page_btn)

	attack_btn = RoundButton.new().setup(ATTACK_D, "攻击", "hud.attack", true, 24)
	attack_btn.set_center(ac)
	attack_btn.pressed.connect(func() -> void: UIKit.act("attack"))
	add_child(attack_btn)

## Movable keys for the layout editor: name -> Control.
func movables() -> Dictionary:
	var out := {
		"attack": attack_btn,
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
		sb.visible = s_idx < SLOTS
		if not sb.visible:
			continue
		var sk_v: Variant = q_skills[s_idx] if s_idx < q_skills.size() else null
		if typeof(sk_v) == TYPE_DICTIONARY:
			var sk: Dictionary = sk_v
			var cd := UIKit.i(sk, "cd", 0)
			sb.set_meta("has_skill", true)
			sb.text = "%s\n%s" % [UIKit.s(sk, "name").substr(0, 2), ("%ds" % cd) if cd > 0 else "F%d" % (s_idx + 1)]
			sb.set_cooldown(cd, UIKit.i(sk, "cdMax", cd))
			if bridge != null:
				var ic := UIKit.s(sk, "icon", UIKit.s(sk, "id"))
				sb.icon_tex = bridge.get_texture(ic) if ic != "" else null
		else:
			sb.set_meta("has_skill", false)
			sb.text = "＋\nF%d" % (s_idx + 1)
			sb.set_cooldown(0, 0)
			sb.icon_tex = null
		sb.queue_redraw()
