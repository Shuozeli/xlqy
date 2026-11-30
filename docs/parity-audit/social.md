# 社交 (social) parity audit: original xlqy2 vs remake

Read-only audit, 2026-11-22. Working tree of
`xlqy-game/` as found (branch
`docs/godot-client-decision`, uncommitted changes present).

Path abbreviations:

- `OC/` = `original/GameClient/Src/`
- `OS/` = `original/GameServer/Src/`
- `R/` = `xlqy-game/`
- `RS/` = `R/server/crates/server/src/`
- `RC/` = `R/client/`

`docs/cpp-parity-code-review-2026-11-14.md` does not exist in the tree, so no
earlier findings could be cross-checked. PK modes (`docs/design/pvp-duel-vendetta.md`)
and the team-window invite list were already fixed, and are not re-reported here.

## Coverage table

| Original unit | Behaviours checked | Remake location | Result |
|---|---|---|---|
| `OC/Friend.cpp` (friend, enemy and block tabs) | 3 tabs, 添加 input (14 bytes, at least 2), 删除 confirm naming the friend, enemy/block delete without a confirm, online/offline/unread colours, online-first order, offline 好感 tip, 看好友 for online friends, "成为了/已不是你的好友" log lines, auto-accept when already listed, a friend cannot become an enemy | `RC/crates/core/src/view/friend.rs`, `RC/src/screen_ui/social/friend_row.rs`, `RC/crates/core/src/reduce.rs:31-40,515-540`, `RS/session.rs:20316-20560, 11925-12010` | Mostly OK; SOC-09, SOC-10, SOC-11, SOC-17, SOC-20 |
| `OC/GameMain.cpp:1428` RecvSpcFriend | "好友『X』上线了/下线了", gated by an option | none (only the filter exists, `RC/src/screen_ui/hud/chat/log.rs:159`) | SOC-09 |
| `OC/UserDataLog.cpp` (看好友 profile) | labels, 情侣/配偶 label, 关系 default "无", map | `RC/src/screen_ui/social/view.rs:692-800`, `RS/session.rs:20508-20560` | SOC-20 |
| `OS` friend handlers (`GameMain.cpp:10265-10350, 7245-7330`) | 60 friends on each side, mutual add, mutual delete, refusal message, favor +1 every 10 min with a mutual teammate, one-sided cleanup | `RS/social.rs:54-70`, `RS/session.rs:3752-3790, 11815-11920` | SOC-10, SOC-11, SOC-19 |
| `OC/Team.cpp` (team window) | 8 buttons, leader colour, exp and item radio buttons, "你不是队长"/"你已经组队了" client refusals, mode-change notices in team chat, invite from the map list | `RC/src/screen_ui/social/view.rs:392-531`, `RS/session.rs:19857-20315`, `RS/party.rs` | SOC-04, SOC-05, SOC-07 |
| `OC/Team.cpp` DrawList (team HUD) | frame per member, leader yellow, life bar, 36 px rows, minimap offset | `RC/src/screen_ui/hud/team_list/*` | OK |
| `OC/SeeTeam.cpp` (PopMenu 组队 → view target's team) | target team roster and modes; 邀请加入/申请加入/创建队伍/离开队伍; "请先创建队伍", "对方没有组队", "请先离开队伍" | replaced by direct 组队 (invite) and 申请 items, `RC/crates/core/src/player_menu/update.rs:31-34` | SOC-12 |
| `OS` team handlers (`GameMain.cpp:10352-10930`) | create, leave (leader hands over), dismiss, invite (6-player cap, same map, leader only, 60 s repeat throttle), accept (same map, inviter still leader), apply, kick, transfer, modes, team notices, logout auto-leave | `RS/party.rs`, `RS/session.rs:19857-20315`, `RS/session/assistant_team/mod.rs:16-120`, `RS/session/team_request.rs` | SOC-03, SOC-04, SOC-06; the throttle and logout leave are OK |
| `OS` team exp and loot (`GameMain.cpp:14231-14270, 5576-5600, 3055-3070`) | exclusive +5% per teammate and teammates 5%; shared +10% per teammate split over the roster; personal/free/round-robin owners | `RS/party.rs:214-242, 535-575` | OK |
| `OS` GotoTeamHead / RecallTeamMember / GotoPartner | refusal texts | `RS/task_ir.rs:6250-6290, 6372-6390, 6476` | OK |
| `OC/Menpai.cpp` (own guild window) | 7 summary values (exp `e/L³·10`, members `n/L·10`), 4 member columns, online grey, master first, 8 buttons, input prompts and lengths, client checks (notice ≥8 bytes and master only, rank/title 4-8 bytes, reason ≥8), invite/apply tips, `/解散帮派` | `RC/src/screen_ui/guild/{model,view}.rs`, `RC/crates/core/src/reduce.rs:600-680`, `RS/guild.rs` | SOC-02, SOC-08, SOC-13, SOC-18, SOC-21 |
| `OC/SeeGroup.cpp` (another player's guild) | 7 summary values, notice list, 3 member columns (name, rank, title), 加入/邀请 buttons, own guild opens Menpai | `RC/src/screen_ui/guild/see_group.rs`, `RS/session.rs:21441-21488` | SOC-01, SOC-14, SOC-22 |
| `OS` guild handlers (`GameMain.cpp:8733-8763, 9389-10200`) | create announcement; join costs the treasury 100; leave costs 100 gold; officer = rank containing 帮主; kick, rank, title, transfer (same map), dissolve; every `SendGroupMsg` notice; rejection notices; titles 掌门/弟子; hourly guild exp; "帮派升级了" | `RS/guild.rs`, `RS/session.rs:21441-22413, 3895-3915` | SOC-08, SOC-13, SOC-15, SOC-16, SOC-21 |
| `OC/PartnerMenu.cpp` + `OS` ApplyControl/BeginControl/RefuseControl (`GameMain.cpp:14514-14605`) | Shift+right-click menu of 10 two-person actions, all the gates and texts, the "想邀请你共同做动作" tip, "等待对方同意...", "对方拒绝与你共同游戏" | not present | SOC-02 |
| `OS` MakePartner/FreePartner/MakeMarry/FreeMarry | gates, world announcements, audit logs | `RS/task_ir.rs:5726-5960`, `RS/marriage.rs` | OK |
| `OS` SpcPartnerOnline (`GameMain.cpp:11704`) | "您的情侣『X』上线了。/下线了。" | not present | SOC-09 |
| `OC/PkMenu.cpp` | 和平/切磋/仇杀 menu | `RC/crates/core/src/pk_mode.rs`, `RS/social.rs` | Done on 2026-11-20; not re-audited |
| `OC/MessageTip.cpp` | a single tip slot, 接受/拒绝, sound 006 | `RC/src/screen_ui/guild/message_tip.rs`, `guild/model.rs:27-98` | OK except the wording (SOC-17) |
| `OC/PopMenu.cpp` (Ctrl+right-click) | 组队 交易 好友 私聊 属性 装备 帮派 资料 | `RC/crates/core/src/player_menu/*` | SOC-03, SOC-12; 资料 is a no-op in the original (`Friend.cpp:392`), n/a |
| `OC/Team.cpp:83` 查看座标 | the original sends "队员坐标", which the server never handles (it does nothing) | the remake implements it (`RS/session.rs:20271`) | Original bug, n/a (the remake adds the feature; noted only) |
| Block list (`OC/ChatLog.cpp:298`, `Trade.cpp:318`, `Team.cpp:446,458`, `Friend.cpp:232`) | suppress chat, trade, team and friend prompts | `RC/crates/wire/src/decode.rs:5663,5751`, `RS/session.rs:8459,19861,20320` | OK |
| Enemy auto-add on a PvP kill (`OS/GameMain.cpp:5085`) | "仇人" command; friends excluded | `RS/social.rs` record_enemy | OK (the remake persists the list, while the original kept it in memory only; not a gameplay difference) |

## Findings

### SOC-01: the desktop client has no way to invite to or apply to a guild (S1)

- **Original.** `OC/SeeGroup.cpp:94-101` puts 加入 (`申请加入帮派`, :15-19) and 邀请 (`邀请加入帮派`, :21-25) buttons on the window that PopMenu 帮派 opens. They are the only recruitment entry points; the server rules are at `OS/GameMain.cpp:9569-9684`.
- **Remake.** The server supports `GuildInvite` and `GuildApply` (`RS/session.rs:21825, 21910`), and the client dispatch maps the `guild-apply` and `guild-invite` verbs (`RC/src/action_dispatch.rs:431-440`). But no UI ever emits those verbs: the only hits outside the dispatch are its test table (`action_dispatch.rs:928-929`). `RC/src/screen_ui/guild/see_group.rs:30-120` draws no buttons, and the guild window ACTIONS has only the 8 Menpai buttons (`guild/model.rs:3-12`). Only `web-companion` (`src/ui/social/Guild.tsx:166`) can invite. A guild created in the desktop client therefore can never gain members there.
- **Fix.** Add the 加入 and 邀请 buttons to `see_group.rs` (source rectangles `(115,328,98,20)` and `(274,328,98,20)` relative to the 480×376 panel), emitting `ServerAction::act("guild-apply"/"guild-invite", inspected_player_name, 0)`. That needs the inspected player's name kept in `inspected_guild` (`RC/crates/wire/src/decode.rs` GuildInfo scope Other).
- **状态：已修复（f99c407b0）**

### SOC-02: the couple-action system (情侣动作 / PartnerMenu / 控制 handshake) is missing (S2)

- **Original.**
  - Shift+right-click on a player (`OC/GameMain.cpp:776-782`) opens a menu of 10 items: 亲热1, 亲热2, 拥抱1, 拥抱2, 挑衅, 背对, 牵手1, 牵手2, 挑逗, 情景 (`OC/PartnerMenu.cpp:37-47`).
  - Client gates (:62-124): 在坐骑上不能做表情, 该状态不能做表情, 只能在站立状态做表情, 请先结束当前动作, 只有情侣才能做此动作, 离得这么远怎么做动作啊？ (distance >70), 对方在坐骑上…, 对方状态…, 对方不在站立状态…, 对方正在做动作…, 对方性别错了吧？.
  - The client then logs "等待对方同意..." and sends `控制` (:179-187). The partner sees the tip "%s想添邀请你共同做动作，同意吗？" (:189-195).
  - The server runs `ApplyControl`, `BeginControl` (which repeats the gates and requires |dx|<70, |dy|<40) and `RefuseControl` ("对方拒绝与你共同游戏") (`OS/GameMain.cpp:14514-14605`).
- **Remake.** None of these strings, commands or menus exist in the server, client or web-companion (grep for 亲热, 请求控制, 共同做动作 and 只有情侣才能做此动作 finds nothing). Only the `AppeAct` decoding of other players' poses exists (`RC/crates/core/src/world.rs:222`).
- **Fix.**
  - Add a `PlayerMenuSource::Partner` menu: a Shift+right-click branch next to the Ctrl branch in the world input handler, plus `RC/crates/core/src/player_menu/`.
  - Add the C2s/S2c control request, accept, refuse and cancel messages to the schema, with server handlers in `RS/session.rs` that mirror `BeginControl`.
  - Add a MessageTip prompt variant in `RC/src/screen_ui/guild/model.rs::prompt`.

**状态：不修（用户决定不做表情/情侣动作）**

### SOC-03: PopMenu 属性 and 装备 fail silently for players outside your team (S2)

- **Original.** PopMenu 属性 → `GpSeeState->SendSeeState(Name)` and 装备 → `GpSeeItem->SendSeeItem(Name)` (`OC/PopMenu.cpp:67-72`). The server shows any player on the same map (`OS/GameMain.cpp:9483-9505`, `SeeState`/`SeeEquip`); no team is required.
- **Remake.** The menu items send `teaminspectattributes` and `teaminspectequipment` (`RC/crates/core/src/player_menu/update.rs:35-36`). The server answers only when the target is in the viewer's party (`RS/session.rs:20271-20300`, `if !party.contains(target) { return None; }`). For anyone else it sends nothing: no window and no message. The code itself admits this (`RC/crates/core/src/player_menu/projection.rs:6-7`: "属性/装备/帮派/资料 have no server support for arbitrary players yet"). The same applies to the nearby-window 属性 and 装备 items (`RC/src/action_dispatch.rs:286-297`).
- **Fix.** In `RS/session.rs`, add a SeeState/SeeEquip path that requires only the same map (reuse `source_team_inspection` without the party check, keeping its `details_visible` rule), or split out a `PlayerInspect` command.
- **状态：已修复（f99c407b0）**

### SOC-04: no team chat notices at all (S3)

- **Original.** Each of these is sent with `SendTeamMsg` (CH_TEAM, from 组队消息):
  - "%s加入了队伍" (`OS/GameMain.cpp:10502,10582`)
  - "%s离开了队伍" (:10387,10401)
  - "%s被踢出了队伍" (:10746)
  - "%s把队长移交给了%s" (:10768, also sent when a leader leaves)

  In addition, the client logs "本队经验分配模式为〖独享/共享〗" and "本队物品分配模式为〖个人/自由/轮流〗" whenever TeamInfo changes, including on create and join (`OC/Team.cpp:386-423`).
- **Remake.** The roster changes only through `TeamUpdate` (`RS/session.rs:19972-20034, 20210-20270`; `assistant_team/mod.rs:16-61`). `chat_channel::TEAM_NOTICE_SENDER` is used only by the PvP kill notice (`RS/session/pvp.rs:43`). None of these strings exist anywhere in the repository.
- **Fix.** Emit `S2cMsg::Chat{channel: TEAM, from: TEAM_NOTICE_SENDER}` to the whole roster at the points above in `RS/session.rs` and `RS/session/assistant_team/mod.rs`. Emit the two mode lines on a mode change or join, either from the server or client-side in `RC/crates/wire/src/decode.rs` TeamUpdate handling by diffing `exp_mode` and `item_mode`.
- **状态：已修复（02e7e3ebe, 6ea4e1c9f）**

### SOC-05: team refusals are silent or reworded (S3)

- **Original.**
  - The client refuses with "你已经组队了" when 新建队伍 is pressed while already in a team (`OC/Team.cpp:312-316`). The server sends the same text (`OS/GameMain.cpp:10356`).
  - The client refuses with "你不是队长" for kick, transfer, and exp/item mode changes by a non-leader (`OC/Team.cpp:326-330, 342-346, 495-499, 516-520`).
  - Server texts: 你还没有创建队伍, 你不是队长, 对方已经组队了, 对方没有组队, 对方不是队长 (`OS/GameMain.cpp:10428-10535`).
- **Remake.**
  - Create while in a team returns `None` and sends nothing (`RS/session.rs:20036-20055`).
  - Transfer and mode changes by a non-leader send nothing (`RS/session.rs:20210-20270`).
  - Kick says "只有队长可以踢人" (`:20005`), invite says "只有队长可以邀请队员" and "目标玩家已经在队伍中" (`:19875-19881`), and apply says "对方没有组队或不是队长" (`:20112`).
- **Fix.** Send the source texts from those branches in `RS/session.rs`, or add client-side guards in `RC/crates/core/src/reduce.rs` TeamAction that check `world.team`.
- **状态：已修复（02e7e3ebe）**

### SOC-06: accepting a team invitation does not recheck the inviter's team, which can corrupt the party registry (S2)

- **Original.** `AcceptJoinTeam` requires the inviter on the same map. It then checks the inviter's team: none gives "对方没有组队", not leader gives "对方不是队长", 6 members gives "队伍人数已满" (`OS/GameMain.cpp:10470-10497`).
- **Remake.** `assistant_team::accept` checks only that the invite is pending and that the inviter is online (`RS/session/assistant_team/mod.rs:24-28`). `PartyList::accept_invite_with_life_max` then auto-creates a party keyed by the inviter if none exists, with `members: vec![]`, so the inviter is not a member, and it overwrites `member_index[inviter]` (`RS/party.rs:359-395`). This path is reached when the inviter:
  - left their auto-created team after inviting,
  - transferred leadership, or
  - joined another team.

  The result is a party whose leader is not in its roster, and an inviter whose index entry points away from the party they are really in. Other refusals:
  - A full party returns `None` and the user sees "没有匹配的有效组队邀请" instead of "队伍人数已满".
  - There is no same-map check.
- **Fix.** In `assistant_team::accept`, before calling into the party list:
  - require `w.parties.find_by_leader(&leader)` (otherwise "对方没有组队" or "对方不是队长"),
  - require that the party is not full ("队伍人数已满"),
  - require the inviter on the same map.

  Remove the auto-create branch from `accept_invite_with_life_max`, or restrict it to tests.
- **状态：已修复（f99c407b0）**

### SOC-07: team invite works across maps and auto-creates a team (S3)

- **Original.** `InviteJoinTeam` looks the target up on the inviter's map (`Map->m_SpcList.FindName`) and silently returns otherwise. It also requires an existing team: "你还没有创建队伍" (`OS/GameMain.cpp:10430-10450`). The SeeTeam client also refuses with "请先创建队伍" (`OC/SeeTeam.cpp:17-21`).
- **Remake.** Only `w.online.contains_key(&target)` is checked, so any map works. If the inviter has no party, the server silently creates one (`RS/session.rs:19871, 19897-19902`).
- **Fix.** Add a `target_player.map == player.map` check in `RS/session.rs` TeamInvite. Either keep the auto-create as a deliberate convenience and document it, or refuse with "你还没有创建队伍".
- **状态：已修复（f99c407b0）**

### SOC-08: most guild notices and world announcements are missing (S3)

- **Original.** These are sent with `SendGroupMsg` (CH_GROUP, 帮派消息) unless marked as a world message:

  | Action | Message | Source |
  |---|---|---|
  | Accepted application | "恭喜%s加入了『%s』" | `OS/GameMain.cpp:9635` |
  | Leave | "%s因为%s离开了『%s』" | :9837 |
  | Kick | "%s因为%s被『%s』开除了" | :9880 |
  | Assign rank | "%s的帮派职位任命为『%s』" | :9763 |
  | Assign title | "%s的帮派称号改为『%s』" | :9795 |
  | Transfer | "%s因为%s把%s的帮主之位传给%s" | :9934 |
  | Dissolve (world message) | "帮主%s因为%s把%s解散了" | :9951 |
- **Remake.** Only the invite-accept join (`RS/session.rs:21612-21630`), guild creation (`:21510-21522`) and level-up (`:3907`) emit notices. The handlers for application decision (`:21969-22058`), leave (`:21646`), kick (`:21704`), rank (`:22133`), title (`:22183`), transfer (`:22236`) and dissolve (`:22341`) send none, so the reasons players type are never shown to anyone.
- **Fix.** Call `chat_channel::guild_notice` to every member in `member_order` (as at `:21617-21629`) in each handler. For dissolve, broadcast a system world message to all maps, as GuildCreate does.
- **状态：已修复（02e7e3ebe）**

### SOC-09: no presence notices for friends or partners (S3)

- **Original.** "好友『%s』上线了/下线了" is gated by the 好友上下线提示 option (`OC/GameMain.cpp:1428-1452`, fed by `OS` SpcFriendOnline :10318). "您的情侣『%s』上线了。/下线了。" comes from `OS/GameMain.cpp:11704-11722`, called at login and logout (:6949-6951, 16457-16459).
- **Remake.** Presence refreshes only the `FriendList` rows (`RS/world.rs:4420-4472`). No text is generated, so the client filter `system_log_option_allows` (`RC/src/screen_ui/hud/chat/log.rs:159-167`) has nothing to filter. No partner presence text exists anywhere.
- **Fix.** In `RC/crates/wire/src/decode.rs` `S2cKind::FriendList`, diff the old and new `online` values and append system lines "好友『X』上线了/下线了", or emit them server-side in `World` presence publication. Send the partner line from the login and disconnect hooks in `RS/session.rs`.
- **状态：已修复（02e7e3ebe, 6ea4e1c9f）**

### SOC-10: the friend add and delete outcome lines differ, and the acceptor gets no line (S3)

- **Original.**
  - Both sides log "%s成为了你的好友" (`OC/Friend.cpp:247-253`, from accept and from the "加为好友" command).
  - Both sides log "%s已不是你的好友" on delete (:256-262). The server pushes "删除好友" to the other side, so both see it (`OS/GameMain.cpp:10307-10316`).
  - A refusal tells the requester "对方拒绝加你为好友" (`OS/GameMain.cpp:10303`).
- **Remake.** The requester gets "{}接受了你的好友请求" or "{}拒绝了你的好友请求" (`RS/session.rs:11962-11972`). The acceptor gets only the list refresh. On delete, neither side gets a line, and the removed friend gets no message at all (`RS/session.rs:11992-12010`, `commit_friend_mutation`).
- **Fix.** Use the source lines in `RS/session.rs` (`handle_authoritative_friend_command` and the PrepareFriendMutation receiver), sent to both parties.
- **状态：已修复（02e7e3ebe）**

### SOC-11: one-sided friend cleanup leaves the name in the friend list (S3)

- **Original.** `AddFriendFavor` removes a teammate who is no longer mutual with `EraseKey("好友列表")` and sends "删除好友", so the client shows "X已不是你的好友" and the row goes (`OS/GameMain.cpp:7316-7320`).
- **Remake.** `add_source_friend_favor` removes only the favor entry, `values.remove(&member)` (`RS/session.rs:3782-3784`). `player.friends` keeps the name, so the row stays with 好感 0 and is never cleaned up.
- **Fix.** Call `set_ordinary_friend(player, &member, false)` there, and send the friend list plus the removal line.
- **状态：已修复（f99c407b0）**

### SOC-12: PopMenu 组队 does not open the target's team view; the SeeTeam window is missing (S3)

- **Original.** PopMenu 组队 calls `SendSeeTeam(Name)`, and the server sends the target's team (`OS/GameMain.cpp:10847-10893`). The SeeTeam window (`OC/SeeTeam.cpp`) shows:
  - the leader in yellow and the members,
  - the exp and item modes as read-only checks,
  - the nearby player list,
  - the buttons 邀请加入, 申请加入 (to the target's leader, `m_TeamHeader`), 创建队伍 and 离开队伍,
  - the refusals "请先创建队伍", "对方没有组队" and "请先离开队伍".
- **Remake.** World PopMenu 组队 invites the clicked player directly, and a separate 申请 item applies to the clicked name (`RC/crates/core/src/player_menu/update.rs:31-34`, `projection.rs:13-21`). Applying to a non-leader team member fails with "对方没有组队或不是队长", where the original applies to that member's leader. You cannot see another player's team.
- **Fix.** Add a `SeeTeam` request/response, or reuse `TeamUpdate.inspection`. Add a SeeTeam window in `RC/src/screen_ui/social/view.rs` using the source geometry, which matches the team panel. In the server, resolve Apply to `party.leader` of the target's party.

**状态：不修（功能缺口（SeeTeam 窗口））**


### SOC-13: the player title is not set to 掌门 or 弟子 on guild create or join (S3)

- **Original.** `CreateGroup` calls `SetSpcTitle(Spc,"掌门")` (`OS/GameMain.cpp:8740`). `AcceptJoinGroup` and `AgreeJoinGroup` call `SetSpcTitle(Mpc,"弟子")` (:9628, :9709). Both broadcast `NM_SPC_TITLE` to the map. Login restores `m_Title` from the roster 称号 (:10071-10072).
- **Remake.** `GuildRegistry::create` and `join` set the roster `title` but only `player.guild_place`, never `player.guild_title` (`RS/guild.rs:311-364`; no `guild_title` reference in guild.rs). The invite-accept path never calls `queue_guild_projection`, and the application path passes the still-empty `applicant_state.guild_title` (`RS/session.rs:22027-22033`). `restore_player_runtime` does not restore the title (`RS/guild.rs:976`ff). The overhead and character-sheet guild title stays empty until 修改称号 is used.
- **Fix.** Set `player.guild_title` in `create` (掌门) and `join` (弟子) and in `restore_player_runtime` from `members[name].title`. Call `queue_guild_projection` in the GuildInvitationDecision accept path.
- **状态：已修复（02e7e3ebe）**

### SOC-14: the SeeGroup (other guild) window content differs from the original (S3)

- **Original.** `OC/SeeGroup.cpp:48-101,110-145` uses the same 480×376 `帮派界面.img` as Menpai. It shows:
  - name, master, level, exp, fame, money and member count as values,
  - the full notice list,
  - members in 3 columns: name, 职位, 称号,
  - the 加入 and 邀请 buttons.

  If the target is in your own guild, PopMenu 帮派 opens your own Menpai window instead (`SeeGroup.cpp:191-195`).
- **Remake.** `RC/src/screen_ui/guild/see_group.rs:47-120` is a custom box. It shows "查看帮派 - name" and one line "帮主/等级/人数". Exp, fame and money are missing. It shows at most 4 notices and 9 members, as "name Lv.N rank", so 称号 is missing and a level the original never shows is added. There are no buttons (see SOC-01).
- **Fix.** Render SeeGroup with the Menpai panel, summary layout and member columns (reuse `guild/view.rs` with a read-only mode), and add the two buttons.
- **状态：已修复（6ea4e1c9f）**

### SOC-15: refusing a guild invitation or application does not notify the other side (S3)

- **Original.** Refusing an invitation sends "对方拒绝加入你的帮派" to the inviter (`OS/GameMain.cpp:9729`). Refusing an application sends "对方拒绝你加入他的帮派" to the applicant (:9647).
- **Remake.** The reject branches only return a command result to the decider (`RS/session.rs:21576-21595` and `21991-22005`).
- **Fix.** Send those system lines to the inviter or applicant from the reject branches. `reject_invite` already returns the inviter, and the application decision knows the applicant.
- **状态：已修复（02e7e3ebe）**

### SOC-16: there is no client path to dissolve a guild (S2)

- **Original.** The master types `/解散帮派`. The client opens "输入解散原因：" (18 bytes) and sends `解散帮派` (`OC/Status.cpp:730-734`, `OC/Menpai.cpp:497-500`), and the server dissolves the guild (`OS/GameMain.cpp:9939-9971`).
- **Remake.** The server handles `GuildDissolve` (`RS/session.rs:22341`) and the dispatcher maps `guild-dissolve` (`RC/src/action_dispatch.rs:495`). No UI or chat command emits it: no chat slash commands exist in `RC/crates/core/src` at all. A master can never disband a guild.
- **Fix.** Add a `/解散帮派` chat-command hook in the chat send path, in `RC/crates/core/src/reduce.rs` (chat submit). It should open `Modal::Input{prompt:"输入解散原因：", verb:"guild-dissolve"}`. Also add `/删除好友`, which removes the friend named in the chat target box (`OC/Status.cpp:735-739`).
- **状态：已修复（f99c407b0）**

### SOC-17: prompt wording differs from the original MessageTip text (S4)

- **Original.**
  - Team invite: "%s邀请你加入他的队伍，同意吗？" (`OC/Team.cpp:451`)
  - Friend request: "%s想添加你为好友，同意吗？" (`OC/Friend.cpp:243`)
- **Remake.** "{leader}邀请你加入队伍，同意吗？" and "{requester}请求加你为好友，同意吗？" (`RC/src/screen_ui/guild/model.rs:29,51`). Web-companion: "${…} 邀请你加入队伍" (`web-companion/src/ui/overlays/InvitePrompt.tsx:31`).
- **Fix.** Change the strings, and their i18n source entries, in `guild/model.rs`.
- **状态：已修复（6ea4e1c9f）**

### SOC-18: leaving a guild discards every pending invitation of that guild (S4)

- **Original.** There is no pending state; each tip is independent.
- **Remake.** `GuildRegistry::leave` runs `self.pending_invites.remove(&guild_name)` (`RS/guild.rs:638`). Any member leaving cancels all outstanding invitations sent by the officers. `kick` correctly removes only the target (:665-667).
- **Fix.** Remove only `pending_invites[guild][player.name]` and the invitations whose inviter is the player.
- **状态：已修复（ea56749e9）**

### SOC-19: favor growth is not pushed to the client (S4)

- **Original.** `AddFriendFavor` sends `NM_SPC_FRIEND` with the new favor to the player at every 10-minute tick (`OS/GameMain.cpp:7310-7314`).
- **Remake.** `add_source_friend_favor` updates the value (`RS/session.rs:3752-3790`, called at :3888) but sends no `FriendList`. The offline 好感 tip and the profile show a stale value until the next list refresh.
- **Fix.** After the tick, send `friend_list_message(&w, player)` when any favor changed.
- **状态：已修复（ea56749e9）**

### SOC-20: small differences in the 看好友 profile and the friend input (S4)

- **Original.** The 关系 field shows the stored 关系, default "无", unless the friend is the partner (`OC/UserDataLog.cpp:181-193`). The add-name input is 14 bytes, about 7 CJK characters (`OC/Friend.cpp:92`).
- **Remake.** 关系 defaults to "好友" (`RS/session.rs:20517-20526`). The input caps at 14 characters, not bytes (`RC/crates/core/src/reduce.rs:700-702, 744-746`). Adding a player who already lists you still shows a prompt, where the original auto-accepted it (`OC/Friend.cpp:236-240`).
- **Fix.** Use "无" in `RS/session.rs` FriendInspect. Cap by GBK bytes, as `guild.rs::gbk_len` does. In FriendAdd, auto-commit when the target already lists the requester.
- **状态：已修复（ea56749e9）**

### SOC-21: guild result feedback and notice display differ (S4)

- **Original.**
  - Refusals go to the system log as `SendMsgToSpc` text.
  - A donation of 0 or more than you carry fails silently (`OS/GameMain.cpp:10000-10002`).
  - Notices are shown as their text only (`OC/Menpai.cpp:264-274`).
  - Input boxes truncate notices at 44 bytes, rank and title at 8, and reasons at 18.
- **Remake.**
  - Results are shown inside the guild window as "操作成功" or "操作失败：…" (`RC/src/screen_ui/guild/view.rs:139-160`).
  - A bad donation says "金币不足" (`RS/guild.rs:591-593`).
  - Notices are shown as "author：text" (`view.rs:135`).
  - The guild input modals have no length cap; the server rejects the input instead, for example "帮派公告内容太长" (`RS/guild.rs:436-438`).
- **Fix.** Optionally also push refusals to the system log. Drop the author prefix in `view.rs`. Cap guild modal drafts by bytes in the reduce.rs `ModalDraftChanged` handler.
- **状态：已修复（02e7e3ebe, 6ea4e1c9f）**

### SOC-22: guild inspect and invitation decisions ignore the map (S4)

- **Original.** `SeeGroup` (`OS/GameMain.cpp:9507-9531`) and `AgreeJoinGroup` (:9686-9693) need the other player on the same map, and use the inviter's current guild.
- **Remake.**
  - GuildInspect resolves any online player (`RS/session.rs:21446-21452`).
  - An invitation is accepted from a stored guild name with a 60 s TTL and no map check (`RS/guild.rs:147-176`, `GUILD_CAPABILITY_TTL_MS`).
- **Fix.** Add same-map checks in `RS/session.rs` GuildInspect and GuildInvitationDecision. The TTL is a reasonable addition; keep it and document it.
- **状态：已修复（ea56749e9；TTL 保留）**

## Severity counts

| Severity | Count | IDs |
|---|---|---|
| S1 | 1 | SOC-01 |
| S2 | 4 | SOC-02, SOC-03, SOC-06, SOC-16 |
| S3 | 11 | SOC-04, SOC-05, SOC-07, SOC-08, SOC-09, SOC-10, SOC-11, SOC-12, SOC-13, SOC-14, SOC-15 |
| S4 | 6 | SOC-17, SOC-18, SOC-19, SOC-20, SOC-21, SOC-22 |

## Original bugs, n/a (neither copied nor fixed)

- The server accepts guild notices from any member; only the client restricts them to the master (`OS/GameMain.cpp:9439-9465`). The remake's master-only rule follows the client. OK.
- `AssignGroupPlace`, `KickMember` and `TransferTeamHeader` accept names that are not members (`OS/GameMain.cpp:9758, 9863, 10763`). The remake requires membership; the effect is the same for valid input.
- `AgreeJoinTeam` says "队长人数已满" (a typo for 队伍) (`OS/GameMain.cpp:10564`).
- 查看座标 sends `队员坐标`, which the server never handles (`OC/Team.cpp:83`). The remake implements it.
- PopMenu 资料 is a no-op (`OC/Friend.cpp:392-396`).

## Could not verify

- The guild-creation NPC flow (聚义碑/智者 dialogues → `free_guild_creation.rs`) was not traced end to end. The user decision (2026-11-17, free creation) is assumed.
- That team exp delivery filters by the killed NPC's map, and that dead members still receive shares: the formula is checked (`RS/party.rs:535-575`), the delivery site is not.
- Whether the overhead name rendering uses `guild_title` (SOC-13 is based on the state field only). Not checked in a running client.
- Group (帮派) chat channel routing and cross-server relay (`m_DataClient`, `OS/GameMain.cpp:10195`). It is out of scope and has no remake analogue.
- web-companion and web-mobile social UIs were only spot-checked (SOC-01, SOC-17).
- No tests were run and no client was launched; all findings come from reading the code.
