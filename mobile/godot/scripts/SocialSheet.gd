class_name SocialSheet
extends RefCounted

## 江湖结义 · 社交宗门 sheet: team, nearby players, friends/enemies/blocked, guild, trade, and player inspect card.

## The longest player name: 7 Chinese characters.
const NAME_BYTES := 14

var social_tab: String = ""
var social_rel_sub: String = "friends"
var social_input_text: String = ""
var guild_page := GuildPage.new()
var trade_page := TradePage.new()
var whisper_cb: Callable = Callable()

func open() -> void:
	social_tab = ""
	social_rel_sub = "friends"

static func _fit_item_button(btn: Button) -> void:
	btn.clip_text = true
	btn.text_overrun_behavior = TextServer.OVERRUN_TRIM_ELLIPSIS

## Map and, when the server told it, the spot on it.
static func _place(ud: Dictionary) -> String:
	var place := UIKit.s(ud, "location")
	var spot := Vector2i(UIKit.i(ud, "x"), UIKit.i(ud, "y"))
	return place if spot == Vector2i.ZERO else "%s (%d, %d)" % [place, spot.x, spot.y]

## The player opened with 装备, 属性 or 资料, above the list of any social tab.
func _inspect_card(ud: Dictionary) -> Control:
	var page := UIKit.s(ud, "page")
	var pname := UIKit.s(ud, "name")
	var card := UIKit.card_panel(UIKit.COL_BG_SLOT, UIKit.COL_GOLD, 8, 10, 6, "social.userdata_card")
	var col := VBoxContainer.new()
	col.add_theme_constant_override("separation", 6)
	card.add_child(col)
	var head := HBoxContainer.new()
	head.add_theme_constant_override("separation", 6)
	col.add_child(head)
	# The question is open, or it has no answer: the core says why.
	var notice := UIKit.s(ud, "notice")
	var title := UIKit.label(pname if notice != "" else "%s · Lv.%d %s · 帮派 %s · 位置 %s" % [
		pname, UIKit.i(ud, "level"), UIKit.s(ud, "prof"),
		UIKit.s(ud, "guild") if UIKit.s(ud, "guild") != "" else "无",
		_place(ud),
	], 13, UIKit.COL_GOLD, "social.userdata.title")
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	head.add_child(title)
	for def in [["equip", "装备", 2], ["state", "属性", 1]]:
		var kind: int = def[2]
		var tab := UIKit.btn(def[1], "social.userdata.page.%s" % def[0], "active" if page == def[0] else "default", 13, 38.0)
		tab.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, kind))
		head.add_child(tab)
	var close := UIKit.btn("关闭", "social.userdata_close", "default", 13, 38.0)
	close.pressed.connect(func() -> void: UIKit.act("close_userdata"))
	head.add_child(close)
	if notice != "":
		col.add_child(UIKit.wrap_label(notice, 13, UIKit.COL_MUTED, "social.userdata.notice"))
		return card

	if page == "equip":
		var worn := GridContainer.new()
		worn.columns = 5
		worn.add_theme_constant_override("h_separation", 6)
		worn.add_theme_constant_override("v_separation", 6)
		col.add_child(worn)
		for slot_v in UIKit.arr(ud, "equip"):
			var slot: Dictionary = slot_v
			worn.add_child(_inspect_item(UIKit.dict(slot, "item"), UIKit.s(slot, "label"), "social.userdata.equip.%d" % UIKit.i(slot, "slotIdx")))
		var bag := UIKit.arr(ud, "bag")
		if UIKit.b(ud, "detailsVisible"):
			col.add_child(UIKit.label("背包  钱 %d" % UIKit.i(ud, "gold"), 12, UIKit.COL_GOLD))
			var bag_sc := PageKit.scroll("inspected bag")
			bag_sc.custom_minimum_size = Vector2(0, 112)
			bag_sc.size_flags_vertical = Control.SIZE_FILL
			col.add_child(bag_sc)
			var bag_g := GridContainer.new()
			bag_g.columns = 6
			bag_g.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			bag_g.add_theme_constant_override("h_separation", 6)
			bag_g.add_theme_constant_override("v_separation", 6)
			bag_sc.add_child(bag_g)
			for k in range(bag.size()):
				bag_g.add_child(_inspect_item(bag[k], "", "social.userdata.bag.%d" % k))
	else:
		var rows := UIKit.arr(ud, "identity") + UIKit.arr(ud, "attributes") + UIKit.arr(ud, "combat")
		var grid := PrimarySheets.stat_grid(rows, "social.userdata.stats")
		grid.columns = 5
		col.add_child(grid)
	if page != "profile" and not UIKit.b(ud, "detailsVisible"):
		col.add_child(UIKit.label("四维、攻防和背包只有情侣，或你背包里有天眼符时才能看。", 12, UIKit.COL_MUTED))
	return card

