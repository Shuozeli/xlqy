# 药品按等级缩放设计（2026-11-16，草案）

Status: implemented 2026-11-16 with the section 6 decisions (see section 7). Scope: kind=11 (food/药品) items that restore
life, mana or thew. Pet food (kind 12), charms and script items are out of scope.

## 1. 问题

### 1.1 原版恢复模型

- `SpcUseItem` (`GameMain.cpp:19819`, `ITEM_FOOD`): `m_TotalAdd[i] += amount` (pending pool
  accumulates) and `m_SecondAdd[i] = amount / m_Time` (rate **overwritten** by the latest potion).
- `SpcOnTimer` (`GameMain.cpp:11829-11842`): each second, if `TotalAdd >= SecondAdd`, add
  `SecondAdd` and subtract it from `TotalAdd`.
- **No cooldown**: spamming only banks pending amount; throughput stays at `amount/时间` of the
  latest potion.
- Every amount is **flat**. No `Task/物品` script heals; the only percentage regen in the source
  is pets while sitting (`LifeMax/100+5`).
- Rust mirrors this: `server/crates/server/src/inventory.rs:845-856` (`use_item`, kind 11) fills
  `effects.food_total`/`food_per_second`; `effects.rs:1234-1256`
  (`tick_player_effects_with_items`) drains them.

### 1.2 Pool model used below

- Formula `formulas.rs:243 apply_source_character_stats` (= `GetSpcState`, `GameMain.cpp:5125`);
  creation stats `db.rs:1237`; points to 释 3 str + 2 body, 儒 4 soul + 1 body, 道 3 soul + 2 body;
  same-tier 凡 gear. L>60 = displayed L in ascension class L//10−6, formula level L+60.
- Only current-life points count, so this is **conservative** (real pools are larger). Each row
  uses the profession with the largest pool of that type (life 道, mana 儒, thew 释).

| L | 10 | 30 | 60 | 70 | 90 | 100 |
|---|---|---|---|---|---|---|
| 道 life | 685 | 1682 | 3654 | 6745 | 8616 | 9460 |
| 儒 mana | 747 | 1743 | 3246 | 5957 | 7717 | 8653 |
| 释 thew | 656 | 1464 | 2672 | 4986 | 6488 | 7302 |

### 1.3 How far flat heals fall

The 60 tier (15 items, 8–10 gold) restores <5% of the pool from L21 and <1% from L61. The
150 tier drops below 5% at L58, and 玉珍散 (550, the best gold-shop life potion) is 6.4% at
L90 with 110 HP/s. The top craftable tiers cannot be made (section 4).

## 2. 规则

```
heal = max(flat, floor(pool_max × pct_bp / 10000))      // per resource; pct in basis points
per_second = heal / 时间                                // unchanged source model
food_total[i]      += heal                               // inventory.rs:852
food_per_second[i]  = heal / duration.max(1)             // overwritten, as in the source
```

- `pool_max` = current `life_max`/`mana_max`/`thew_max` at use; not re-evaluated while
  draining. Each resource of a multi-resource item scales independently. Instant pills
  (炼丹, 时间=1) use the same rule.
- **Unchanged (pct 0):** event, cash and price-0 items (汤圆, 喜糖, 小止血散, 长白参王, 天山雪莲,
  灵芝仙酒, 九转金丹, 冰魄补心丹, 黑玉断续膏, 凌霄醉太白, 三世轮回丹), already 26–77% of pool at L90.
- **Ladder:** tier = price/10−1 for timed foods (8–10 gold = 0 … 110 = 10), the amount's ladder
  position for pills; pct = 2.0% + 0.6% × tier (2% … 8%).
- **Breakpoint pool** (where pct overtakes flat) = flat ÷ pct:

| tier | 0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 9 | 10 |
|---|---|---|---|---|---|---|---|---|---|---|---|
| life flat | 60 | 150 | 240 | 350 | 440 | 550 | 660 | 770 | 880 | 990 | 1100 |
| pct | 2% | 2.6% | 3.2% | 3.8% | 4.4% | 5% | 5.6% | 6.2% | 6.8% | 7.4% | 8% |
| breakpoint pool | 3000 | 5769 | 7500 | 9211 | 10000 | 11000 | 11786 | 12419 | 12941 | 13378 | 13750 |

