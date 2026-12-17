# Post-merge bug audit (POST)

Read-only audit, 2026-11-23, of `integration/parity-1122` at e1a764acc. It covers the 104 commits since the parity audit (`git log 9875eec88..HEAD`).

- **Scope.** Bugs only: wrong behaviour, wrong text or numbers, crashes, lost items or gold, broken flows, and regressions. Missing features are out of scope.
- **Product decisions.** The remake's deliberate additions were checked only for bugs inside themselves and for regressions they caused:
  - auto-reconnect, remembered login and resume tokens
  - 60 s team grace
  - catalogue asset and hash handshake
  - 画面缩放 and the redesigned 系统设置
  - error reporting and multi-instance desktop
  - percentage 打坐
  - 签到/活跃度 rewards and keys
  - 新手大礼包
  - 玩法介绍
  - VFX gamma compositing

Path abbreviations are the same as in the area reports:
- **Original:** `C/` = `GameClient/Src`, `S/` = `GameServer/Src`, `B/` = `blade2/src`.
- **Remake:** `cl/` = `client/`, `sv/` = `server/crates/server/src`, `sh/` = `server/crates/shared/src`.

**Method.** Code reading against the original source. No cargo runs were needed to settle any finding. Every finding below was re-read at HEAD, and the original side was re-read wherever one exists. One candidate was dropped after checking the original; see §4.

| Severity | Count |
|---|---|
| S1 | 0 |
| S2 | 2 |
| S3 | 2 |
| S4 | 3 |
| **Total** | **7** |

None of the findings marked 已修复 in `docs/parity-audit/` has regressed (§3).

## 1. Coverage table