## An item of another player; a tap shows its full description.
func _inspect_item(item: Dictionary, empty_caption: String, hud_id: String) -> Button:
	var qty := UIKit.i(item, "qty", 1)
	var caption := empty_caption
	if not item.is_empty():
		caption = "%s%s" % [HintCard.item_title(item), (" ×%d" % qty) if qty > 1 else ""]
	var btn := UIKit.btn(caption, hud_id, "default", 12, 44.0)
	btn.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	_fit_item_button(btn)
	if not item.is_empty():
		UIKit.attach_slot_icon(btn, UIKit.s(item, "icon"), Vector2(24, 24), UIKit.i(item, "light"))
		var lines := UIKit.arr(item, "hint")
		if not lines.is_empty():
			var icon := UIKit.s(item, "icon")
			btn.pressed.connect(func() -> void: HintCard.show_card(btn, lines, icon))
	return btn

## 装备 and 属性 buttons of a player row.
static func _add_inspect_buttons(row: HBoxContainer, pname: String, prefix: String, idx: int) -> void:
	var gear := UIKit.btn("装备", "%s_inspect.%d" % [prefix, idx], "default", 11, 38.0)
	gear.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 2))
	row.add_child(gear)
	var state := UIKit.btn("属性", "%s_attributes.%d" % [prefix, idx], "default", 11, 38.0)
	state.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 1))
	row.add_child(state)

func build(host: Control, snap: Dictionary, initial_tab: String, on_open_sheet: Callable, on_close: Callable, rerender: Callable) -> void:
	UIKit.clear_children(host)
	var social := UIKit.dict(snap, "social")
	var team := UIKit.dict(social, "team")
	var guild := UIKit.dict(social, "guild")
	var trade := UIKit.dict(social, "trade")
	var nearby := UIKit.arr(social, "nearby")
	var friends := UIKit.arr(social, "friends")

	if UIKit.b(trade, "active"):
		social_tab = "trade"
	elif social_tab == "" or social_tab == "trade":
		social_tab = initial_tab
	if social_tab != "trade" and GuildPage.looks_at_own(social):
		UIKit.act("guild_close_inspect")
		social_tab = "guild"

	var tabs_arr: Array = [
		{"id": "team", "label": "队伍 (%d)" % UIKit.arr(team, "members").size()},
		{"id": "nearby", "label": "附近 (%d)" % nearby.size()},
		{"id": "friends", "label": "关系 (%d)" % friends.size()},
		{"id": "guild", "label": "帮派宗门"},
	]
	if UIKit.b(trade, "active"):
		tabs_arr.append({"id": "trade", "label": "当面交易"})

	var sh := UIKit.make_sheet(
		"sheet.social",
		"江湖结义 · 社交宗门",
		tabs_arr,
		social_tab,
		func(tid: String) -> void:
			social_tab = tid
			rerender.call(),
		func() -> void:
			social_tab = ""
			on_close.call()
	)
	host.add_child(sh["root"])
	var body: VBoxContainer = sh["body"]

	if social_tab != "trade" and UIKit.has_dict(social, "userData"):
		body.add_child(_inspect_card(UIKit.dict(social, "userData")))
	elif social_tab != "trade" and UIKit.has_dict(social, "userDataNotice"):
		body.add_child(_inspect_card(UIKit.dict(social, "userDataNotice")))
	elif social_tab != "trade":
		guild_page.build_look_card(body, social)

	if social_tab == "team":
		_build_team(body, snap, team)
	elif social_tab == "nearby":
		_build_nearby(body, nearby, guild, on_open_sheet)
	elif social_tab == "friends":
		_build_friends(body, social, friends, on_open_sheet, rerender)
	elif social_tab == "guild":
		if not UIKit.has_dict(social, "inspectedGuild"):
			guild_page.build_look_box(body)
		guild_page.build(body, snap, on_open_sheet, rerender)
	elif social_tab == "trade":
		trade_page.build(body, snap, on_open_sheet, rerender)

