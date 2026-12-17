class_name GuildPage
extends RefCounted

## 帮派宗门: the player's own guild, and the guild of a player he looks at.
## Every action opens the desktop's question first (`UtilitySheets.build_prompt`).

var invite_text: String = ""
var apply_text: String = ""
var look_text: String = ""
var create_text: String = ""
## The member whose buttons stand under the list.
var picked: String = ""

## Set by SecondarySheets: open the chat page on 私聊 with a name.
var whisper: Callable = Callable()

static func line(g: Dictionary) -> String:
	var xp := UIKit.arr(g, "exp")
	return "%s · Lv.%d · 帮主 %s · 成员 %d/%d · 经验 %d/%d · 声望 %d" % [
		UIKit.s(g, "name"), UIKit.i(g, "level"), UIKit.s(g, "master"),
		UIKit.i(g, "memberCount"), UIKit.i(g, "memberCap"),
		int(xp[0]) if xp.size() > 0 else 0, int(xp[1]) if xp.size() > 1 else 0,
		UIKit.i(g, "fame"),
	]

static func member_line(m: Dictionary) -> String:
	var title := UIKit.s(m, "title")
	return "%s %s  Lv.%d · %s%s · 贡献 %d" % [
		"🟢" if UIKit.b(m, "online") else "⚪", UIKit.s(m, "name"), UIKit.i(m, "level"),
		UIKit.s(m, "rank"), ("·%s" % title) if title != "" else "", UIKit.i(m, "contrib"),
	]

## The looked-up guild is the player's own: the desktop then shows his guild.
static func looks_at_own(social: Dictionary) -> bool:
	var own := UIKit.dict(social, "guild")
	return UIKit.b(own, "joined") and UIKit.s(UIKit.dict(social, "inspectedGuild"), "name") == UIKit.s(own, "name")

func build(body: Control, snap: Dictionary, on_open_sheet: Callable, rerender: Callable) -> void:
	var guild := UIKit.dict(UIKit.dict(snap, "social"), "guild")
	if UIKit.b(guild, "joined"):
		_build_own(body, snap, guild, on_open_sheet, rerender)
	else:
		_build_join(body)

func _build_join(body: Control) -> void:
	var cv := VBoxContainer.new()
	cv.custom_minimum_size = Vector2(460, 0)
	cv.size_flags_horizontal = Control.SIZE_SHRINK_CENTER
	cv.size_flags_vertical = Control.SIZE_EXPAND | Control.SIZE_SHRINK_CENTER
	cv.add_theme_constant_override("separation", 8)
	body.add_child(cv)
	cv.add_child(UIKit.label("申请加入：对方要是帮主或副帮主，并和你在同一张地图", 13, UIKit.COL_MUTED))
	var ar := PageKit.row(8)
	var ain := UIKit.line_edit(apply_text, "帮主或副帮主的名字…", "guild.apply_input", false, PageKit.ROW_H)
	ain.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ain.text_changed.connect(func(v: String) -> void: apply_text = v)
	var apply := UIKit.btn("申请入帮", "guild.apply_btn", "jade", 13, PageKit.ROW_H)
	apply.pressed.connect(func() -> void: UIKit.act("guild_apply", ain.text if is_instance_valid(ain) else apply_text))
	ar.add_child(ain)
	ar.add_child(apply)
	cv.add_child(ar)
	cv.add_child(UIKit.label("开宗立派：", 13, UIKit.COL_MUTED))
	var gr := PageKit.row(8)
	var gin := UIKit.line_edit(create_text, "新帮派的名号…", "guild.create_input", false, PageKit.ROW_H)
	gin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	gin.text_changed.connect(func(v: String) -> void: create_text = v)
	var create := UIKit.btn("创立帮派", "guild.create_btn", "gold", 13, PageKit.ROW_H)
	create.pressed.connect(func() -> void: UIKit.act("guild_create", gin.text if is_instance_valid(gin) else create_text))
	gr.add_child(gin)
	gr.add_child(create)
	cv.add_child(gr)