With the modelled pools (≤ 9.5k), the ladder lifts tiers 0–3 and leaves tiers ≥ 4 on their
flat value. That is intentional: it is a floor, not a re-ranking. With real cumulative pools,
the higher tiers engage too.

### 2.1 Full per-item table

Each cell is `heal · HP/s · % of pool`.

| items | type | flat | s | price | pct | L10 | L30 | L60 | L90 | L100 |
|---|---|---|---|---|---|---|---|---|---|---|
| 金创药、止血散、跌打散、刀伤药 | life | 60 | 5 | 8/10 | 2% | 60·12·8.8% | 60·12·3.6% | 73·14·2.0% | 172·34·2.0% | 189·37·2.0% |
| 大补丹、血气丸 | life | 150 | 5 | 20 | 2.6% | 150·30·21.9% | 150·30·8.9% | 150·30·4.1% | 224·44·2.6% | 245·49·2.6% |
| 紫金散、小还丹 | life | 240 | 5 | 30 | 3.2% | 240·48·35% | 240·48·14.3% | 240·48·6.6% | 275·55·3.2% | 302·60·3.2% |
| 保济丸 | life | 350 | 5 | 40 | 3.8% | 350·70·51% | 350·70·20.8% | 350·70·9.6% | 350·70·4.1% | 359·71·3.8% |
| 无常丹 | life | 440 | 5 | 50 | 4.4% | 440·88·64% | 440·88·26% | 440·88·12% | 440·88·5.1% | 440·88·4.7% |
| 玉珍散 | life | 550 | 5 | 60 | 5% | 550·110·80% | 550·110·33% | 550·110·15% | 550·110·6.4% | 550·110·5.8% |
| 镇心理气丹 | life | 660 | 5 | 70 | 5.6% | 660·132·96% | 660·132·39% | 660·132·18% | 660·132·7.7% | 660·132·7.0% |
| 回阳正气丹 | life | 770 | 5 | 80 | 6.2% | 770·154·112% | 770·154·46% | 770·154·21% | 770·154·8.9% | 770·154·8.1% |
| 天香玉露丸 | life | 880 | 5 | 90 | 6.8% | 880·176·128% | 880·176·52% | 880·176·24% | 880·176·10.2% | 880·176·9.3% |
| 天王保命丹 ※ | life | 990 | 5 | 100 | 7.4% | 990·198·144% | 990·198·59% | 990·198·27% | 990·198·11.5% | 990·198·10.5% |
| 生生造化丹 ※ | life | 1100 | 5 | 110 | 8% | 1100·220·161% | 1100·220·65% | 1100·220·30% | 1100·220·12.8% | 1100·220·11.6% |
| 坤灵丹 (pill) | life | 60 | 1 | 50 | 2% | 60·60·8.8% | 60·60·3.6% | 73·73·2.0% | 172·172·2.0% | 189·189·2.0% |
| 红升散 | life | 150 | 1 | 80 | 2.6% | 150·150·21.9% | 150·150·8.9% | 150·150·4.1% | 224·224·2.6% | 245·245·2.6% |
| 青埃散 | life | 240 | 1 | 110 | 3.2% | 240·240·35% | 240·240·14.3% | 240·240·6.6% | 275·275·3.2% | 302·302·3.2% |
| 妙灵砂 | life | 350 | 1 | 140 | 3.8% | 350·350·51% | 350·350·21% | 350·350·9.6% | 350·350·4.1% | 359·359·3.8% |
| 金丹 | life | 440 | 1 | 170 | 4.4% | 440·440·64% | 440·440·26% | 440·440·12% | 440·440·5.1% | 440·440·4.7% |
| 玉华丹 | life | 550 | 1 | 200 | 5% | 550·550·80% | 550·550·33% | 550·550·15% | 550·550·6.4% | 550·550·5.8% |
| 鹤顶丹 | life | 660 | 1 | 230 | 5.6% | 660·660·96% | 660·660·39% | 660·660·18% | 660·660·7.7% | 660·660·7.0% |
| 五宝丹 | life | 770 | 1 | 260 | 6.2% | 770·770·112% | 770·770·46% | 770·770·21% | 770·770·8.9% | 770·770·8.1% |
| 益元丹 ※ | life | 880 | 1 | 290 | 6.8% | 880·880·128% | 880·880·52% | 880·880·24% | 880·880·10.2% | 880·880·9.3% |
| 五色仙石丹 | life | 990 | 1 | 320 | 7.4% | 990·990·144% | 990·990·59% | 990·990·27% | 990·990·11.5% | 990·990·10.5% |
| 七彩金丹 ※ | life | 1100 | 1 | 350 | 8% | 1100·1100·161% | 1100·1100·65% | 1100·1100·30% | 1100·1100·12.8% | 1100·1100·11.6% |
| 二锅头、黄酒、清酒、烧酒、村酿 | mana | 60 | 5 | 8/10 | 2% | 60·12·8.0% | 60·12·3.4% | 64·12·2.0% | 154·30·2.0% | 173·34·2.0% |
| 桂花酒、红花酒、蜜露酒、草原白 | mana | 170 | 5 | 20 | 2.6% | 170·34·22.8% | 170·34·9.8% | 170·34·5.2% | 200·40·2.6% | 224·44·2.6% |
| 桂花蜜露酒、红花蜜露酒、花雕 | mana | 280 | 5 | 30 | 3.2% | 280·56·37.5% | 280·56·16.1% | 280·56·8.6% | 280·56·3.6% | 280·56·3.2% |
| 双花酒 / 灵花酒 | mana | 400 | 5 | 40/50 | 3.8/4.4% | 400·80·53.5% | 400·80·22.9% | 400·80·12.3% | 400·80·5.2% | 400·80·4.6% |
| 甘草白果酒 / 灵草酒 | mana | 520 | 5 | 40/50 | 3.8/4.4% | 520·104·70% | 520·104·30% | 520·104·16% | 520·104·6.7% | 520·104·6.0% |
| 花灵玉露酒 / 知世酒 | mana | 630 | 5 | 60/70 | 5/5.6% | 630·126·84% | 630·126·36% | 630·126·19% | 630·126·8.2% | 630·126·7.3% |
| 灵参酒 / 灵峰酒 | mana | 750 | 5 | 60/70 | 5/5.6% | 750·150·100% | 750·150·43% | 750·150·23% | 750·150·9.7% | 750·150·8.7% |
| 蛇胆酒、神龙酒 | mana | 870 | 5 | 80 | 6.2% | 870·174·117% | 870·174·50% | 870·174·27% | 870·174·11.3% | 870·174·10.1% |
| 慧灵酒、灵蛮酒 | mana | 980 | 5 | 90 | 6.8% | 980·196·131% | 980·196·56% | 980·196·30% | 980·196·12.7% | 980·196·11.3% |
| 参灵兽王酒、龙虎宝酒 ※ | mana | 1100 | 5 | 100 | 7.4% | 1100·220·147% | 1100·220·63% | 1100·220·34% | 1100·220·14.3% | 1100·220·12.7% |
| 四相酒、仙缘酒 ※ | mana | 1250 | 5 | 110 | 8% | 1250·250·167% | 1250·250·72% | 1250·250·38.5% | 1250·250·16.2% | 1250·250·14.4% |
| 包子、腊肉、馒头、亮干肉、回锅肉、口蘑肉 | thew | 60 | 5 | 8/10 | 2% | 60·12·9.1% | 60·12·4.1% | 60·12·2.2% | 129·25·2.0% | 146·29·2.0% |
| 锅巴肉片、宫保鸡丁、辣子鸡丁 | thew | 150 | 5 | 20 | 2.6% | 150·30·22.9% | 150·30·10.2% | 150·30·5.6% | 168·33·2.6% | 189·37·2.6% |
| 水煮肉、桂花狗肉、酸辣狗肉 | thew | 260 | 5 | 30 | 3.2% | 260·52·39.6% | 260·52·17.8% | 260·52·9.7% | 260·52·4.0% | 260·52·3.6% |
| 红焖羊肉、烤羊肉 | thew | 370 | 5 | 40 | 3.8% | 370·74·56% | 370·74·25% | 370·74·13.8% | 370·74·5.7% | 370·74·5.1% |
| 蜜汁熏肉、野味火锅 | thew | 480 | 5 | 50 | 4.4% | 480·96·73% | 480·96·33% | 480·96·18% | 480·96·7.4% | 480·96·6.6% |
| 琉璃丸子、珍珠丸子 | thew | 590 | 5 | 60 | 5% | 590·118·90% | 590·118·40% | 590·118·22% | 590·118·9.1% | 590·118·8.1% |
| 蜜椒田鸡、清田鸡腿 | thew | 700 | 5 | 70 | 5.6% | 700·140·107% | 700·140·48% | 700·140·26% | 700·140·10.8% | 700·140·9.6% |
| 虾肉小笼、蟹肉烧麦 | thew | 810 | 5 | 80 | 6.2% | 810·162·124% | 810·162·55% | 810·162·30% | 810·162·12.5% | 810·162·11.1% |
| 豹肉烧烤、鳄鱼浓汤 | thew | 1000 | 5 | 90 | 6.8% | 1000·200·152% | 1000·200·68% | 1000·200·37% | 1000·200·15.4% | 1000·200·13.7% |

