# 物品与装备 — parity audit against the original C++ (2026-11-22, read-only)

Original source: `~/projects/xlqy/xlqy2` (GameClient/Src, blade2/src, GameServer/Src).
Remake: `xlqy-game/`. I read the working tree as it was, including uncommitted changes (for example, the in-progress `shop_price` tooltip line).
Paths below are relative to those roots. "Remake" means the Bevy client (`client/`) and the server (`server/crates/server`) unless noted otherwise.

`docs/cpp-parity-code-review-2026-11-14.md` is no longer in the tree: it was removed in fadcbb2a5. I read it from git (`fadcbb2a5^`). Its items I1–I10 (trade, PK drop, bag size 200, stack size 10000, pickup overflow) are not re-reported here. That review confirmed that the buy/sell formulas, repair and identify costs, equip requirements and item stat formulas match the original. I re-checked them against the current code and they still match.

The remake also adds intended systems: equipment v2, the uncapped gem inlay (镶嵌 opens its own panel), batch recycle, 洗练, the 欧冶子 upgrade, the 强化保底 guarantee, potion scaling and pet/mount progression. These are not reported as disparities.

## Coverage

| Original window / handler | File:lines read | Behaviours checked |
|---|---|---|
| `KmItem::DrawHintPos`: the item tooltip (every line, order, colour and condition) | blade2/src/KmItem.cpp:329-994 | 48 |
| `KmItem::FindData`: stat formulas (pet level, 品类, 认主, 类别, 强化 1.15^n) | blade2/src/KmItem.cpp:75-232 | 8 |
| `KmItem::CanEquip`, `MergeItem`, `UseItem` | blade2/src/KmItem.cpp:1001-1154 | 14 |
| `KmEquip`: equipment window (layout, gold, 6 stats, 摆摊/加锁 buttons, clicks, Ctrl split, Alt name, repair/identify cursors, hover colours, drop/destroy, split, use, auto-equip, pet naming, binding) | GameClient/Src/Equip.cpp:1-816 | 46 |
| `KmItemMenu`: 7 rows and their rules | GameClient/Src/ItemMenu.cpp:1-137 | 14 |
| `KmSeeItem`: inspecting another player's gear | GameClient/Src/SeeItem.cpp:1-122 | 6 |
| `TItemEditForm` (debug editor, `m_Debug == 100`) | GameClient/Src/ItemEdit.cpp, Equip.cpp:760-801 | 1 (n/a) |
| `KmCombined`: life-skill window (21 operations, lists, confirms, client pre-checks, 强化 confirm) | GameClient/Src/Combined.cpp:1-1337 | 72 |
| `KmShop::SaleItem` (as reached from the item menu's 出售 row) | GameClient/Src/Shop.cpp:207-229 | 3 |
| Server: `KsItem` (LoadData, MergeItem, InitItemData, IsOutOfDate, UseItem) and `KsItemList` | GameServer/Src/KsItem.cpp:1-353, KsItemList.cpp:1-163 | 16 |
| Server commands: 装备加锁/解锁, 装备认主, 鉴定/全部鉴定, 修理/全部修理, 销毁物品, 放生宠物, 命名宠物, 准备使用, 看装备, 合成 | GameMain.cpp:8834-9300, 9495-9505, 6350-6378, 11486-11518, 13044-13246, 14118-14175, 14428-14445 | 34 |
| Server: RecvDropItem, PickUpItem, RecvPickItem, RecvUseItem, RecvMergeItem, SpcUseItem, RecvSellItem | GameMain.cpp:2793-3140, 7928-7980, 19787-19870 | 22 |
| Server: SpcEquipItem, CheckEquipItem, SpcCanEquipItem, TopLevel | GameMain.cpp:103, 12549-12608 | 9 |
| Server: CombinItem dispatch, CombRefine, CombSublime, CombRelive, CombTame, CombRepair, CombCheckUp, CombDestroy, Master, EnhanceSpcItem | GameMain.cpp:14620-14706, 15353-15730, 20595-20676 | 41 |
| Server durability: SubEquipWear, SubWeaponWear, SubAllItemWear, the 10-minute online tick | GameMain.cpp:12263-12270, 13868-13960 | 6 |
| Remake web companion: item drawer (`web-companion/src/ui/items/ItemDrawer.tsx`) | — | 6 |
| **Total** | | **≈346** |

## Findings

Severity: **S1** blocks or breaks play, or loses items or money. **S2** wrong numbers, wrong rules or missing information. **S3** missing text or UI detail. **S4** cosmetic.

**Counts:** S1 2, S2 8, S3 7, S4 7 (24 in all).

---

### ITEM-01 — S1 — 分解, 精炼, 炼化 and 升华 cannot be started from the 生活技能 window
- **Original.** For operations 9–15, `UpdateComb` lists every section of 合成/分解/精炼/镶嵌/炼化/升华.txt (Combined.cpp:184-196). `CombItem` → `BeginItem` sends `合成 <action> <name>` (Combined.cpp:347-389, 452-487, 530). Decompose, Epurate, Refine and Sublime never need a selected name: the server works on the first item in the box (GameMain.cpp:14637-14665, 15382, 15482).
  - For 精炼, list 3 shows `中品需要 N … 极品需要 N` (Combined.cpp:249-261).
  - For 炼化 and 升华, it shows `提升品质类别 / 消耗一定金钱 / 消耗一定元神` (Combined.cpp:263-269).
- **Remake.**
  - `craft_start::needs_recipe` is true for every operation except 13 and 16–21 (client/crates/core/src/craft_start.rs:24-26).
  - `request()` returns `None` when no recipe is selected (craft_start.rs:48-51), and `popup()` returns `None` for an empty recipe (craft_start.rs:61).
  - Recipe rows come only from `CraftingCatalogue::recipe_definitions`, which covers `recipes` with actions 0–9 (server/crates/server/src/crafting.rs:360-393; data/items/crafting.json action counts: 0–9 only).
  - The client fills lists 2 and 3 only from those rows (client/crates/core/src/view.rs:857-893).
  - So for actions 10, 11, 14 and 15, list 2 is empty and 开始 does nothing (client/src/screen_ui/life_skill/view.rs:323-331). The server would run them without a recipe (crafting.rs:2132-2137). Only 镶嵌 (12) gets the new inlay panel, which is intended.
  - No test covers this path: `client/crates/core/tests/skill.rs:211-260` only exercises recipe operations.
- **Fix.**
  - In `craft_start.rs`, make `needs_recipe` true only for `0..=9` (12 is routed to the inlay panel). Let `request()` send an empty name for 10, 11, 14 and 15. Accept the empty name in `client/crates/app/src/command/from_ui.rs:244`.
  - Optionally publish the pseudo-sections as recipe rows and render the fixed requirement lines: 精炼 材料/宝石 with `X品需要 N` from `epuration.requirements_by_target_quality`; 炼化 材料/宝石/装备; 升华 宠物; 分解 by item name. Render them in `view.rs::build_life_skill`.
- **状态：已修复（95d894ea1）** 分解/精炼/炼化/升华发送空名称；炼化/升华的确认框由服务端生成（ITEM-04）。

### ITEM-02 — S1 — 使用 on a 符纸-kind item (kind 13: 符纸, 画魂纸, 桃木纸) destroys one for nothing
- **Original.** `KmItemMenu` 使用 calls `KmEquip::UseItem` (ItemMenu.cpp:74-81). That handles only FOOD (11), PETFOOD (12) and TASK/OBJ (14/15); kind 13 falls through and nothing is sent (Equip.cpp:626-678). The server's `ITEM_CHARM: Item->UseItem(Num)` (GameMain.cpp:19837-19839) is therefore unreachable from the client. The item list has three kind-13 items (Usr/GameServer/Data/ItemList.txt).
- **Remake.** Menu row 0 always sends `use` for a bag slot (client/crates/core/src/reduce.rs:262-266). `inventory::use_item` matches `13 => {}` and then runs `consume_one` (server/crates/server/src/inventory.rs, the `match item.kind` block after `vending`). One item is lost with no effect.
- **Fix.** In `inventory.rs::use_item`, map kind 13 to `Err("item-not-usable")`. Optionally also make the client's row 0 do nothing for kinds below 11 and for 13, as the original does (`m_Kind >= ITEM_FOOD`, and the UseItem branches).
- **状态：已修复（95d894ea1）**

### ITEM-03 — S2 — The item tooltip has no 卖出价格 (and the shop line is not the original 买入价格)
- **Original.** `DrawHintPos` (KmItem.cpp:439-472) draws one price line, in white `Color[0]`:
  - For every item the player owns (`m_SellCost = TRUE` from `GetNetMsg`, KmItem.cpp:257): `卖出价格 X`, where X = `(m_Cost/2) << m_Class`. When the item is unidentified: `(m_Cost/4) << m_Class`. For a stack: `卖出价格 X×N`.
  - For shop shelf items: `买入价格 N`, or `买入价格 N元宝`.
  - It comes after 数量 and 摆摊标价, before the requirements. It appears in every window: equipment, storage, trade, inspect and craft.
- **Remake.**
  - `ItemTooltip` has no sell field. `item_tooltip_for_instance` sets `shop_price: 0` (client/crates/core/src/view.rs:322), so owned items never show a price.
  - The uncommitted change adds `价格 {N} 金钱/元宝` in yellow, for shop shelves only (client/crates/core/src/item_hint/head.rs:89-99; shop/projection.rs:71-75).
  - This is the player-facing "我的东西值多少钱看不到" gap, the same complaint as 商店不展示花费.
- **Fix.**
  - Add `sell_unit: i64` (computed from `def.base_price`, `item_class` and `unidentified`) to `ItemTooltip` in `view/item_tooltip.rs` and `view.rs::item_tooltip_for_instance`.
  - In `head.rs`, emit `卖出价格 {x}` or `卖出价格 {x}×{qty}` in `HintTone::White` for owned items. For the shop, change the line to `买入价格 {n}` / `买入价格 {n}元宝`, also in white.
  - Optionally add `item_definition_tooltip`.
  - The tooltip value is the base price; the server's actual proceeds also apply the durability and PK discounts, as in the original.
- **状态：已修复（4d8c08301）** 与 SHOP-02/SHOP-03 同一处修复。

### ITEM-04 — S2 — The 炼化 and 升华 confirms do not show their cost
- **Original.**
  - `CheckRefine`: `炼化%s需要金钱%d，元神%d。确定开始炼化吗？`, with gold and numen including the 等级N and 强化N multipliers (Combined.cpp:1187-1246). It refuses with `此物品已经无法炼化` or `此物品无法炼化`.
  - `CheckSublime`: `升华宠物需要等级%d，金钱%d，元神%d。确定开始升华么？` (Combined.cpp:1248-1282). It refuses with `此宠物已经无法再升华` or `只有宠物才能升华`.
- **Remake.** A generic `确定要执行该生活技能吗？` (client/crates/core/src/craft_start.rs:97-99; the comment there notes that the client has no ini tables).
- **Fix.** Do what 强化 already does (`SourceEnhancementPrompt`, crafting.rs:970-1050): add a server-built prompt from `refinement_step_cost` (crafting.rs:1060-1072) and the sublimation table. Send it like `enhance_confirm` and show it via `craft_start::enhance_confirm`-style modal. Together with ITEM-01.
- **状态：已修复（95d894ea1）**

### ITEM-05 — S2 — The item lock does not block life skills
- **Original.** `CombItem` stops with `物品已经加锁，无法使用生活技能。` while `GpEquip->m_Locked` (Combined.cpp:309-314). The server additionally guards 销毁 (`CombDestroy`, GameMain.cpp:15712-15716).
- **Remake.** `craft_start::popup` has no lock check (craft_start.rs:60-116). The server's `C2sMsg::Craft` (server/crates/server/src/session.rs:19431-19520) and `crafting::execute` check `item_lock` only in `destroy_item` (crafting.rs:2062-2065). A locked player can 分解, 炼化, 精炼, 认主, 强化 and so on.
- **Fix.** Return the notice `物品已经加锁，无法使用生活技能。` from `popup()` when `world.item_locked`, and also from `enhance_confirm`. Preferably reject `item-lock` for every action at the start of `crafting::execute` as well.
- **状态：已修复（95d894ea1）**

### ITEM-06 — S2 — The lock cannot be removed permanently, and the double password entry is missing
- **Original.**
  - Locking asks `输入加锁密码：` and then `重复输入密码：`. A mismatch gives `两次输入的密码不一致！` (Equip.cpp:58-88).
  - Locking with an empty password permanently erases the stored password and replies `装备锁定已经永久解除` (GameMain.cpp:11486-11494).
  - `装备解锁` clears only the runtime bit (11503-11517), so a password lock comes back on the next login (6976-6979).
- **Remake.** A single prompt (client/crates/core/src/reduce.rs:234-248). `set_lock` rejects an empty password as `invalid-lock-password` (server/crates/server/src/item_commands.rs:213-216). There is no way to delete the durable password, so the lock returns at every login forever (session/lifecycle.rs:99).
- **Fix.**
  - Client: add the second `重复输入密码：` step and the mismatch notice, using a new modal verb.
  - Server (`item_commands::set_lock`): when `lock && password.is_empty()`, clear `item_lock` and `item_lock_password` and reply `装备锁定已经永久解除`.
- **状态：已修复（95d894ea1）** 空密码只在未加锁时生效（原版客户端也只在未加锁时提示加锁）；锁定中不能不输密码直接解除。

### ITEM-07 — S2 — No refusal for changing the mount while riding, or for 礼服 outside the standing state
- **Original.** Two client-side checks, on both the click path and auto-equip (Equip.cpp:215-231 and 698-708):
  - While riding, clicking equipment slot 8 (in or out) gives `请下坐骑后再更换坐骑`.
  - An outfit with `m_Equip > 2048` requires `NPC_STAND` and not riding: `只有在站立状态下才能穿礼服`.
- **Remake.**
  - `equipment::validate_equippable` and `move_item` / `equip_from_bag` / `unequip_to_bag` have neither check (server/crates/server/src/equipment.rs:278-353, 673-800).
  - The session handlers do not add them (session.rs:18501-18690).
  - The 礼服 text exists only as a known system-message string (client/crates/core/src/action_feedback/local_system.rs:26).
- **Fix.**
  - In `equipment::move_item`: if either endpoint is equipment slot 8 and `player.is_mounted()`, reject with `mount-change-while-mounted` → `请下坐骑后再更换坐骑`.
  - If the definition's `equip_id > 2048` (礼服) and the player is mounted or not standing, reject with `formal-wear-requires-stand` → `只有在站立状态下才能穿礼服`.
  - Add both codes to `action_feedback/wording/items.rs`.
- **状态：已修复（95d894ea1）**

### ITEM-08 — S2 — The item menu's 销毁 uses the stricter ground-drop rules and the wrong texts
- **Original.**
  - Menu 销毁 refuses only two cases: locked, `装备已经锁定，解锁后才能销毁物品。`; and 认主, `物品已经认主，请使用生活技能销毁。`. Otherwise it confirms `确定要销毁这件物品吗？` and sends `销毁物品` (ItemMenu.cpp:110-122). The server checks only the lock and an unexpired 藏珍阁 item (GameMain.cpp:14143-14163).
  - So 法器 and higher equipment and task items can be destroyed from the menu. Only the cursor drop (`KmEquip::DropItem`, Equip.cpp:371-389) refuses task, 认主 and class items, with `此物品不可丢弃，可使用生活技能进行销毁。` and the lock text `物品装备已经加锁，无法销毁。`.
- **Remake.**
  - Row 6 calls `request_item_destroy` and sends `drop` (client/crates/core/src/reduce.rs:331, 1468-1480), which reaches `inventory::discard_item`. That also refuses `!can_drop` (task kinds), `item_class != 0` and bound items (server/crates/server/src/inventory.rs:713-758).
  - Every refusal shows the ground-drop text (client/crates/core/src/action_feedback/wording/items.rs:6-10).
- **Fix.** Add a menu-destroy variant, for example a `menu: bool` flag on the drop command or a new `ItemCommand::Destroy`, that checks only the lock, bound and unexpired cash-shop item, with the menu texts above. Keep `discard_item` for the cursor/ground path.
- **状态：已修复（95d894ea1）**

### ITEM-09 — S2 — The item menu's 出售 sells without a shop open
- **Original.**
  - Without the shop window open: `商店买卖时才可出售` (ItemMenu.cpp:98-103).
  - `KmShop::SaleItem` refuses with `此物品不可出售！` (FLAG_SALE or 认主) and `回城后才能出售！`, with no confirm (Shop.cpp:216-229).
- **Remake.** Row 5 always sends `InventoryItem{Sell}` (reduce.rs:306-327). That becomes `SellItem{shop_id:"", npc_id:""}` (client/crates/app/src/command/from_ui.rs:91-96), which the server routes to `shop::sell_inventory`: a city-only path meant for the 仙侣助手 auto-sell (session.rs ~18925-18936; shop/inventory_sale.rs:1-22). So any town map works with no shop.
- **Fix.** In `reduce.rs` row 5, if the shop window or service is not open, show the notice `商店买卖时才可出售`. When it is open, send the open shop's `shop_id`/`npc_id`. Leave the shop's own checks to the shop audit.

**状态：已修复（c080da004）**

### ITEM-10 — S2 — Natural armour wear (单位伤害) every 10 online minutes is not implemented
- **Original.** `if (m_OnlineTime % 600 == 0) SubEquipWear(Spc, 0, TRUE)` (GameMain.cpp:12263-12269). `SubEquipWear` adds `m_NuitHurt` (`单位伤害`, loaded at 8117) to `m_Hurt`. Durability drops by 1 when the total reaches `伤害`, and the piece then rotates to the list tail (13868-13901).
  - Example: 暗龙冠 has 伤害 2400 and 单位伤害 480, so it loses 1 durability per 50 minutes online.
- **Remake.**
  - The comment at server/crates/server/src/session.rs:3855-3857 says "No selected item sets 单位伤害, so the natural wear adds 0", and nothing runs.
  - That is wrong: 264 catalogue items have `unit_hurt > 0` (xlqy3/data/items/catalogue.json, for example 暗龙冠 `hurt_max 2400`, `unit_hurt 480`). `tools/parity_audit/equipment.py:70,273` checks that the field is copied into `catalogue.fbs`, and `items.rs:719` reads it.
  - `equipment::sub_equip_wear` has no natural-wear parameter (equipment.rs:217-255).
- **Fix.** Add `natural: bool` to `sub_equip_wear`; when it is set, add `definition.stats.unit_hurt`. Call it from the per-second online tick at `online_seconds % 600 == 0`, for living players, next to `world_chat::tick_minute`. When something breaks, publish the durability and state changes.
- **状态：已修复（95d894ea1）**

### ITEM-11 — S3 — The life-skill pre-checks for 认主, 复活, 驯化, 修理 and 鉴定 are missing
- **Original.** Each refusal stops before the confirm and the 3-second timer:
  - 认主: `该物品已经滴血认主`, and `生命太少不能滴血认主` when life < 100 (Combined.cpp:887-904).
  - 复活: `请放入要复活的宠物` (1033-1046).
  - 驯化: `宠物死亡无法驯化`, `没有需要驯化的宠物` (1048-1066).
  - 修理: `您的物品无需修理` (1068-1081).
  - 鉴定: `您的物品无需鉴定` (1083-1096).
  - 销毁: `请放入要销毁的物品` (1284-1290).
- **Remake.**
  - `popup()` confirms every one of these unconditionally (craft_start.rs:93-105).
  - On the server, `revive_pets`, `tame_pets`, `repair_items` and `identify_items` report success (`pet-revive-complete` 宠物已经复活, `repair-complete` 修理完成, and so on) even when nothing changed (crafting.rs:1941-2060).
  - `tame_pets` tames a dead pet. In the original, the client refuses it; server-only acceptance there was a client-gated path.
  - `bind_item` has no life ≥ 100 check (crafting.rs:1741-1775).
- **Fix.** Add the pre-checks to `craft_start::popup`, from `LifeSkillView.slots` plus character life, as notices. The `item-does-not-need-repair` and `item-already-identified` texts already exist in `wording/items.rs`. Optionally return those failure reasons from the server when `changed == 0`.
- **状态：已修复（95d894ea1）** 服务端执行时拒绝：认主时生命不足 100、没有要复活/驯化的宠物、驯化死亡宠物、无需修理、无需鉴定。

### ITEM-12 — S3 — Life-skill and 炼化/升华 refusal texts differ from the original
The original texts are server or client lines. The remake maps a shared reason code to a different sentence (client/crates/core/src/action_feedback/wording/crafting.rs, items.rs).

| Case | Original (file:line) | Remake text |
|---|---|---|
| Making equipment, skill level too low | `您的等级不够，无法制造这件装备` (Combined.cpp:557) | `生活技能等级不足，无法采集此目标` (the gathering text) |
| Making medicine, skill level too low | `您的等级不够，无法炼制这种丹药` (618) | same gathering text |
| Missing material | `缺少材料%s或数量不正确` (586, 642) / `没有%s或数量不正确` (717, 874) | `材料数量不足` / `请放入宝石` |
| Artifact material | `神器材料无法用来制造` (580) | `不能使用神器材料` |
| 分解, wrong kind | `只有装备才能分解` (659) | `只有装备才能被分解` |
| 分解, level | `主角等级太低无法分解` (664) | `人物等级不足` |
| 分解, 神器 | `神器装备不能被分解` (669) | `神器不能被分解` |
| 分解, no rule | `这件装备不能分解` (677) | `这件装备不能被分解` |
| 精炼, unidentified | `未鉴定的物品不能被精炼` (742) | `未鉴定的物品无法进行此操作` |
| 炼化 / 升华, unidentified | `未鉴定的物品无法炼化` / `…升华` (GameMain.cpp:15398, 15497) | `未鉴定的物品无法进行此操作` |
| 炼化 / 升华, at maximum | `您的物品无需炼化` / `…升华` (15404, 15503) | `物品品质已经达到上限` |
| 炼化 / 升华, level | `炼化此物品需要角色达到%d级` / `升华…` (15408-15411, 15507-15510) | `人物等级不足` (no number) |
| 炼化, stack | `一次只能炼华一个物品` (15414) | `一次只能放入一个物品` |
| 炼化, wrong kind | `没有可炼化的物品` (15430) | `此物品无法炼化` |
| 升华, not a pet | `没有可升华的物品` (15521) | `只有宠物才能升华` |
| 炼化 / 升华, gold | `金钱不足，无法炼化` / `金钱不足，无法升华` (15443, 15538) | `金钱不足` |
| 升华, numen | `元神不足，无法升华` (15544) | `元神不足，无法炼化` (**wrong verb**) |
| 炼化 / 升华, zero cost | `无法炼化` / `无法升华` (15458, 15549) | `此物品无法炼化` / `无法升华` |
| 镶嵌, level | `您的等级不够，无法做这类镶嵌` (796) | `人物等级不足`. 镶嵌 now uses the new panel; listed only for the legacy path |

- **Fix.** Make the reasons operation-specific on the server (for example `refine-player-level-too-low:<n>`, `sublime-insufficient-numen`, `make-skill-level-too-low`, `medicine-skill-level-too-low`, `missing-material:<name>`), or pass the operation along. Map them to the original sentences in `wording/crafting.rs`; level numbers go through `wording/numeric.rs`.
- **状态：已修复（7fffbb8f7）** 表中每种拒绝都用独立原因码，对应原版文字；等级数字与材料名随原因码下发。

### ITEM-13 — S3 — The recipe list shows every recipe, and by output name
- **Original.**
  - For operations 0–8, list 2 is empty unless the skill is learned and active, and shows only sections with `等级 <= skill level` (Combined.cpp:213-228).
  - Entries are the section names (`SecNode->m_Name`).
- **Remake.** Every recipe of the operation is listed, regardless of whether the skill is learned or its level (client/crates/core/src/view.rs:857-893). Each line shows `output_item_name` (client/src/screen_ui/life_skill/view.rs:176-198).
- **Fix.** Filter in `build_life_skill` with `learned_skill_level >= required_skill_level` (and the skill learned) for actions ≤ 8, and display `recipe.recipe`, the section name.

**状态：已修复（7d1cd2160）**

### ITEM-14 — S3 — Ctrl+click split and Alt+click name-to-chat are missing in the bag
- **Original.** Left-click on a bag item with nothing held:
  - Ctrl opens `SplitItem` (`输入拆分数量：`).
  - Alt inserts `m_DispName` into the chat box.
  - (Equip.cpp:277-291)
- **Remake.** `slot()` emits a plain `SlotClicked` with no modifier state (client/src/screen_ui/inventory/view.rs:273-293). Neither shortcut exists in `reduce.rs`.
- **Fix.** Read `ui.input(|i| i.modifiers)` in `inventory/view.rs::slot`. Emit an `OpenSplitPrompt(slot)` event (reusing the menu's row-4 modal) and an `InsertChatText(name)` event (chat-box draft) in `reduce.rs`.

**状态：不修（功能缺口（Ctrl 拆分 / Alt 发送物品名））**


### ITEM-15 — S3 — There is no green/red can-equip highlight while holding an item over an equipment slot
- **Original.** While an item is held, the hovered equipment slot frame is drawn green if `CanEquip` passes and red if not. Bag slots are drawn green (Equip.cpp:332-359, drawn by `DrawRect` at 165-166).
- **Remake.** Every hovered slot gets the same GOLD stroke (client/src/screen_ui/inventory/view.rs:268-271).
- **Fix.** When `world` has a carried item and the slot is `SlotRef::Equip`, compute the tooltip's `req_met` plus kind/slot match, and stroke `rgb(0,255,0)` or `rgb(255,0,0)`. Use green for bag slots.

**状态：不修（功能缺口（装备栏可装备高亮））**


### ITEM-16 — S3 — Texts and pre-checks for 命名, 认主 and 拆分 in the item menu
- **Original.**
  - 命名 refuses locally with `只有宠物才可以命名。` and `宠物认主之后才可以命名。` before prompting `输入宠物名称：` (Equip.cpp:744-758). The server refuses with `输入文字不合法` (GameMain.cpp:14436).
  - 认主 confirms `确定对这件物品进行滴血认主吗？`. It then refuses locally with `此物品已经认主。` and plays the effect (ItemMenu.cpp:92-94; Equip.cpp:803-814).
  - 拆分 prompts `输入拆分数量：` and accepts 1..=m_Num, so the whole stack is allowed (Equip.cpp:501-514).
- **Remake.**
  - The prompt is `请输入宠物名称：`, shown even for non-pets; the server then refuses (reduce.rs:270-281).
  - The confirm is `确定将【X】认主？` (reduce.rs:283-292). An already-bound item gets the server text `该物品已经认主`.
  - The prompt is `请输入拆分数量（1-{qty-1}）：`, and the server rejects `quantity >= qty` (reduce.rs:295-303; inventory.rs `split_item`).
  - An invalid pet name shows `宠物名称不合法`.
- **Fix.** Use the original strings in `reduce.rs`. Run the pet/bound pre-checks from `menu.item` before opening the modal. The split upper bound is optional, because the remake splits into a bag slot rather than onto the cursor.

**状态：已修复（7d1cd2160）**：拆分上限仍为数量-1（重制版拆到背包格）

### ITEM-17 — S3 — Use and equip refusal texts while riding and for expired items
- **Original.**
  - Use while riding: `在坐骑上不能使用该物品` (Equip.cpp:593-596).
  - Equipping an expired item: `该物品已经过期无法装备。` (Equip.cpp:238, 715). Using one: `该物品已经过期无法使用。` (610).
- **Remake.**
  - `mounted` maps to `坐骑状态不能执行此操作` (client/crates/core/src/action_feedback/wording/combat.rs:24).
  - Equip and use share the `expired` text `该物品已经过期无法使用。` (wording/items.rs:12-13; equipment.rs:349-351).
- **Fix.** Use distinct reasons: `item-use-mounted` → `在坐骑上不能使用该物品` (inventory.rs `use_item`), and `equip-expired` → `该物品已经过期无法装备。` (equipment.rs).

**状态：已修复（7fffbb8f7）**

### ITEM-18 — S4 — The lock button label and the 加锁 / 解锁 refusal texts
- **Original.** 销毁 from the menu while locked: `装备已经锁定，解锁后才能销毁物品。`. The server: `装备已经加锁`.
- **Remake.** Covered by ITEM-08. Unlocking shows `装备没有加锁`, and locking twice `装备已经加锁`; these are remake additions, which is fine. The lock button label switches to `解锁` (inventory/view.rs:119-124), while the original always reads `加锁` (Equip.cpp:128). Optional fix: keep the label fixed at `加锁` in `inventory/view.rs`.
- **状态：已修复（89419c438）**

### ITEM-19 — S4 — Item-menu geometry, colours and scope
- **Original.** 40×105 with 15 px rows, white `(250,250,250)` text and yellow `(255,255,0)` hover (ItemMenu.cpp:43-54). Opens only on bag items, and not in repair or identify mode, where a right-click cancels the cursor instead (Equip.cpp:303-321).
- **Remake.** 54×146 with 20 px rows and GOLD `(235,203,139)` hover (inventory/view.rs:346-351, 389-393). It also opens on equipment slots, where only 销毁 does anything (reduce.rs row guards).
- **Fix.** Match the constants in `draw_item_menu`. Emit `OpenItemMenu` only for `SlotRef::Bag`, and not while `shop_service` is active.

**状态：不修（仅布局几何与颜色差异）**


### ITEM-20 — S4 — The remake explains refusals that the original was silent about
- **Original.** Silent in these cases: use with wrong sex, profession or level (Equip.cpp:614-622); `CanEquip` failures (KmItem.cpp:1001-1035); 使用 on equipment, gems or materials (ItemMenu.cpp:75); repairing an item that does not need it (Equip.cpp:270); single-item repair with too little gold (GameMain.cpp:13094-13146).
- **Remake.** It shows `sex-requirement` and similar reasons (wording/items.rs:41-50), `此物品需要装备后使用`, `此物品不能使用`, `您的物品无需修理` and `金钱不足`.
- **Note.** Informational; the extra feedback is probably worth keeping. If strict parity is wanted, suppress these in `action_feedback`.

**状态：不修（重制版多给出拒绝原因，属改进）**


### ITEM-21 — S4 — The 需要等级 line shows for level-0 items with stars
- **Original.** `if (m_Level)` hides the line when the base level is 0, even if the item has stars (KmItem.cpp:496).
- **Remake.** Tests `req_level > 0`, where `req_level` already includes stars×2 (item_hint/head.rs:134-145; view.rs:255).
- **Fix.** Carry the base level and test that instead.
- **状态：已修复（89419c438）**

### ITEM-22 — S4 — A second ring auto-equips into 戒指2
- **Original.** `AutoEquipItem` always targets slot 2 (戒指1) and swaps the worn ring (Equip.cpp:691-742).
- **Remake.** Picks slot 3 when 戒指1 is occupied and 戒指2 is empty (server/crates/server/src/equipment.rs:756-761).
- **Fix.** Optional. Remove the branch for strict parity.
- **状态：不修（89419c438 曾改为原版行为，玩家反馈戴第二个戒指会摘掉第一个，已恢复为第二个戒指自动戴到空的戒指2）**

### ITEM-23 — S4 — The old 镶嵌宝石 x/y line is replaced
- **Original.** `镶嵌宝石 m_Gem/m_GemMax`, white, for class > 0 equipment of kind ≤ weapon (KmItem.cpp:597-603).
- **Remake.** `宝石镶嵌 共N次`, cyan, plus `镶嵌：…` lines for the new uncapped inlay (item_hint/body.rs:57-67, stats.rs:69-76). `gem_count` from legacy 镶嵌 is no longer displayed.
- **Note.** An intended new system, listed only for completeness.
- **状态：不修（有意的新镶嵌系统，审计已注明仅作记录）**

### ITEM-24 — S4 — The web companion lacks 命名, 认主 and 加锁
- **Remake.** The companion's item drawer offers 使用, 装备, 出售 (shop open only), 存入, 交易, 移动, 拆分 and 丢弃 (web-companion/src/ui/items/ItemDrawer.tsx:22-80). It has no 命名, 认主 or 加锁/解锁, and no 卖出价格 (it relies on the same `hint_lines` as ITEM-03).
- **Fix.** Optional; it is a companion UI. The fix for ITEM-03 carries over automatically.

**状态：不修（网页伴侣功能缺口）**

### Original bugs (n/a: neither copied nor fixed)
- `UpdateComb`: the `Index >= 9 && <= 15` branch shadows the `Index == 12` branch, which filters by player level, so the 镶嵌 list was never level-filtered (Combined.cpp:184-212).
- `CheckUpItem` charges `(cost/4) << class` per item, while `CheckUpAllItem` and `CombCheckUp` charge `(cost/2) << class` (GameMain.cpp:13053, 13078, 15688). The remake copies both, which is acceptable (item_services.rs:21-35).
- The client's `CanEquip` uses an ascension floor of `class*10+50` (60–110), while the server uses `TopLevel {60,70,80,90,120,150}` (KmItem.cpp:1012-1017; GameMain.cpp:103). The remake follows the server (equipment.rs:22, 269-276).
- The 元神 requirement is shown red in the tooltip but never enforced, in either the client or the server (KmItem.cpp:1020-1027; GameMain.cpp:12583-12607). The remake matches.
- The typo `一次只能炼华一个物品` (GameMain.cpp:15414).
- The 认主 text `没有『认主符』无法认住绑定` keeps the original typo 认住 (remake wording/items.rs:27, which is correct).

## Verified identical (no finding)
- **Tooltip.**
  - Name `X[类]` in the class colour, and the star rows and their colours (KmItem.cpp:402-419 vs head.rs:55-74).
  - 数量, 摆摊标价 (yellow), and the requirement lines and their red/white colours.
  - 耐久度 (kind ≤ weapon, red at 0), 品质类别 (pet names for pets), 五行 (kind < gem).
  - Food and pet-food rows, the pet block (等级/经验/生命值/忠诚度/命中闪避/物攻物防/法攻法防/元素攻防 colours).
  - 增加命中…法防 (kind ≤ weapon), 提高速度 / 增加幸运 (yellow), the appearance-flag rows (blue/green/purple and their bit numbers).
  - 不可丢弃/交易/出售 (cyan), 已经绑定 vs 已经认主 (yellow), 有效期至, the 10-character description chunks in (128,255,128), and the 物品未鉴定 early return.
  - The colour tables match (inventory/view.rs:520-542).
- **Rules.**
  - Equip requirements, including attributes plus equipment bonuses, wear 0, dead pet and expiry (equipment.rs:278-353).
  - The use checks: dead, riding, the 1-second cooldown, expiry, sex/profession/level, PK 符, 摆摊 for kinds 14/15, and the 4-second 符 preparation from standing.
  - The stack-merge key (kind ≥ gem, name, bound, date, class/quality, limit), bind token use after binding, and the bind effect `效果/任务/004`.
  - The 看装备 carry-grid permission (天眼符/partner/GM, session/projection.rs:63).
  - The costs of 修理/鉴定 (NPC and life skill), 复活 (2+score per level), 驯化, the 强化 prompt and its rules, the 炼化/升华 cost formulas and level gate (score×3), and the 销毁 lock / 藏珍阁 checks in the life skill.

## Could not verify
- Rendering at runtime. I did not run the client: the session rules forbid controlling the user's machine, and I was asked to stay read-only. Pixel geometry (ITEM-19) and hover colours (ITEM-15) come from reading the code.
- The actual `unit_hurt` values in the binary `data/items/catalogue.fbs` (ITEM-10). I inferred them from `xlqy3/data/items/catalogue.json` (264 items non-zero) and from the parity audit `tools/parity_audit/equipment.py`, which asserts the field is copied. Before fixing, confirm one value, for example by printing it for 暗龙冠 from `ItemCatalogue`.
- Whether the text client (`client/crates/core/src/text.rs` `craftstart`) reaches operations 10/11/14/15 another way (ITEM-01 is confirmed for the Bevy window path).
- The quick-bar hint (`DrawQuickHint`, KmItem.cpp:339-349) uses the same `DrawHintPos`. I did not trace the remake's quick-bar tooltip call site, but it should share `hint_lines`.
- The shop window's own buy and sell UI (KmShop) and storage/trade item rules belong to the commerce audit. Here I checked them only as reached from the item menu (ITEM-09).