func _build_own(body: Control, snap: Dictionary, guild: Dictionary, on_open_sheet: Callable, rerender: Callable) -> void:
	var self_name := UIKit.s(UIKit.dict(snap, "hero"), "name")
	var is_master := UIKit.b(guild, "isMaster")
	var recruits := UIKit.b(guild, "recruits")
	body.add_child(UIKit.label("%s · 资金 %d" % [line(guild), UIKit.i(guild, "money")], 13, UIKit.COL_GOLD, "guild.line"))

	var top := PageKit.row()
	body.add_child(top)
	if recruits:
		var inv := UIKit.line_edit(invite_text, "邀请入帮：输入玩家名字…", "guild.invite_input", false, PageKit.ROW_H)
		inv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		inv.text_changed.connect(func(v: String) -> void: invite_text = v)
		var inv_b := UIKit.btn("邀入帮", "guild.invite_btn", "jade", 12, PageKit.ROW_H)
		inv_b.pressed.connect(func() -> void: UIKit.act("guild_invite", inv.text if is_instance_valid(inv) else invite_text))
		top.add_child(inv)
		top.add_child(inv_b)
	else:
		var gap := Control.new()
		gap.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		top.add_child(gap)
	if is_master:
		top.add_child(_ask_button("发布公告", "guild.notice_pub", "gold", "guild_notice"))
	top.add_child(_ask_button("捐献帮费", "guild.donate", "default", "guild_donate"))
	if is_master:
		top.add_child(_ask_button("解散帮派", "guild.dissolve", "danger", "guild_dissolve"))
	else:
		top.add_child(_ask_button("退出帮派", "guild.leave", "danger", "guild_leave"))

	var parts := PageKit.list("own")
	body.add_child(parts[0])
	var lv: VBoxContainer = parts[1]
	for n_v in UIKit.arr(guild, "notices"):
		var n: Dictionary = n_v
		var nidx := UIKit.i(n, "idx")
		var nh := PageKit.row()
		nh.add_child(_notice_label(n))
		if is_master:
			var ndel := UIKit.btn("删", "guild.notice_del.%d" % nidx, "default", 12, 38.0)
			ndel.pressed.connect(func() -> void: UIKit.act("guild_notice_del", "", nidx))
			nh.add_child(ndel)
		lv.add_child(nh)

	var chosen: Dictionary = {}
	for m_v in UIKit.arr(guild, "members"):
		var m: Dictionary = m_v
		var mname := UIKit.s(m, "name")
		if mname == picked:
			chosen = m
		var mb := PageKit.row_button(member_line(m), "guild.member.%d" % UIKit.i(m, "idx"), mname == picked, UIKit.COL_TEXT)
		mb.pressed.connect(func() -> void:
			picked = "" if picked == mname else mname
			rerender.call()
		)
		lv.add_child(mb)
	if chosen.is_empty():
		picked = ""  # he has left the guild
	body.add_child(_member_bar(chosen, self_name, is_master, recruits, on_open_sheet))

## The picked member's buttons, only those the server lets this player use.
func _member_bar(m: Dictionary, self_name: String, is_master: bool, recruits: bool, on_open_sheet: Callable) -> Control:
	var bar := PageKit.row()
	bar.custom_minimum_size = Vector2(0, PageKit.ROW_H)
	if m.is_empty():
		bar.add_child(UIKit.label(
			"点一下成员，再选要做的事。%s" % ("帮主要先把帮主传给别人，才能退出帮派。" if is_master else ""),
			12, UIKit.COL_MUTED, "guild.hint"
		))
		return bar
	var mname := UIKit.s(m, "name")
	var midx := UIKit.i(m, "idx")
	var officer := UIKit.s(m, "rank").contains("帮主")
	var lbl := UIKit.label(mname, 13, UIKit.COL_GOLD, "guild.picked")
	lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	bar.add_child(lbl)
	if mname != self_name:
		var prof := UIKit.btn("资料", "guild.profile.%d" % midx, "default", 12, PageKit.ROW_H)
		prof.pressed.connect(func() -> void: UIKit.act("inspect_player", mname, 0))
		bar.add_child(prof)
		var chat := UIKit.btn("私聊", "guild.chat.%d" % midx, "default", 12, PageKit.ROW_H)
		chat.pressed.connect(func() -> void: whisper.call(mname, on_open_sheet))
		bar.add_child(chat)
	if recruits:
		bar.add_child(_ask_button("赐封号", "guild.title.%d" % midx, "default", "guild_title", mname))
	if is_master and mname != self_name:
		bar.add_child(_ask_button("授职位", "guild.rank.%d" % midx, "default", "guild_rank", mname))
		bar.add_child(_ask_button("传位", "guild.transfer.%d" % midx, "danger", "guild_transfer", mname))
	if recruits and mname != self_name and not officer:
		bar.add_child(_ask_button("踢出", "guild.kick.%d" % midx, "danger", "guild_kick", mname))
	elif is_master and mname != self_name:
		bar.add_child(UIKit.label("副帮主要先改职位才能踢出", 12, UIKit.COL_MUTED))
	return bar

