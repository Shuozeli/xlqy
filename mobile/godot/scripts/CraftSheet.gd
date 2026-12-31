class_name CraftSheet
extends RefCounted

## The 工坊 sheet. Its tabs and most of its pages come from the shared core
## (`v3_pages/workshop.rs`); 制造, the 21 operations of 生活技能, and 回收 of
## the ordinary bag are drawn here.

var make := CraftMakePage.new()
var page := V3Page.new()

func open() -> void:
	make.open()

func build(host: Control, snap: Dictionary, on_close: Callable, on_open_sheet: Callable, rerender: Callable) -> void:
	var close := func() -> void:
		leave(snap)
		on_close.call()
	var sh := page.build(host, snap, "craft", close, on_open_sheet)
	var body: VBoxContainer = sh["body"]
	match UIKit.s(sh["page"], "tab"):
		"make":
			make.build(body, snap, func() -> void: UIKit.act("v3_tab", "inlay"), rerender)
		"recycle":
			_build_recycle(body, UIKit.dict(snap, "recycle"))
		_:
			page.fill(body, sh["page"])

## Ends what the sheet opened on the server. The box empties itself once the
## sheet is gone (`craft_sheet.rs`).
func leave(snap: Dictionary) -> void:
	if UIKit.b(UIKit.dict(snap, "workshop"), "open"):
		UIKit.act("workshop_close")
	if UIKit.has_dict(snap, "recycle"):
		UIKit.act("recycle_close")

func _build_recycle(body: VBoxContainer, recycle: Dictionary) -> void:
	body.add_child(UIKit.label("一键回收：勾选要回收的品级（凡器不回收；已绑定、强化、镶嵌过的自动跳过）", 14, UIKit.COL_GOLD))
	var mask := UIKit.i(recycle, "classMask", 3)
	var counts := UIKit.arr(recycle, "counts")
	var q_names := ["法器(绿)", "宝器(蓝)", "仙器(紫)", "神器(金)"]
	var m_row := HBoxContainer.new()
	m_row.add_theme_constant_override("separation", 8)
	body.add_child(m_row)
	for bit in range(4):
		var chk := ((mask & (1 << bit)) != 0)
		var cnt := int(counts[bit]) if bit < counts.size() else 0
		var mb := UIKit.btn("%s %s (%d件)" % ["☑" if chk else "☐", q_names[bit], cnt], "craft.recycle_mask.%d" % bit, "active" if chk else "default", 13, 44.0)
		mb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var cap_bit := bit
		mb.pressed.connect(func() -> void: UIKit.act("recycle_toggle", "", cap_bit))
		m_row.add_child(mb)

	body.add_child(UIKit.wrap_label(
		"预计可回收 %d 件装备，获得 %d 钱、元神 %d  %s" % [
			UIKit.i(recycle, "previewItems"),
			UIKit.i(recycle, "previewGold"),
			UIKit.i(recycle, "previewNumen"),
			UIKit.s(recycle, "message"),
		],
		13,
		UIKit.COL_TEXT
	))
	body.add_child(UIKit.wrap_label(
		"每件得：" + "\n".join(UIKit.arr(recycle, "rewards")), 12, UIKit.COL_MUTED, "craft.recycle.rewards"
	))
	var caps: Array = []
	for cap_v in UIKit.arr(recycle, "caps"):
		caps.append("%s %d/%d" % [str(cap_v[0]), int(cap_v[1]), int(cap_v[2])])
	if not caps.is_empty():
		body.add_child(UIKit.wrap_label("今天已得：" + "  ·  ".join(caps), 12, UIKit.COL_JADE, "craft.recycle.caps"))
	_build_auto_recycle(body, UIKit.dict(recycle, "auto"))
	body.add_child(UIKit.wrap_label(
		"一键分解不看上面的勾选：凡器到仙器全部分解成材料，现在可分解 %d 件。" % UIKit.i(recycle, "decomposeItems"),
		13,
		UIKit.COL_DANGER
	))
	var sp := Control.new()
	sp.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(sp)
	var bot := HBoxContainer.new()
	bot.alignment = BoxContainer.ALIGNMENT_END
	bot.add_theme_constant_override("separation", 10)
	body.add_child(bot)
	var dec_b := UIKit.btn("一键分解（%d件）" % UIKit.i(recycle, "decomposeItems"), "craft.decompose_exec", "jade", 13, 40.0)
	dec_b.disabled = not UIKit.b(recycle, "canDecompose")
	dec_b.pressed.connect(func() -> void: UIKit.act("recycle_decompose"))
	var rec_b := UIKit.btn("一键回收（%d件）" % UIKit.i(recycle, "previewItems"), "craft.recycle_exec", "gold", 13, 40.0)
	rec_b.disabled = not UIKit.b(recycle, "canRecycle")
	rec_b.pressed.connect(func() -> void: UIKit.act("recycle_exec"))
	bot.add_child(dec_b)
	bot.add_child(rec_b)

## 自动回收: new drops the server takes apart by itself. 等级 0 is no limit.
func _build_auto_recycle(body: Control, auto: Dictionary) -> void:
	if auto.is_empty():
		return
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 6)
	body.add_child(row)
	var on := UIKit.b(auto, "enabled")
	var sw := UIKit.btn("%s 自动分解" % ("☑" if on else "☐"), "craft.auto_recycle", "active" if on else "default", 13, 42.0)
	sw.pressed.connect(func() -> void: UIKit.act("recycle_auto", "on", 0 if on else 1))
	row.add_child(sw)
	var level := UIKit.i(auto, "maxLevel")
	var down := UIKit.btn("－", "craft.auto_recycle.down", "default", 15, 42.0)
	down.custom_minimum_size = Vector2(42, 42)
	down.pressed.connect(func() -> void: UIKit.act("recycle_auto", "level", maxi(0, level - 5)))
	row.add_child(down)
	row.add_child(UIKit.label("等级不限" if level == 0 else "%d 级以下" % level, 13, UIKit.COL_TEXT, "craft.auto_recycle.level"))
	var up := UIKit.btn("＋", "craft.auto_recycle.up", "default", 15, 42.0)
	up.custom_minimum_size = Vector2(42, 42)
	up.pressed.connect(func() -> void: UIKit.act("recycle_auto", "level", mini(120, level + 5)))
	row.add_child(up)
	var mask := UIKit.i(auto, "classMask")
	var names := ["凡器", "法器", "宝器", "仙器"]
	for bit in range(names.size()):
		var picked := (mask & (1 << bit)) != 0
		var b := UIKit.btn("%s %s" % ["☑" if picked else "☐", names[bit]], "craft.auto_recycle.class.%d" % bit, "active" if picked else "default", 13, 42.0)
		b.pressed.connect(func() -> void: UIKit.act("recycle_auto", "class", bit))
		row.add_child(b)