※ marks items whose recipe is currently broken (section 4).

Two notes:
- The source has two overlapping mana ladders: the same flat amount sells at two prices.
  Section 6, item 4 asks whether to unify them.
- The generator is a scratch script, not a repo file:
  `mechanics/scripts/potion.py`.

## 3. 平衡护栏

### 3.1 Throughput versus monster damage

Estimated DPS uses `templates.json` Enemy entries and `formulas.rs` `resolve_damage_with_roll`.
It counts primary damage plus elemental additions with player elemental defence taken as 0, at
the monster's attack interval. It ignores skills, so read it as an order-of-magnitude upper
bound. *Best = 生生造化丹 / 七彩金丹, which currently have no working recipe. Monster band: L±5 for L≤60; for L>60, monsters at formula level ≈ L+60 (135–150).

| L | median DPS vs 儒 | p90 | max in band (boss) | 儒 life | best 5 s potion HP/s* | best pill HP/s* |
|---|---|---|---|---|---|---|
| 10 | 42 | 90 | 172 | 547 | 220 | 1100 |
| 30 | 162 | 477 | 928 | 1324 | 220 | 1100 |
| 60 | 586 | 2912 | 6168 | 2489 | 220 | 1100 |
| 90 | 2136 | 2968 | 7358 | 5434 | 220 | 1100 |