func _build_team(body: VBoxContainer, snap: Dictionary, team: Dictionary) -> void:
	var members := UIKit.arr(team, "members")
	var is_leader := UIKit.b(team, "isLeader")
	if not members.is_empty() and is_leader:
		var mr := HBoxContainer.new()
		mr.add_theme_constant_override("separation", 6)
		mr.add_child(UIKit.label("经验:", 11, UIKit.COL_MUTED))
		for m in range(2):
			var eb := UIKit.btn("独享" if m == 0 else "共享", "social.team_exp.%d" % m, "active" if UIKit.i(team, "expMode") == m else "default", 11, 28.0)
			var cap_m := m
			eb.pressed.connect(func() -> void: UIKit.act("team_exp_mode", "", cap_m))
			mr.add_child(eb)
		mr.add_child(UIKit.label("  拾取:", 11, UIKit.COL_MUTED))
		var im_names := ["个人", "自由", "轮流"]
		for m in range(3):
			var ib := UIKit.btn(im_names[m], "social.team_item.%d" % m, "active" if UIKit.i(team, "itemMode") == m else "default", 11, 28.0)
			var cap_m := m
			ib.pressed.connect(func() -> void: UIKit.act("team_item_mode", "", cap_m))
			mr.add_child(ib)
		body.add_child(mr)
	elif not members.is_empty():
		body.add_child(UIKit.label("经验：%s   拾取：%s（队长可改）" % [
			"共享" if UIKit.i(team, "expMode") == 1 else "独享",
			["个人", "自由", "轮流"][clampi(UIKit.i(team, "itemMode"), 0, 2)],
		], 12, UIKit.COL_TEXT, "social.team_modes"))

	var parts := PageKit.list("", 6)
	body.add_child(parts[0])
	var lv: VBoxContainer = parts[1]
	for m_v in members:
		var m: Dictionary = m_v
		var midx := UIKit.i(m, "idx")
		var mname := UIKit.s(m, "name")
		var ml := UIKit.b(m, "isLeader")
		var hb := HBoxContainer.new()
		hb.add_theme_constant_override("separation", 6)
		var inf := UIKit.label("%s%s · Lv.%d %s · %s" % ["👑 " if ml else "", mname, UIKit.i(m, "level"), UIKit.s(m, "prof"), UIKit.s(m, "presence")], 13, UIKit.COL_MUTED if UIKit.b(m, "offline") else UIKit.COL_TEXT)
		inf.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		hb.add_child(inf)
		# Nobody can look at somebody who is not in the game.
		if mname != UIKit.s(UIKit.dict(snap, "hero"), "name") and not UIKit.b(m, "offline"):
			var loc_b := UIKit.btn("座标", "social.team_locate.%d" % midx, "default", 11, 38.0)
			loc_b.pressed.connect(func() -> void: UIKit.act("team_locate", mname))
			hb.add_child(loc_b)
			_add_inspect_buttons(hb, mname, "social.team", midx)
		if is_leader and not ml:
			var tr_b := UIKit.btn("移交队长", "social.team_transfer.%d" % midx, "jade", 11, 28.0)
			tr_b.pressed.connect(func() -> void: UIKit.act("team_transfer", mname, midx))
			var kk_b := UIKit.btn("请离", "social.team_kick.%d" % midx, "danger", 11, 28.0)
			kk_b.pressed.connect(func() -> void: UIKit.act("team_kick", mname, midx))
			hb.add_child(tr_b)
			hb.add_child(kk_b)
		lv.add_child(hb)

	var bot := HBoxContainer.new()
	bot.alignment = BoxContainer.ALIGNMENT_END
	body.add_child(bot)
	if members.is_empty():
		var nb := UIKit.btn("创建队伍", "social.team_new", "gold", 13, 36.0)
		nb.pressed.connect(func() -> void: UIKit.act("team_new"))
		bot.add_child(nb)
	else:
		var lb := UIKit.btn("离开队伍", "social.team_leave", "danger", 13, 36.0)
		lb.pressed.connect(func() -> void: UIKit.act("team_leave"))
		bot.add_child(lb)

