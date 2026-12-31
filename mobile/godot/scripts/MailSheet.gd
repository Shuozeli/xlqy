class_name MailSheet
extends RefCounted

## 飞鸽传书 · 邮箱 sheet.

static func build(host: Control, snap: Dictionary, on_close: Callable) -> void:
	var mb := UIKit.dict(snap, "mailbox")
	var sh := UIKit.make_sheet("sheet.mail", "飞鸽传书 · 邮箱", [], "", Callable(), on_close)
	host.add_child(sh["root"])

	var hr: HBoxContainer = sh["header_right"]
	var clm_all := UIKit.btn("一键领取", "mail.claim_all", "gold", 12, 30.0)
	clm_all.disabled = not UIKit.b(mb, "canClaimAll")
	clm_all.pressed.connect(func() -> void: UIKit.act("mail_claim_all"))
	hr.add_child(UIKit.label("待领取 %d · 未读 %d" % [UIKit.i(mb, "unclaimed"), UIKit.i(mb, "unread")], 13, UIKit.COL_GOLD, "mail.counts"))
	hr.add_child(clm_all)

	var del_rd := UIKit.btn("清理已读", "mail.del_read", "default", 12, 30.0)
	del_rd.disabled = not UIKit.b(mb, "canDeleteRead")
	del_rd.pressed.connect(func() -> void: UIKit.act("mail_del_read"))
	hr.add_child(del_rd)

	var gift := UIKit.btn("兑换礼包码", "mail.gift_code", "default", 12, 30.0)
	gift.pressed.connect(func() -> void: UIKit.act("mail_gift_code"))
	hr.add_child(gift)

	var body: VBoxContainer = sh["body"]
	if UIKit.s(mb, "notice") != "":
		body.add_child(UIKit.wrap_label(UIKit.s(mb, "notice"), 13, UIKit.COL_JADE, "mail.notice"))
	var split := HBoxContainer.new()
	split.add_theme_constant_override("separation", 12)
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(split)

	var left := PageKit.list("", 5, 360.0)
	split.add_child(left[0])
	var lv: VBoxContainer = left[1]

	var rows := UIKit.arr(mb, "rows")
	if rows.is_empty():
		lv.add_child(UIKit.label("暂无信件", 12, UIKit.COL_MUTED))
	else:
		for r_v in rows:
			var r: Dictionary = r_v
			var mid := UIKit.s(r, "id")
			var rb := UIKit.btn(
				"%s%s  (%s)" % [
					("● " if UIKit.b(r, "unread") else "") + ("🎁 " if UIKit.b(r, "claimable") else ""),
					UIKit.s(r, "title"),
					UIKit.s(r, "time"),
				],
				"mail.row.%s" % mid,
				"active" if UIKit.b(r, "selected") else "default",
				14,
				44.0
			)
			rb.alignment = HORIZONTAL_ALIGNMENT_LEFT
			rb.pressed.connect(func() -> void: UIKit.act("mail_select", mid))
			lv.add_child(rb)
		var pages := UIKit.i(mb, "pages", 1)
		if pages > 1:
			var page := UIKit.i(mb, "page")
			var pr := HBoxContainer.new()
			pr.alignment = BoxContainer.ALIGNMENT_CENTER
			pr.add_theme_constant_override("separation", 12)
			var prev := UIKit.btn("‹ 上一页", "mail.prev", "default", 13, 42.0)
			prev.disabled = page <= 0
			prev.pressed.connect(func() -> void: UIKit.act("mail_page", "", page - 1))
			var next := UIKit.btn("下一页 ›", "mail.next", "default", 13, 42.0)
			next.disabled = page >= pages - 1
			next.pressed.connect(func() -> void: UIKit.act("mail_page", "", page + 1))
			pr.add_child(prev)
			pr.add_child(UIKit.label("%d/%d" % [page + 1, pages], 13, UIKit.COL_TEXT))
			pr.add_child(next)
			lv.add_child(pr)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 8)
	split.add_child(rv)

	if UIKit.has_dict(mb, "detail"):
		var det := UIKit.dict(mb, "detail")
		var did := UIKit.s(det, "id")
		rv.add_child(UIKit.label(UIKit.s(det, "title"), 16, UIKit.COL_GOLD))
		rv.add_child(UIKit.label("发件人：%s · %s" % [UIKit.s(det, "sender"), UIKit.s(det, "time")], 12, UIKit.COL_MUTED))
		rv.add_child(UIKit.wrap_label(UIKit.s(det, "body"), 13, UIKit.COL_TEXT))
		var rw_arr := UIKit.arr(det, "rewards")
		if not rw_arr.is_empty():
			var rw_strs: PackedStringArray = []
			for rw_v in rw_arr:
				rw_strs.append(str(rw_v))
			rv.add_child(UIKit.wrap_label("附件：%s" % " · ".join(rw_strs), 13, UIKit.COL_JADE))
		var spacer := Control.new()
		spacer.size_flags_vertical = Control.SIZE_EXPAND_FILL
		rv.add_child(spacer)
		if UIKit.b(det, "claimable"):
			var clm_b := UIKit.btn("🎁 领取附件奖励", "mail.claim", "gold", 15, 48.0)
			clm_b.pressed.connect(func() -> void: UIKit.act("mail_claim", did))
			rv.add_child(clm_b)
		elif not rw_arr.is_empty():
			rv.add_child(UIKit.label("附件已领取", 13, UIKit.COL_MUTED, "mail.claimed"))
	else:
		rv.add_child(UIKit.label("请选择左侧信件阅读", 12, UIKit.COL_MUTED))
