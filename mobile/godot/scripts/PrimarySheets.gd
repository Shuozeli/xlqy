class_name PrimarySheets
extends RefCounted

## 背包, 百宝囊 and 属性 are one window with three tabs.
const HERO_TABS := [
	{"id": "go.bag", "label": "背包"},
	{"id": "go.vault", "label": "百宝囊"},
	{"id": "go.character", "label": "属性"},
]

var tasks := TasksSheet.new()
var skills := SkillsSheet.new()
var bag := BagSheet.new()
var vault := V3Page.new()

func on_open_sheet(sheet_id: String) -> void:
	match sheet_id:
		"tasks":
			tasks.open()
		"skills":
			skills.open()
		"bag":
			bag.open()

static func _hero_tab(on_open_sheet: Callable) -> Callable:
	return func(tid: String) -> void: on_open_sheet.call(tid.trim_prefix("go."))

static func stat_grid(rows: Array, hud_id: String = "") -> GridContainer:
	return CharacterSheet.stat_grid(rows, hud_id)

func build_tasks(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	tasks.build(host, snap, on_close, rerender)

## The bag of 3.0: what monsters drop goes there, without a limit.
func build_vault(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable) -> void:
	var sh := vault.build(host, snap, "vault", on_close, on_open_sheet, HERO_TABS, "go.vault", _hero_tab(on_open_sheet))
	vault.fill(sh["body"], sh["page"])

func build_character(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable) -> void:
	CharacterSheet.build(host, snap, HERO_TABS, _hero_tab(on_open_sheet), on_close)

func build_skills(host: Control, snap: Dictionary, on_close: Callable, rerender: Callable) -> void:
	skills.build(host, snap, on_close, rerender)

func build_bag(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable, rerender: Callable) -> void:
	bag.build(host, snap, HERO_TABS, on_close, on_open_sheet, rerender)