| # | Area | Commits / files | Result |
|---|---|---|---|
| 1 | Server login, resume and takeover: login-phase `catalogue_hash`, `resume_step` version/locale check, `take_over_account` request → force → abort-and-release, stale-task tokens, the re-entrant script gate | 8de01aa43, eb2f529bb; `sv/ws.rs`, `sv/session/takeover*`, `sv/script_gate.rs` | Clean |
| 2 | Link liveness and write timeouts: the timeout scales per 32 KiB of binary frames, write time is credited against peer silence, queued frames are flushed on close, graceful restart 1012 | 0c50415ef, 6cf286743, 2ef4a6f5d; `sv/ws/link_liveness.rs` | Clean |
| 3 | Client reconnect and remembered login (see the row note below) | 8de01aa43, 48aaf3199, cdc20db4f | Clean |
| 4 | Catalogue asset: the build asset is the same in-band S2cCatalogue frame, so `source_cost` and `can_player_sell` still reach the client | 875e71fac; `catalogue_asset.rs` | Clean |
| 5 | 画面缩放 (see the row note below) | 17e09e137, 9be1c0678, 280bd57b3 | Clean |
| 6 | 系统设置: all 25 `Option.cpp` checkboxes plus 发送错误报告 keep their ids, storage keys and consumers. Old prefs without `world_zoom=` decode. 恢复默认 is equivalent to the per-option toggles (they have no side effects) | 17e09e137, e446bea1b | **POST-04** (显示模式) |
| 7 | VFX compositing: a single egui primary context, the UI camera on `RenderLayers::none()` composited premultiplied, the single-camera fallback re-attaches egui | 2b8b30272, 430d6b3fa | Clean |
| 8 | Team grace (see the row note below) | 9d0853490; `sv/party.rs` | **POST-05** |
| 9 | 新手大礼包 and backfill: all-or-nothing open, bag-full refusal, every item bound, `MountRules::maxed` keeps instance, binding and stars, a re-run is a no-op, the backfill falls back to storage, revision-checked saves | 137274994, 195328153 | **POST-06** |
| 10 | 签到/活跃度/calendar/tower/trial rewards: placeholders resolve once, a trial application runs before the grant, the weekly 元宝 cap and the 累签 exemption hold | 0db8ae25a, 6bca714ca | Clean (gold cap, see POST-03) |
| 11 | Cash-shop overlays: the 钥匙 page and its menu row are removed and later rows renumbered; the new 其他 rows are on an existing grid row | f88fd144d; `shop/delisted_keys.rs`, `listed_extras.rs` (now `data/items/shop_changes.json`) | Clean |
| 12 | Survey fixes: 炼化 at score 19 refuses before the confirm, recycle runs on a clone (all-or-nothing), 强化灵符 is only spent on a real star loss, the ranking sorts by stage first, EXP over the stage cap converts to 元神 | 7a7169733 | **POST-02** (PK level, client side); recycle gold, **POST-03** |
| 13 | 打坐 percentage recovery: skipped while dead, capped at each maximum, at least 1 point per pool | f19c74547, 6c4629e45 | Clean |
| 14 | 戒指2 auto-equip | cc79fc7c6 | Clean |
| 15 | Combat damage: `GetAttackLife`/`GetMagicLife`, crit, rage, SUCK shield, 五行 tables, min/max clamps | sh/formulas.rs:566-695 vs S/GameMain.cpp:7330-7480 | Clean |
| 16 | Kill settlement | sv/combat.rs:1609-1990 vs S/GameMain.cpp:14175-14190 | **POST-01** |
| 17 | Skill cast resource gate, NO_EXPEND | sv/skills.rs:2484-2508 vs S/GameMain.cpp:1858-1940 | Clean |
| 18 | PK death, honor, punishment, 护身符, `SpcDiePunish`, `SpcDropItem` | sv/social.rs:180-330, sv/death.rs:136-298 vs S/GameMain.cpp:4957-5100, 6212-6506 | Clean |
| 19 | Revive costs, arena limit, `SubAllItemWear`, durability rotation | sv/death.rs:300-372 vs S/GameMain.cpp:20530-20590, 13868-13933 | Clean |
| 20 | Shop sell/buy math, repair and identify costs, store and discard gold | sv/shop.rs:456-805, sv/item_services.rs | Clean |
| 21 | Direct trade (two-row CAS) and stall purchase (clone, commit, seller ack): no dupe or loss found on cancel, disconnect or full bag | sv/direct_trade.rs, sv/vending.rs | Clean |
| 22 | Inventory merge, split, move, discard: client slot indices go through `.get()` | sv/inventory*.rs | Clean |
| 23 | Script `TakeItem`/`GetItem`/`AddGold`/`GiveGold`/`TakeGold`; GiveItem with a full bag goes to the cursor | sv/task_ir.rs vs S/GameFunc.cpp:323-450 | Clean |
| 24 | Kill exp splits; a member in team grace does not dilute the shared split | sv/combat.rs:2030-2150 vs S/GameMain.cpp:14175-14330 | Clean |
| 25 | Re-check of every 已修复 finding | docs/parity-audit/*.md | §3: none regressed; D-01 note is **POST-07** |

Row notes:

- **Row 3, client reconnect and remembered login.** Checked:
  - backoff and the lobby reconnect
  - the remembered character is re-selected
  - a kick or a refusal forgets the token
  - 退出游戏 keeps the token, while 离线托管 revokes it on both sides
  - `RECV_BUF` is cleared on every connect
  - split frames are reassembled by the web client, the native client and the web-companion facade
  - stale socket handlers are detached
  - a catalogue preparation is cancelled when a newer connect starts
- **Row 5, 画面缩放.** One `WorldView` drives:
  - tiles, objects, the object canvas and prefetch
  - the camera clamp, ground clicks and held-run
  - the skill cursor, the vending-sign hover and the cursor and selection

  `PtInObj` picking maps through `plane_to_unzoomed`. Weather and the HUD stay at 800×600. The 70 % view, half-extent 572×429, plus the source margin stays inside the ±1024×768 near-list box when the list refreshes every 340×255.
- **Row 8, team grace.** Checked:
  - slot order, leadership and distribution modes are restored on resume
  - `is_full` counts held slots on every invite and accept path
  - the interim leader can kick an absent member, and the party re-keys under them
  - an all-absent team dissolves at expiry
  - round-robin loot skips absent members
  - 离线托管 keeps the team

## 2. Findings

### POST-01: A kill can panic the killer's session or re-kill a just-respawned monster (S2)

- **Original.** S/GameMain.cpp:14175-14190, `NpcBeKilled`. It runs inside the same single-threaded handler as the lethal `NpcBeAttackBySpc`, and in one step it sets:
  - `m_Life = 0`
  - `m_State = NPC_DIE`
  - `m_Timer = m_ReliveTime`

  `ProcessMapNpc` never sees a monster that has 0 life but is not yet dead.
- **Remake.**
  - **The gap.** The hit section takes the world lock at sv/combat.rs:1609 and only does `npc.hp -= damage` (:1775). `state` and `relive_timer` are left unchanged, and the lock is released at the end of the block.
  - When the NPC has a death script, the task then awaits `script_gate::acquire` (:1948-1952). That call can wait on the process-wide death-script gate, held by another player's death-script kill until that player's database commit.
  - Only a new lock (:1967) then sets `hp = 0`, `Dead` and `relive_timer`, through `w.maps.get_mut(&player.map).unwrap()` and `map.find_npc_mut(target_id).unwrap()` (:1980-1986).
  - tokio's `Mutex` is FIFO, so a world tick that queued during the gap runs first. If that tick is the 10 s `process_source_npc_lifecycle` pass, there are two outcomes:
    - **Type-1 task monster** (`source_type == 1`, usually with a death script). The pass treats `hp <= 0` as dead and removes the NPC (`self.npcs.remove(index)`, sv/world.rs:1226-1243). The `find_npc_mut(..).unwrap()` then panics.
      - The session guard catches the panic and releases the character without a save.
      - The player loses the kill's exp, the drops, the death-script quest progress and everything since the last checkpoint, and is disconnected.
    - **Ordinary monster.** The pass sees `hp <= 0` as dead and decrements a `relive_timer` that is still 0 (sv/world.rs:1253-1261), so it reinitialises the monster at once: full life, a new position, `NpcSpawned` broadcast. The settlement then marks this new copy dead without a hit and restarts its respawn timer.
  - **How often.** The window opens on every kill. With a death script it lasts as long as another player's death-script commit, which makes the race likely on busy task maps.
- **Fix.**
  - In the hit section, as soon as `npc.hp` reaches 0, set `npc.state = EntityState::Dead` and `npc.relive_timer = npc.template.respawn_secs`. That is what the source does in one step.
  - In the lifecycle pass, skip the type-1 removal for an NPC whose kill is still being settled, for example with a `kill_pending` flag. Alternatively, replace the two `unwrap()` calls with a typed "target gone" outcome that still settles the rewards from the contributions captured in the hit section.
- **Regression:** no. The hit and settlement have been split since 541c885b4. eb2f529bb (the re-entrant gate, which takes the world lock inside `acquire`) adds yield points but did not create the problem.

**状态：已修复（68dced2d2；致命一击在同一把世界锁内置 `Dead`、`relive_timer` 并标记 `kill_settlement_pending`，10 秒怪物轮询跳过待结算的尸体；结算读取命中时的快照，NPC 不在时记日志照常结算，不再 `unwrap()`）**

### POST-02: The client still uses the raw level 30 for click-to-attack, so ascended characters under level 30 cannot be click-attacked in 仇杀 (S2)

- **Original.** Client and server both compare the raw level with 30:
  - client: B/KmNpc.cpp:1818, `if (GpSpc->m_Level < 30 || Npc->m_Level < 30)`
  - server: S/GameMain.cpp:17914
- **Remake.**
  - 7a7169733 adopted a remake rule: an ascended character is never "under 30", because 一至三飞 reset the level to 1.
    - On the server it went into `meets_feud_level` (sv/social.rs:162-164), used by `can_pk` (sv/social.rs:207-208).
    - On the client it went only into the mode-switch check `feud_level` (cl/crates/core/src/pk_mode.rs:89-96).
  - The client's `can_pk` still compares raw `me.level` and `target.level` with `FEUD_MIN_LEVEL` (cl/crates/core/src/pk_mode.rs:153-154).
  - That function decides whether clicking a player attacks or follows (cl/src/entity_interaction.rs:16).
  - Two results on maps with PK mode 1 or 2:
    - An ascended character below level 30 can switch to 仇杀 but cannot click-attack anyone.
    - Nobody can click-attack such a character, although the server would accept the hit.
  - The client has the data it needs: `world.char` and `Entity` both carry `asc_class` (cl/crates/core/src/world.rs:102, :232).
- **Fix.** In `pk_mode::can_pk`, compare `feud_level(me.level, is_ascended(me.asc_class))` and `feud_level(target.level, is_ascended(target.asc_class))` with `FEUD_MIN_LEVEL`. Add a client test that mirrors the server test `an_ascended_low_level_character_has_no_newbie_protection`.
- **Regression:** yes, 7a7169733. The fix was applied to the server and only half of the client, so the two rules now disagree.

**状态：已修复（68dced2d2；客户端 `pk_mode::meets_feud_level` 与服务端 `social::meets_feud_level` 同一规则，切换检查与点击攻击共用；两个工程不共享代码，规则由两侧测试对齐）**

### POST-03: Recycle and declared reward grants credit gold past the 2,100,000,000 cap, and the next sale, stall sale or trade silently removes the excess (S3)

- **Original.** Every gold credit goes through `AddSpcGold`, which clamps to `0..=MAX_GOLD`. The remake mirrors this as `SOURCE_MAX_GOLD` (sv/shop.rs:35).
- **Remake.**
  - Two credit paths add gold with only `saturating_add` and no cap:
    - batch recycle: `player.gold = player.gold.saturating_add(total_gold)` (sv/equipment_progression/recycle.rs:242)
    - declared reward grants for dungeons, trials and goals: `RewardEntry::Gold` (sv/reward_grant.rs:157-158)
  - So gold can end up above the cap.
  - The capped paths then clamp the stored balance before they add anything, and the excess is lost:
    - shop sale: `before = player.gold.min(SOURCE_MAX_GOLD)` (sv/shop.rs:729-730)
    - stall seller: sv/vending.rs:348-351
    - trade receive: sv/direct_trade.rs:409
    - script `GiveGold`: sv/session.rs:7287-7288
  - Each of these also reports a credited amount computed from the clamped value.
  - This only matters near the cap, but it is a real loss of gold and the remake's own rules disagree with each other.
- **Fix.** Route both paths through the same clamp, `.min(SOURCE_MAX_GOLD)`, ideally through one `credit_gold` helper used by every credit path. Report the amount actually credited.
- **Regression:** no. Recycle was added in 29d9c2800 (2026-11-21) and `reward_grant.rs` in 16c5e5f4a, both before the old audit.

**状态：已修复（68dced2d2；新增 `gold::add_gold`/`credit_gold`，按原版 `AddSpcGold` 在 0..=2,100,000,000 之间截断，不拒绝也不提示（原版就是静默截断）；回收、副本/试炼/目标奖励、签到活跃度、脚本 GiveGold/AddGold/TakeGold、队友 GiveGold、商店出售、摆摊、交易、仓库存取全部改用它，并只记录实际入账的数额）**

### POST-04: 显示模式 (窗口/全屏) does nothing in the browser and the Electron build, and shows 「当前 全屏」 while the game is windowed (S3)

- **Original.** The two screen buttons call `KmGame::SetScreenMode(0/1)` (C/Option.cpp:16-24). That call really switches the window, changing the border style and re-creating the surface, and stores `GpOption->m_Screen` (C/GameMain.cpp:2774-2790).
- **Remake.**
  - The model defaults to `ScreenMode::Fullscreen` (cl/crates/core/src/model.rs:19-23).
  - The new card shows 「当前 全屏」 or 「当前 窗口」 and offers both segments (cl/src/screen_ui/system/view.rs:160-178).
  - The mode is applied only under `#[cfg(not(target_arch = "wasm32"))]` (cl/src/main.rs:592-603). The wasm branch is `let _ = &mut windows;`.
  - Neither the Electron shell nor the web page handles fullscreen, so on both shipped clients (browser, and Electron, which runs the WASM build) the control only flips a stored label.
  - A fresh install says 「当前 全屏」 in a normal window, and 恢复默认 (cl/crates/core/src/system_settings/mod.rs:122-127) "resets" it to 全屏 with no visible effect.
- **Fix.** On wasm, either apply the mode or hide the card on builds that cannot switch:
  - Electron: an IPC call to `BrowserWindow.setFullScreen`.
  - Browser: `requestFullscreen()` / `exitFullscreen()` from the click handler.

  Either way, show the real state (for example `document.fullscreenElement`) instead of the stored preference.
- **Regression:** no. The wasm no-op is the same at 9875eec88. 17e09e137 made it visible by adding the 「当前 …」 value line.

**状态：已修复（68dced2d2；WASM 构建（浏览器与 Electron）对 `#game-frame` 调用页面 Fullscreen API，只在点击改变模式时请求；卡片按 `fullscreenchange` 与被拒的请求显示真实状态，新开页面显示「当前 窗口」；恢复默认通过点击回到全屏；浏览器实测见 `client/test/screen-mode-pwright.py`；2026-11-23 实跑时屏幕锁定，Chrome 以「not granted」拒绝真实全屏，验证了拒绝路径，其余步骤在页内替身 Fullscreen API 上用真实点击通过；未在 Electron 上实跑）**

### POST-05: When a dropped leader's grace expires, the handover notice comes 60 s late and can name the wrong leader (S4)

- **Original.** A leader who logs out leaves the team at once, and `LeaveTeam` announces the transfer to the next member at that moment.
- **Remake.**
  - `PartyList::suspend` hands leadership to the next present member immediately and says nothing (sv/party.rs:508-535).
  - Only at grace expiry does `announce_expired_absence` send `{A}把队长移交给了{leader}`, where `leader` is whoever leads at expiry (sv/session/social_notices.rs:53-63).
  - So the team reads about the handover 60 s after it happened.
  - If the interim leader has since passed leadership on with `transfer_leader` (sv/party.rs:617-633), the notice says A handed it to C, which A never did.
- **Fix.** Either send the 移交 line from `suspend` when the leader changes, or send it at expiry only if the current leader is still the one `suspend` picked. Otherwise send only `{A}离开了队伍`.
- **Regression:** yes, 9d0853490. The bug is inside the new team-grace feature.

**状态：已修复（68dced2d2；掉线队长交出队长时即刻发送「A把队长移交给了B」，B 为实际接任者；宽限期结束只发「A离开了队伍」）**

### POST-06: The 新手大礼包 gives all four 飞升丹, and each 飞升丹 also grants the next one, so players end up with unusable bound spares (S4)

- **Original.** Each of the 一/二/三次飞升丹 scripts grants the next pill on success, for example `GiveItem("三次飞升丹",1,1)` in `task\物品\二次飞升丹.txt`. The remake keeps those grants on purpose: `task_ir::ascension_exp_pills` comments out only the 经验丹 grants (sv/task_ir/ascension_exp_pills.rs:1-11).
- **Remake.**
  - The pack also contains all four pills: `ASCENSION_PILLS` (sv/starter_pack/contents.rs:37-38), added at sv/starter_pack/open.rs:69-71.
  - A character who uses them in order ends up with spare bound 二次, 三次 and 四次飞升丹. Each spare refuses on use (只有…飞升玩家才能使用), cannot be traded, and only takes bag slots.
  - The description overlay promises both sources at once: 并获得1颗二次飞升丹 and similar lines (sv/item_description_fixes.rs:32, 37, 42), and 一次至四次飞升丹 for the pack (:52).
- **Fix.** Either put only 一次飞升丹 in the pack, or comment out the next-pill grants in the same pinned-script overlay. Then update the descriptions to match.
- **Regression:** yes, 137274994 and 195328153. This is a product inconsistency rather than a hard bug.

**状态：已修复（68dced2d2；用户决定：礼包只给一次飞升丹，其后每颗飞升丹给出下一颗；礼包说明同步修改；已有角色手里的备用丹不动）**

### POST-07: A ground click while vending shows no click marker (S4)

- **Original.** In `KmGame::OnMouseDown`, a ground click first calls `SetMousePos(X, Y)`, which spawns the `\Skill\效果\界面\001.txt` marker (C/GameMain.cpp:713, 4247-4254). Next comes the Shift companion branch, and only then `if (m_Spc.m_OnSale) return;` (C/GameMain.cpp:729-734). A vending player sees the marker and does not move.
- **Remake.** `apply_pointer_click` returns `None` when `frame.world.on_sale` is set (cl/src/game_render/input/pointer/mod.rs:236-238). `world_pointer` spawns the marker only for `Some(GroundClick)` (pointer/mod.rs:57-60), so vending players never get a marker.
- **Fix.** Return `Some(GroundClick { cell, follow: false })` from the vending branch, the same way the Ctrl and Alt branches do.
- **Regression:** no. The WORLD-12 fix (2ecb3155c) introduced it as written; later commits did not change it.

**状态：已修复（68dced2d2；摆摊时点地面与原版相同：先出点击标记（SetMousePos），再因摆摊不移动）**

## 3. Re-check of findings marked 已修复

How each fix was checked:

1. Read the fixing commit (`git show`).
2. A script searched the HEAD tree for every substantive non-test line the commit added. Every line that was missing traced back to a refactor that kept the behaviour. Examples:
   - the 2d0723c06 size-ratchet split moved code into `from_ui_verb.rs`, `reduce/chat.rs`, `reduce/slots.rs` and `view/shelf_tooltip.rs`
   - chat-log capping moved to `chat_route::push_capped_line`
   - `add_source_friend_favor` now returns `FriendFavorOutcome`
   - the CHAT-10 template filter was replaced on purpose by the `item_receipt` flag (WORLD-11, 7fffbb8f7)
   - the option array grew from 25 to 26 because `ErrorReports` was appended last, so no index moved
3. Read every later commit that touched a fixed area, especially world zoom, settings, reconnect, catalogue asset, team grace and the survey fixes.

| Report | All 已修复 still fixed? | Notes |
|---|---|---|
| shop-trade.md | yes | The catalogue asset carries the same S2cCatalogue frame, so SHOP-03 and SHOP-07 are unaffected |
| items-equipment.md | yes | 7a7169733 extends the ITEM-04 refusal (炼化 at score 19) without breaking it |
| social.md | yes | Team grace keeps the SOC-06 accept recheck. `is_full` counts held slots. 退出游戏 still runs `leave_team_with_notices` |
| character-skills.md | yes | CHAR-09/CHAT-28: the stage-first ranking from 7a7169733 is used by both the panel and the top ten |
| chat-logs.md | yes | |
| login-system.md | yes | SYS-01, SYS-04 and SYS-10 are the fixed ones. SYS-08 and SYS-09 have no 状态 line of their own; the line at login-system.md:136 belongs to SYS-10. Both are still open at HEAD (Esc always toggles Exit; only a ground click cancels the countdown) |
| npc-quests.md | yes | QUEST-01..06: GiveItem still goes through `receive_script_reward_item` |
| world-combat.md | yes | WORLD-02 and WORLD-03 survive 画面缩放 (`plane_to_unzoomed` before the hit test; ForcedAttack on the zoomed cell). WORLD-01 lines are skipped on a full World snapshot, so reconnect prints no spurious lines. WORLD-12: see POST-07 |

**No 已修复 item regressed.**

## 4. Candidates dropped after checking the original

- **The 10-minute online tick (favor, natural wear, free world-chat line) is skipped while the player is dead** (sv/session.rs:4140 `&& !player.dead`). Dropped: the remake matches the original.
  - `SpcOnTimer` returns early for a dead character (`if (Spc->m_State == NPC_DIE) { … return; }`, S/GameMain.cpp:11805-11809), before the 600 s block at :12263.
  - The hourly guild-EXP block at sv/session.rs:4166 matches for the same reason.
- **恢复默认 bypasses the per-option toggle events.** Dropped: `UiEvent::ToggleSystemOption` only flips the stored bool (cl/crates/core/src/reduce.rs:1399-1402). Every consumer reads `system_options` directly, so overwriting the array does the same thing.
- **A team dissolves when its last present member leaves, while members are still in grace.** Dropped: the original has no grace at all, so a dropped member would already have left. The leftover `absent_index` entry is cleaned up on resume.
- **`GoldUpdateSessionEvent` overwrites gold with an absolute balance** (sv/session.rs:6506-6544). Not live: nothing sends on that channel. If something starts sending on it, it could lose concurrent gold changes.