func _build_nearby(body: VBoxContainer, nearby: Array, guild: Dictionary, on_open_sheet: Callable) -> void:
	var parts := PageKit.list("", 6)
	body.add_child(parts[0])
	var lv: VBoxContainer = parts[1]
	for p_v in nearby:
		var p: Dictionary = p_v
		var pidx := UIKit.i(p, "idx")
		var pname := UIKit.s(p, "name")
		var pid := UIKit.s(p, "id", pname)
		var hb := HBoxContainer.new()
		hb.add_theme_constant_override("separation", 5)
		UIKit.tag_hud(hb, "social.nearby_row.%d" % pidx)
		var pl := UIKit.label("%s  Lv.%d · %s" % [pname, UIKit.i(p, "level"), UIKit.s(p, "prof")], 12, UIKit.COL_TEXT)
		pl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		hb.add_child(pl)
		if UIKit.b(p, "onSale"):
			var stb := UIKit.btn("逛摊", "social.nearby_stall.%d" % pidx, "gold", 11, 38.0)
			stb.pressed.connect(func() -> void:
				UIKit.act("vending_view", pid)
				on_open_sheet.call("vending")
			)
			hb.add_child(stb)
		var b_inv := UIKit.btn("邀入队", "social.nearby_invite.%d" % pidx, "jade", 11, 38.0)
		b_inv.pressed.connect(func() -> void: UIKit.act("team_invite", pname, pidx))
		var b_app := UIKit.btn("申入队", "social.nearby_apply.%d" % pidx, "default", 11, 38.0)
		b_app.pressed.connect(func() -> void: UIKit.act("team_apply", pname))
		var b_frd := UIKit.btn("加好友", "social.nearby_friend.%d" % pidx, "default", 11, 38.0)
		b_frd.pressed.connect(func() -> void: UIKit.act("friend_add", pname))
		var b_trd := UIKit.btn("交易", "social.nearby_trade.%d" % pidx, "default", 11, 38.0)
		b_trd.pressed.connect(func() -> void: UIKit.act("nearby_trade", pid, pidx))
		hb.add_child(b_inv)
		hb.add_child(b_app)
		hb.add_child(b_frd)
		hb.add_child(b_trd)
		_add_inspect_buttons(hb, pname, "social.nearby", pidx)
		lv.add_child(hb)
		var more := HBoxContainer.new()
		more.alignment = BoxContainer.ALIGNMENT_END
		more.add_theme_constant_override("separation", 5)
		var b_fol := UIKit.btn("跟随", "social.nearby_follow.%d" % pidx, "default", 11, 38.0)
		b_fol.pressed.connect(func() -> void: UIKit.act("follow_player", pid))
		more.add_child(b_fol)
		var b_chat := UIKit.btn("私聊", "social.nearby_chat.%d" % pidx, "default", 11, 38.0)
		b_chat.pressed.connect(func() -> void: whisper_cb.call(pname, on_open_sheet))
		more.add_child(b_chat)
		var b_prof := UIKit.btn("资料", "social.nearby_profile.%d" % pidx, "default", 11, 38.0)
		b_prof.pressed.connect(func() -> void: UIKit.act("inspect_player", pname, 0))
		more.add_child(b_prof)
		var b_look := UIKit.btn("帮派", "social.nearby_guild_look.%d" % pidx, "default", 11, 38.0)
		b_look.pressed.connect(func() -> void: UIKit.act("guild_inspect", pname))
		more.add_child(b_look)
		if UIKit.b(guild, "recruits"):
			var b_gi := UIKit.btn("邀入帮", "social.nearby_guild.%d" % pidx, "default", 11, 38.0)
			b_gi.pressed.connect(func() -> void: UIKit.act("guild_invite", pname))
			more.add_child(b_gi)
		lv.add_child(more)