- **No new throughput ceiling.** Max HP/s of a scaled item is `max(flat, pct·pool)/时间`; at
  modelled levels it never exceeds today's best (1100/s pill, 5000 cash). Only cheap-tier
  floors rise, from ≤ 0.7% to 2.0–3.8% of pool. The ceiling moves only for pools > ~13.75k,
  and even then 8%/s is far below the median L90 monster's ~40%/s of pool.
- **Bosses** (6–7k DPS vs 5–8k pools) are still decided by mitigation and kill speed; cash
  items are unchanged, so the boss economy is unchanged.
- **PvP:**
  - A percentage heal favours the high-pool target. The lift is ≤ 3.8% per potion, under one
    hit at the same level, and throughput is unchanged.
  - Option: keep flat on PK maps (the map's source PK mode) or for `player.pk != 0` (section 6, item 2).
- **Cooldown:** none needed. The single overwritten rate slot is already the throughput cap,
  and spamming only banks pending amount. Revisit if a later ladder pushes pills above about
  10%/s of pool.

### 3.2 仙侣助手 auto-medicine

- Selection is unchanged: `assistant/medicine/select.rs:30-34` checks `interval_seconds`, then
  `current < max × threshold_percent / 100`, and uses the configured item by exact name. It never
  reads heal amounts. Effect: a cheap potion restores 2% instead of 0.7% at high level, so
  thresholds re-trigger less often. With `interval_seconds = 2` and a 5 s potion the rate is
  overwritten every 2 s while pending amount banks (source behaviour; keep it).

### 3.3 Shop prices

- Tier 0–1 (8–20 gold) gain up to 3× HP at L90 but stay below the next tier's flat value (172
  for 8 gold vs 550 for 60), so no repricing. 坤灵丹 (50 gold, 2%/click burst) is crafted, not
  sold. Re-check only if section 6, item 1 picks the steeper ladder.

## 4. 顺带修复：顶级配方