## A button whose verb opens a question of the shared reducer.
func _ask_button(text: String, hud_id: String, variant: String, verb: String, member: String = "") -> Button:
	var b := UIKit.btn(text, hud_id, variant, 12, PageKit.ROW_H)
	b.pressed.connect(func() -> void: UIKit.act(verb, member))
	return b

static func _notice_label(n: Dictionary) -> Label:
	var nl := UIKit.wrap_label("📜 [%s] %s" % [UIKit.s(n, "author"), UIKit.s(n, "text")], 12, UIKit.COL_GOLD)
	nl.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	return nl

## 查看帮派: the box that asks for a guild by one of its members.
func build_look_box(body: Control) -> void:
	var lr := PageKit.row()
	body.add_child(lr)
	var gin := UIKit.line_edit(look_text, "查看别的帮派：输入同一张地图上玩家的名字", "guild.look.input", false, PageKit.ROW_H)
	gin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	gin.text_changed.connect(func(v: String) -> void: look_text = v)
	lr.add_child(gin)
	var b := UIKit.btn("查看", "guild.look", "default", 12, PageKit.ROW_H)
	b.pressed.connect(func() -> void: UIKit.act("guild_inspect", gin.text if is_instance_valid(gin) else look_text))
	lr.add_child(b)

## SeeGroup.cpp: the looked-up guild with its notices and members, above the
## list of any social tab.
func build_look_card(body: Control, social: Dictionary) -> void:
	var look := UIKit.dict(social, "inspectedGuild")
	if look.is_empty():
		return
	var card := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_JADE, 8, 10, 6, "guild.look.card")
	body.add_child(card)
	var col := VBoxContainer.new()
	col.add_theme_constant_override("separation", 6)
	card.add_child(col)
	var head := PageKit.row()
	col.add_child(head)
	var l := UIKit.wrap_label(line(look), 12, UIKit.COL_JADE, "guild.look.line")
	l.size_flags_vertical = Control.SIZE_SHRINK_CENTER
	head.add_child(l)
	var recruiter := UIKit.s(look, "recruiter")
	if not UIKit.b(UIKit.dict(social, "guild"), "joined") and recruiter != "":
		var apply := UIKit.btn("申请入帮", "guild.look.apply", "jade", 12, PageKit.ROW_H)
		apply.pressed.connect(func() -> void:
			UIKit.act("guild_apply", recruiter)
			UIKit.act("guild_close_inspect")
		)
		head.add_child(apply)
	var close := UIKit.btn("关闭", "guild.look.close", "default", 12, PageKit.ROW_H)
	close.pressed.connect(func() -> void: UIKit.act("guild_close_inspect"))
	head.add_child(close)
	var parts := PageKit.list("look", 3)
	(parts[0] as Control).custom_minimum_size = Vector2(0, 150)
	(parts[0] as Control).size_flags_vertical = Control.SIZE_FILL
	col.add_child(parts[0])
	for n_v in UIKit.arr(look, "notices"):
		(parts[1] as Control).add_child(_notice_label(n_v))
	for m_v in UIKit.arr(look, "members"):
		(parts[1] as Control).add_child(UIKit.label(member_line(m_v), 12, UIKit.COL_TEXT))