func _build_friends(body: VBoxContainer, social: Dictionary, friends: Array, on_open_sheet: Callable, rerender: Callable) -> void:
	var sub_r := HBoxContainer.new()
	sub_r.add_theme_constant_override("separation", 6)
	var sub_defs := [
		["friends", "好友 (%d)" % friends.size()],
		["enemies", "仇人 (%d)" % UIKit.arr(social, "enemies").size()],
		["blocked", "屏蔽 (%d)" % UIKit.arr(social, "blocked").size()],
	]
	for sd in sub_defs:
		var sk: String = sd[0]
		var sb := UIKit.btn(sd[1], "social.rel_tab.%s" % sk, "active" if social_rel_sub == sk else "default", 12, 38.0)
		sb.pressed.connect(func() -> void:
			social_rel_sub = sk
			rerender.call()
		)
		sub_r.add_child(sb)
	body.add_child(sub_r)

	var in_r := HBoxContainer.new()
	in_r.add_theme_constant_override("separation", 6)
	var rin := UIKit.line_edit(social_input_text, "输入侠客名号…", "social.rel_input", false, 38.0)
	rin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	PageKit.limit(rin, func(v: String) -> String: return PageKit.cut(v, NAME_BYTES), func(v: String) -> void: social_input_text = v)
	var radd := UIKit.btn("加仇人" if social_rel_sub == "enemies" else ("加屏蔽" if social_rel_sub == "blocked" else "加好友"), "social.rel_add", "gold", 12, 38.0)
	radd.pressed.connect(func() -> void:
		var nm := social_input_text.strip_edges()
		if PageKit.byte_len(nm) < 2:
			rin.grab_focus()
			return
		if social_rel_sub == "enemies":
			UIKit.act("enemy_set", nm, 1)
		elif social_rel_sub == "blocked":
			UIKit.act("block_set", nm, 1)
		else:
			UIKit.act("friend_add", nm)
		social_input_text = ""
		if is_instance_valid(rin):
			rin.text = ""
	)
	in_r.add_child(rin)
	in_r.add_child(radd)
	body.add_child(in_r)

	var rel_list := UIKit.arr(social, social_rel_sub)
	var parts := PageKit.list("rel.%s" % social_rel_sub, 5)
	body.add_child(parts[0])
	var lv: VBoxContainer = parts[1]
	for f_v in rel_list:
		var fd: Dictionary = f_v
		var fidx := UIKit.i(fd, "idx")
		var fname := UIKit.s(fd, "name")
		var hb := HBoxContainer.new()
		hb.add_theme_constant_override("separation", 6)
		var about := ""
		if social_rel_sub == "friends":
			about = "  Lv.%d · 好感 %d（对方 %d） · %s" % [
				UIKit.i(fd, "level"), UIKit.i(fd, "favor"), UIKit.i(fd, "otherFavor"), UIKit.s(fd, "presence"),
			]
			if UIKit.i(fd, "unread") > 0:
				about += " · 未读 %d" % UIKit.i(fd, "unread")
		var fl := UIKit.label("● %s%s" % [fname, about], 12, UIKit.COL_JADE if UIKit.b(fd, "online") else UIKit.COL_MUTED)
		fl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		hb.add_child(fl)
		if social_rel_sub == "friends":
			var prof_b := UIKit.btn("资料", "social.friend_profile.%d" % fidx, "default", 11, 38.0)
			prof_b.pressed.connect(func() -> void: UIKit.act("inspect_player", fname, 0))
			hb.add_child(prof_b)
			var chat_b := UIKit.btn("私聊", "social.friend_chat.%d" % fidx, "jade", 11, 38.0)
			chat_b.pressed.connect(func() -> void: whisper_cb.call(fname, on_open_sheet))
			hb.add_child(chat_b)
		var del_b := UIKit.btn("移除", "social.rel_del.%d" % fidx, "danger", 11, 38.0)
		del_b.pressed.connect(func() -> void:
			if social_rel_sub == "enemies":
				UIKit.act("enemy_set", fname, 0)
			elif social_rel_sub == "blocked":
				UIKit.act("block_set", fname, 0)
			else:
				UIKit.act("friend_del", fname)
		)
		hb.add_child(del_b)
		lv.add_child(hb)