Source files are `Usr/GameServer/Item/{制药,酿酒,炼丹}.txt`. Current state in
`crafting.json`: `unavailable_references.materials = [""]` and
`recipe_outputs = ["七彩仙丹"]`.

| recipe | source lines | defect |
|---|---|---|
| 天王保命丹 (制药 9) | 制药.txt:91-99 | `材料1-3=` empty |
| 生生造化丹 (制药 10) | 制药.txt:101-109 | `材料1-3=` empty |
| 参灵兽王酒, 龙虎宝酒 (酿酒 9) | 酿酒.txt:217-251 | `材料1-7=` empty |
| 仙缘酒, 四相酒 (酿酒 10) | 酿酒.txt:253-… | `材料1-7=` empty |
| 益元丹 (炼丹 8) | 炼丹.txt:99-113 | key typo: the second `材料3=金牙石` should be `材料5`, so material 5 is empty |
| 七彩仙丹 (炼丹 9) | 炼丹.txt:115-129 | the output is not in the catalogue. `七彩金丹` (1100, price 350, no recipe) exists. |

**Orphan herbs.** The catalogue has herbs whose descriptions say they are for 制药/酿酒, but no
recipe uses them and no drop table, gathering node or shop lists them:
- 鹿茸, 牛黄, 犀角, 黄芩, 冬虫夏草 (48), 蒴翟叶 (48), 王不留行 (48)
- 三界水 (34, a wine water)

They look like the intended inputs. Proposal: a versioned fix declaration
(`data/items/recipe_fixes.json`, schema_version 1, fail-closed) applied by the `crafting.json`
generator, so the source-derived data stays traceable:
- 天王保命丹 = 冬虫夏草 1 + 王不留行 1 + 止血草 2; 生生造化丹 = 蒴翟叶 1 + 黄芩 1 + 仙鹤草 2
  (制药 pattern: rare + rare + base herb).
- 酿酒 9 = 三界水 1 + 高粱/糯米 1 + 何首乌 1 + 熊胆 1 + 鹿茸/牛黄 1 (种类 7 → 5); 酿酒 10 = the same
  with 犀角 + 冬虫夏草.
- 益元丹 material 5 = 金牙石 1 (what the duplicate key meant); 七彩仙丹 → 七彩金丹. Skill levels
  (五色仙石丹 990 at 10, 七彩金丹 1100 at 9) may be swapped for a monotonic ladder (section 6, item 3).
- The orphan herbs also need a source, e.g. the 六级/七级药草 gathering nodes.

## 5. 实现计划

1. **Declaration file.** Add `data/items/potion_scaling.json` with `schema_version: 1`.
   Rows `{item_id, item_name, resource: life|mana|thew, pct_bp}` plus `rounding: "floor"`,
   `pool: "current_max_at_use"`; loaded at startup next to `crafting.json`. Startup fails
   closed on unknown version, unknown item, item not kind 11, zero flat value, `pct_bp`
   outside 0..=2000, or duplicates. Converted to a typed `PotionScaling` map and **never
   served** (AGENTS.md no-JSON rule); clients see results through existing FlatBuffers state.
2. **Server.** In `server/crates/server/src/inventory.rs:845-856` (`use_item`, kind 11),
   replace `definition.stats.{life,thew,mana}` with
   `potion_scaling.amount(definition, resource, player.{life_max,thew_max,mana_max})`.
   The timed model (`food_total`, `food_per_second`, drain in `effects.rs:1234-1256`) is
   untouched; compute from the maxima before the use. Pass the table alongside the item
   catalogue `use_item` already consults (exact plumbing to be checked at implementation).
3. **Client tooltip.** `client/src/screen_ui/inventory/view.rs:417` (`item_tooltip`): keep the
   source description, add `回复生命 max(60, 2%) · 当前约 172 点 / 5 秒`, computed from the
   scaling data (delivered like the catalogue, never as JSON) and current maxima; the server
   stays authoritative.
4. **Tests** (Arrange-Act-Assert):
   - Unit tests in `inventory.rs`: flat wins below the breakpoint (L10 金创药 → 60); pct wins
     above it (`life_max` 8616 → 172); `pct_bp` 0 and cash items unchanged; resources scale
     independently; `food_per_second` is overwritten by the latest potion; spamming banks
     pending amount without raising the per-tick gain.
   - Loader tests: each fail-closed case above.
   - Ratchet: the no-JSON-serving guard stays green.
   - Assistant scenarios in `server/crates/server/tests/fixtures/assistant_scenarios/`:
     - `medicine-scaled-low-tier-high-level.scenario.json`: high-level character, 生命保护 50%
       with 金创药, life 30%. Expect `item_consumed`, and after 5 s life rises by
       `life_max × 2%`, not 60.
     - `medicine-cash-unscaled.scenario.json`: 长白参王 still restores 5000.
     - Extend `medicine-interval-gates-later-rules` to check that the scaled amount does not
       change interval gating.
5. **Line/tier model later.** Potions can become lines as in `docs/equipment-system-design.md`
   (`potion/life/timed/main`, `potion/life/instant/main`, tier = 10 × ladder index). `pct_bp`
   then becomes a per-tier column of the line, the assistant can pick "best owned tier", and
   combine-up recipes (N tier-t → 1 tier-t+1) can be generated from lines like upgrade costs.

## 6. 用户决定（2026-11-16）

1. **Ladder:** 4%→10%（更陡），中档药在高等级也随上限增长；每秒回复仍受原版速率规则限制。
2. **PvP:** 游戏不支持 PvP，不做 PK 特例。
3. **配方:** 按本文提案修复空配方，孤儿药材可从六级/七级药草采集；七彩仙丹 → 七彩金丹。
   （9/10 级是否对调、两条法力药线是否合并：未单独决定，实现时保持原版顺序和价格。）
4. **商城/活动药:** 保持固定数值，不加百分比下限。

## 7. 实现（2026-11-16）

Implements sections 2–5 with the section 6 decisions. Section 5 (line/tier model) stays future work.

**Ladder (decision 1).** `pct_bp = 400 + 60 × tier` (4.0% … 10.0%). The tier rule is unchanged
from section 2: timed foods `price/10 − 1` clamped to 0..10, 1-second pills their position on
the life ladder 60…1100. Breakpoint pool = flat ÷ pct, e.g. 1500 for the 60 tier, 11000 for the
1100 tier.

| tier | price (timed) | life pill | pct | life items |
|---|---|---|---|---|
| 0 | 8/10 | 坤灵丹 60 | 4.0% | 金创药、止血散、跌打散、刀伤药 |
| 1 | 20 | 红升散 150 | 4.6% | 大补丹、血气丸 |
| 2 | 30 | 青埃散 240 | 5.2% | 紫金散、小还丹 |
| 3 | 40 | 妙灵砂 350 | 5.8% | 保济丸 |
| 4 | 50 | 金丹 440 | 6.4% | 无常丹 |
| 5 | 60 | 玉华丹 550 | 7.0% | 玉珍散 |
| 6 | 70 | 鹤顶丹 660 | 7.6% | 镇心理气丹 |
| 7 | 80 | 五宝丹 770 | 8.2% | 回阳正气丹 |
| 8 | 90 | 益元丹 880 | 8.8% | 天香玉露丸 |
| 9 | 100 | 五色仙石丹 990 | 9.4% | 天王保命丹 |
| 10 | 110 | 七彩金丹 1100 | 10.0% | 生生造化丹 |

Mana and thew foods use the same price tiers (the two overlapping mana ladders keep their
source prices, so 双花酒 40 is tier 3 and 灵花酒 50 is tier 4). The 13 cash/event/price-0 foods
of section 2 (汤圆 is 八宝/龙凤/思念汤圆) are declared `unscaled` (decision 4). No PK special
case (decision 2). 老白干 restores nothing and is not declared.

**Files.**
- `data/items/potion_scaling.json` (`format xlqy-potion-scaling`, `schema_version 1`, `rounding
  floor`, `pool current_max_at_use`, `ladder {base_bp 400, step_bp 60, max_tier 10}`, 79 rows
  `{item_id, item_name, resource, flat, duration_seconds, tier, pct_bp}` and 13 `unscaled` rows).
  Loaded by `ItemCatalogue::load` through `server/crates/server/src/potion_scaling.rs`, so every
  catalogue load (runtime, tests, scenarios) validates it. Fail-closed on: unknown
  format/version/field, other rounding or pool, unknown item id, id/name mismatch, item not
  kind 11, item restoring nothing, a resource without a flat value, a stale `flat` or
  `duration_seconds`, `pct_bp` above 2000, a tier off the ladder, a ladder above 2000, duplicate
  rows, an item both scaled and unscaled, and any kind-11 restore food missing from both lists.
  Listed in `tests/runtime_json_ratchet.rs` (baseline 116).
- `inventory.rs` `use_item` kind 11: `resources_pending = catalogue.restore_amounts(definition,
  [life_max, thew_max, mana_max])` before the use; the source timed model is untouched. Bag,
  quick bar and the assistant's `C2sMsg::UseItem` all reach this one function.
- `snapshot.rs` sends the percentages as `SnapItemDef.{life,thew,mana}_pct_bp` (FlatBuffers,
  appended fields; absent = 0 = flat). The client mirrors the formula in
  `client/crates/core/src/item_catalogue/restore.rs` (`ItemTooltip.food_restore`) and
  `client/src/screen_ui/inventory/food_hint.rs` adds, after the source rows,
  `回复生命 max(60, 4%)` and `当前约 344 点 / 5 秒` (two rows: one row overflows the
  132-pixel hint panel).
- Recipes (decision 3): `data/items/recipe_fixes.json` (`format xlqy-recipe-fixes`,
  `schema_version 1`) applied by `server/crates/server/src/crafting/recipe_fixes.rs` after the
  source catalogue validates. Each fix pins the observed defect (`empty_materials`,
  `duplicate_material_key`, `missing_output`) and the source rows; startup fails if the source no
  longer shows it, if a replacement item is unknown or equipment, on a bad quantity, a repeated
  ingredient, a rename other than for a missing output, a duplicate fix, or any recipe still
  unavailable afterwards (all 375 are available). Recipes as proposed in section 4; 酿酒 10 uses
  the 酿酒 9 pattern with 犀角 (仙缘酒) and 冬虫夏草 (四相酒). The 七彩仙丹 recipe is now named
  七彩金丹. Skill levels unchanged (五色仙石丹 10 / 七彩金丹 9 not swapped).
- Stones (owner decision 2026-12-28): 玄精石, 银星石 and 金星石 have no node, drop, shop or
  script. Same amounts, other stones: 益元丹 takes 阳起石 1 and 云母石 2, 七彩金丹 takes 金牙石 2,
  五色仙石丹 takes 阳起石 1 (new defect `unobtainable_material`: a complete recipe whose material
  nothing gives; the other materials and all amounts must stay). 阳起石 rather than 凝水石: the same
  node gives both equally often, and 五宝丹 takes one 阳起石 but two 凝水石. A test asks that every
  alchemy stone comes from a placed node of at most the recipe's level. The three old stones
  keep their rows; their descriptions say that no recipe takes them.
- Orphan herbs: `data/gathering/herb_additions.json` (`format xlqy-gathering-additions`,
  `schema_version 1`) applied by `server/crates/server/src/gathering/herb_additions.rs`.
  六级药草: 鹿茸, 牛黄, 黄芩, 三界水 (800 each); 七级药草: 冬虫夏草, 蒴翟叶, 王不留行, 犀角
  (600 each), inserted after the 等级 row; the source ordered walk and tail rotation are
  unchanged.

**Tests.** `potion_scaling_tests.rs` (formula at several pools, every tier, pills, per-resource
pools, flat cash items, every loader failure), `inventory/potion_scaling_tests.rs` (flat below and
pct above the breakpoint, timed drain, instant pill, latest-potion overwrite, spamming banks
without raising the per-tick gain, quick bar), `crafting/recipe_fixes_tests.rs` (each fixed recipe
crafts with the proposed inputs; loader failures), `gathering/herb_additions_tests.rs` (all eight
herbs gathered from their nodes; loader failures), assistant scenarios
`medicine-scaled-low-tier-high-level` (9220 life: 金创药 restores 368, not 60),
`medicine-cash-unscaled` (长白参王 +5000) and `medicine-interval-gates-later-rules` (gate
unchanged, 二锅头 restores 226 at 45/s), client `item_catalogue/restore_tests.rs`,
`decode/item_definition_tests.rs`, `screen_ui/inventory/food_hint_tests.rs`. The scenario
`final` expectation gained `life_gain_*`/`mana_gain_*`.
