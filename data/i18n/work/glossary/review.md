# English glossary review sheet

Generated from `glossary.json` (2026-11-19T17:16:47Z, prompt `glossary-v1`, bulk model `gemini-3-flash-preview`, review model `gemini-3-pro-preview`). Regenerate with `uv run python tools/i18n/llm/write_review_sheet.py`.

How to use: edit the compiled catalog `data/i18n/en/glossary.json` (the file the build reads): change `target` and set `status` to `locked` (or `reviewed` to accept the machine text). `translate_glossary.py` and `export_catalog.py` never overwrite `reviewed`/`locked` entries, and later translation batches reuse them. Flagged entries are exported as `machine` with `checks: ["flagged"]`. Many review flags are only length warnings (over 16 characters).

Pipeline: `build_glossary_sources.py` -> `translate_glossary.py` (configured Gemini endpoint, see `tools/i18n/llm/config.json`) -> `export_catalog.py` -> this sheet.

## Counts

| Category | Terms | Flagged | Over 16 chars |
|---|---:|---:|---:|
| core | 172 | 27 | 5 |
| map | 117 | 27 | 38 |
| task_series | 25 | 19 | 12 |
| skill | 251 | 105 | 20 |
| pet | 168 | 47 | 36 |
| mount | 30 | 3 | 4 |
| npc | 1328 | 87 | 146 |
| monster | 565 | 29 | 256 |
| item | 1184 | 341 | 516 |
| item_quest | 705 | 127 | 230 |
| task_title | 383 | 9 | 0 |
| **total** | **4928** | **821** | **1263** |

## 1. Conventions to lock first

Naming rules (design D3): people and places in pinyin; monsters, items, skills, pets, mounts, titles by meaning; famous mythic figures by established English names; ASCII only; prefer at most 16 characters.

### Professions and sects

| zh | en | status | note |
|---|---|---|---|
| 儒家 | Confucian Scholar | flagged | 17 chars ('Confucian Scholar'); exceeds 16-char preference |
| 武士 | Warrior | machine |  |
| 道家 | Taoist | machine |  |
| 释家 | Buddhist Monk | flagged | 14 chars ('Buddhist Monk'); check 12px UI fit |

### Factions and realms (仙/魔)

| zh | en | status | note |
|---|---|---|---|
| 人界 | Mortal Realm | machine |  |
| 仙 | Immortal | machine |  |
| 仙界 | Immortal Realm | machine |  |
| 魔 | Demon | machine |  |
| 魔界 | Demon Realm | machine |  |

### Progression

| zh | en | status | note |
|---|---|---|---|
| 飞升 | Ascension | machine |  |
| 飞升丹 | Ascension Pill | flagged | 16 chars with spaces ('Ascension Pill'); check 12px UI fit |
| 飞升任务 | Ascension Quest | flagged | 16 chars ('Ascension Quest'); check 12px UI fit |

### Equipment and pet quality ladders

| zh | en | status | note |
|---|---|---|---|
| 上品 | High | machine |  |
| 下品 | Low | machine |  |
| 中品 | Mid | machine |  |
| 仙兽 | Immortal Beast | machine |  |
| 仙器 | Immortal Gear | machine | Used 'Gear' to keep quality classes concise for UI and parallel with beasts. |
| 凡兽 | Mortal Beast | machine |  |
| 凡器 | Mortal Gear | machine |  |
| 品质 | Quality | machine |  |
| 宝器 | Treasure Gear | machine |  |
| 极品 | Supreme | machine |  |
| 法器 | Magic Gear | machine |  |
| 灵兽 | Spirit Beast | machine |  |
| 瑞兽 | Auspicious Beast | machine |  |
| 神兽 | Divine Beast | machine |  |
| 神器 | Divine Gear | machine |  |
| 精品 | Fine Quality | machine | Distinct from 物品 => Item and 极品 => Supreme |

### Currencies

| zh | en | status | note |
|---|---|---|---|
| 仙币 | Immortal Coins | machine |  |
| 元宝 | Ingots | machine |  |
| 声望 | Reputation | machine |  |
| 积分 | Points | machine |  |
| 金币 | Gold Coins | machine |  |
| 金钱 | Money | machine | Used where general money/gold is meant; distinguish from Gold Coins if needed. |
| 银两 | Silver Taels | machine |  |

### Stats

| zh | en | status | note |
|---|---|---|---|
| 体力 | Stamina | machine |  |
| 体质 | Constitution | machine |  |
| 元神 | Primal Spirit | flagged | 13 chars ('Primal Spirit'); check vs 精神 => Spirit |
| 力量 | Strength | machine |  |
| 命中 | Accuracy | machine |  |
| 属性 | Stats | machine |  |
| 幸运 | Luck | machine |  |
| 怒气 | Rage | machine |  |
| 敏捷 | Agility | machine |  |
| 法力 | MP | machine |  |
| 法攻 | M. ATK | machine |  |
| 法防 | M. DEF | machine |  |
| 物攻 | P. ATK | machine |  |
| 物防 | P. DEF | machine |  |
| 生命 | HP | machine |  |
| 等级 | Level | machine |  |
| 精神 | Spirit | machine |  |
| 经验 | EXP | machine |  |
| 耐久 | Durability | machine |  |
| 闪避 | Dodge | machine |  |

### Elements and skill schools

| zh | en | status | note |
|---|---|---|---|
| 五行 | Five Elements | machine |  |
| 冰系 | Ice School | flagged | 10 chars ('Ice School'); verify 'School' vs 'Element' |
| 冰系攻击 | Ice Attack | flagged | 16 chars with spaces ('Ice Attack' is 10 chars, ok); verify context |
| 冰系防御 | Ice Defense | flagged | 12 chars ('Ice Defense'); check 12px UI fit |
| 土 | Earth | machine |  |
| 木 | Wood | machine |  |
| 毒系 | Poison School | flagged | 13 chars ('Poison School'); check 12px UI fit |
| 毒系攻击 | Poison Attack | flagged | 13 chars ('Poison Attack'); check 12px UI fit |
| 毒系防御 | Poison Defense | flagged | 15 chars ('Poison Defense'); check 12px UI fit |
| 水 | Water | machine |  |
| 火 | Fire | machine |  |
| 火系 | Fire School | flagged | 11 chars ('Fire School'); check UI fit |
| 火系攻击 | Fire Attack | flagged | 11 chars ('Fire Attack'); ok |
| 火系防御 | Fire Defense | flagged | 13 chars ('Fire Defense'); check 12px UI fit |
| 电系 | Lightning School | flagged | 16 chars ('Lightning School'); check 12px UI fit |
| 电系攻击 | Lightning Attack | flagged | 16 chars ('Lightning Attack'); check 12px UI fit |
| 电系防御 | Lightning Defense | flagged | 18 chars ('Lightning Defense'); exceeds 16-char preference |
| 相克 | Overcoming Cycle | flagged | 15 chars ('Overcoming Cycle'); check 12px UI fit |
| 相生 | Generating Cycle | machine |  |
| 金 | Metal | machine |  |

### Item kinds and slots

| zh | en | status | note |
|---|---|---|---|
| 任务物品 | Quest Item | machine |  |
| 佩戴 | Equip | machine | Mistranslation; 佩戴 means to wear/equip gear |
| 宝石 | Gem | machine |  |
| 宠粮 | Pet Food | machine |  |
| 帽子 | Headgear | machine |  |
| 戒指 | Ring | machine |  |
| 护腕 | Bracer | machine |  |
| 材料 | Material | machine |  |
| 武器 | Weapon | machine |  |
| 符纸 | Talisman Paper | machine |  |
| 衣服 | Armor | machine |  |
| 装备 | Equipment | machine |  |
| 鞋子 | Shoes | machine |  |
| 食物 | Food | machine |  |

### Game systems

| zh | en | status | note |
|---|---|---|---|
| PK值 | PK Points | machine |  |
| 主角 | Protagonist | machine |  |
| 交易 | Trade | machine |  |
| 仓库 | Storage | machine |  |
| 仙侣 | Immortal Bond | flagged | 13 chars ('Immortal Bond'); check 12px UI fit |
| 仙侣奇缘 | Xian Lv Qi Yuan | machine | Game title/proper name rule requires pinyin (no tone marks) |
| 仙侣结 | Immortal Bond Knot | machine | Inconsistent with 仙侣 => Immortal Bond |
| 任务 | Quest | machine |  |
| 任务助手 | Quest Assistant | machine |  |
| 副本 | Dungeon | machine |  |
| 助手 | Assistant | machine |  |
| 召唤 | Summon | machine |  |
| 合成 | Craft | machine |  |
| 坐骑 | Mount | machine |  |
| 大使 | Envoy | machine |  |
| 夫妻 | Spouses | machine |  |
| 好友 | Friend | machine | UI labels use singular (cf. 情侣 => Lovers, 夫妻 => Spouses, 积分 => Points) |
| 宠物 | Pet | machine |  |
| 宠物蛋 | Pet Egg | machine |  |
| 师徒 | Mentor | machine |  |
| 帮派 | Guild | machine |  |
| 强化 | Enhance | machine |  |
| 情侣 | Lovers | machine |  |
| 技能 | Skill | machine |  |
| 挂机 | Auto Battle | machine |  |
| 排行榜 | Rankings | machine |  |
| 摆摊 | Stall | machine |  |
| 新手大礼包 | Starter Gift Pack | reviewed | Phase 0 test string |
| 洗练 | Reroll | machine |  |
| 活跃度 | Activity | machine |  |
| 炼化 | Smelt | machine |  |
| 白名 | White Name | machine |  |
| 福利 | Rewards | machine |  |
| 离线挂机 | Offline Auto Battle | flagged | 18 chars ('Offline Auto Battle'); exceeds 16-char preference |
| 签到 | Check-In | machine |  |
| 精炼 | Refine | machine | Distinct from Enhance (+1..+N) and Reroll; verify exact UI mechanic. |
| 红名 | Red Name | machine |  |
| 组队 | Form Party | machine | (renamed to avoid clash) |
| 结婚 | Marriage | machine |  |
| 职业 | Class | machine |  |
| 背包 | Bag | machine |  |
| 试炼 | Trial | machine |  |
| 鉴定 | Identify | machine |  |
| 镶嵌 | Socket | machine |  |
| 门派 | Sect | machine |  |
| 风云榜 | Top Rankings | flagged | 13 chars ('Top Rankings'); check meaning vs 'Hero Rankings' |

### Chat channels

| zh | en | status | note |
|---|---|---|---|
| 世界 | World | machine |  |
| 世界频道 | World Chat | machine |  |
| 私聊 | Whisper | machine |  |
| 系统 | System | machine |  |
| 队伍 | Party | machine |  |
| 附近 | Nearby | machine |  |

### Quest types

| zh | en | status | note |
|---|---|---|---|
| 主线任务 | Main Quest | machine |  |
| 商旅任务 | Caravan Quest | machine |  |
| 循环任务 | Repeatable Quest | flagged | 17 chars ('Repeatable Quest'); exceeds 16-char preference |
| 情侣任务 | Lovers Quest | machine | Inconsistent with 情侣 => Lovers |
| 支线任务 | Side Quest | machine |  |
| 新手任务 | Novice Quest | machine |  |
| 特殊任务 | Special Quest | machine |  |
| 第一章 | Chapter 1 | machine |  |
| 第二章 | Chapter 2 | machine |  |
| 等级任务 | Level Quest | machine |  |
| 结婚任务 | Marriage Quest | machine |  |
| 触发任务 | Triggered Quest | flagged | 16 chars ('Triggered Quest'); check 12px UI fit |

### Skill school tags (from skill data)

下落 = Fall, 出生 = Spawn, 剑术 = Swordplay, 升级 = Level Up, 受伤 = On Hit, 咒术 = Hex, 天气 = Weather, 定点 = Fixed Point, 密宗 = Esoteric, 愤怒 = Fury, 武道 = Martial Way, 烟花 = Firework, 物品 = Item, 界面 = UI, 禅宗 = Zen, 符术 = Talisman, 聚气 = Qi Gather, 范围 = AoE, 飞行 = Flight

### Quest series (task titles display as `[Series] Title`)

【七星寻宝】 = [Seven Star Hunt], 【两小无猜】 = [Childhood Sweet], 【仙河饮马】 = [Xian River Horse], 【仙道降龙】 = [Dragon Subduer], 【佳偶天成】 = [Heavenly Match], 【八仙】 = [Eight Immortals], 【十步一杀】 = [Ten Steps Slay], 【启缘篇】 = [Bond Begins], 【夕阳无限】 = [Endless Sunset], 【天外飞仙－仙】 = [Sky Flying Immortal - Immortal], 【序篇】 = [Prologue], 【智者侠义】 = [Wise Chivalry], 【月落西陲】 = [West Frontier], 【比翼双飞】 = [Soaring Pair], 【潇湘五丑－魔】 = [Xiaoxiang Five Uglies - Demon], 【牛刀小试】 = [First Test], 【璇玑图】 = [Xuanji Chart], 【纵横天下】 = [Roam the World], 【贞光明珠】 = [Pure Light Pearl], 【跃马江湖】 = [Gallop World], 【错落江湖－仙】 = [Scattered World - Immortal], 【错落江湖－魔】 = [Scattered World - Demon], 【飞飞仙女－仙】 = [Feifei Fairy - Immortal], 【鬼海魔劫】 = [Ghost Sea Calamity], 【魔界四将－魔】 = [Demon Realm Four Generals - Demon]

### Maps and regions

七星洞 = Seven Star Cave, 七星洞二层 = Seven Star Cave 2F, 万邪岭 = Ten Thousand Evils Ridge, 五行山 = Five Elements Mountain, 五行山东 = Five Elements Mountain East, 五行山山洞一 = Five Elements Cave 1F, 五行山山洞三 = Five Elements Cave 3F, 五行山山洞二 = Five Elements Cave 2F, 五行山山洞五 = Five Elements Cave 5F, 五行山山洞四 = Five Elements Cave 4F, 五行山西 = Five Elements Mountain West, 仙霞岭 = Xianxia Ridge, 仙霞岭秘道 = Xianxia Ridge Secret Path, 伏羲殿 = Fuxi Hall, 华东 = East China, 华中 = Central China, 华北 = North China, 地乾 = Earth Qian, 地兑 = Earth Dui, 地坎 = Earth Kan, 地坤 = Earth Kun, 地巽 = Earth Xun, 地离 = Earth Li, 地艮 = Earth Gen, 地震 = Earth Zhen, 天乾 = Heaven Qian, 天兑 = Heaven Dui, 天台山 = Tiantai Mountain, 天坎 = Heaven Kan, 天坤 = Heaven Kun, 天巽 = Heaven Xun, 天目山 = Tianmu Mountain, 天离 = Heaven Li, 天艮 = Heaven Gen, 天震 = Heaven Zhen, 太湖 = Lake Tai, 太湖湖底 = Lake Tai Bed, 太行山洞 = Taihang Mountain Cave, 奇石洞 = Strange Stone Cave, 好的，我现在要去杭州城。 = I will go to Hangzhou City now., 好的，我要去! = I am ready to go!, 好的，我要去衡山。 = I will go to Mount Heng., 小比武场 = Minor Arena, 巫山 = Mount Wu, 巫山秘道 = Wushan Secret Path, 情缘岛 = Romance Island, 情缘岛室内 = Romance Island Indoors, 我已经准备了. = I am ready., 文王殿 = King Wen Hall, 是的 = Yes, 是的我想开始经受考验。 = Yes, I am ready for the trial., 朱火一层 = Zhu Fire 1F, 朱火三层 = Zhu Fire 3F, 朱火二层 = Zhu Fire 2F, 朱火五层 = Zhu Fire 5F, 朱火四层 = Zhu Fire 4F, 杭州东门 = Hangzhou East Gate, 杭州北门 = Hangzhou North Gate, 杭州南门 = Hangzhou South Gate, 杭州城 = Hangzhou City, 杭州码头 = Hangzhou Wharf, 杭州西门 = Hangzhou West Gate, 桃花岛 = Peach Blossom Island, 桃花岛室内 = Peach Blossom Island Indoors, 桐柏山 = Tongbai Mountain, 桐柏山秘道 = Tongbai Mountain Secret Path, 桐柏山秘道二层 = Tongbai Secret Path 2F, 武夷山 = Wuyi Mountain, 武夷山秘道 = Wuyi Mountain Secret Path, 武当山 = Wudang Mountain, 武当山洞 = Wudang Mountain Cave, 武陵源 = Wulingyuan, 比武场 = Martial Arena, 江陵府 = Jiangling Prefecture, 江陵府东门 = Jiangling East Gate, 江陵府北门 = Jiangling North Gate, 江陵府南门 = Jiangling South Gate, 江陵府码头 = Jiangling Wharf, 江陵府西门 = Jiangling West Gate, 没问题，包在我身上。 = No problem, leave it to me., 泰山 = Mount Tai, 泰山山洞 = Mount Tai Cave, 洞庭湖 = Dongting Lake, 洞庭湖底 = Dongting Lake Bed, 海岛 = Islands, 滇池 = Dianchi Lake, 滇池池底 = Dianchi Lake Bed, 玄土一层 = Xuan Earth 1F, 玄土三层 = Xuan Earth 3F, 玄土二层 = Xuan Earth 2F, 玄土五层 = Xuan Earth 5F, 玄土四层 = Xuan Earth 4F, 白木一层 = Bai Wood 1F, 白木三层 = Bai Wood 3F, 白木二层 = Bai Wood 2F, 白木五层 = Bai Wood 5F, 白木四层 = Bai Wood 4F, 竹林沼泽 = Bamboo Marsh, 耀金一层 = Yao Metal 1F, 耀金三层 = Yao Metal 3F, 耀金二层 = Yao Metal 2F, 耀金五层 = Yao Metal 5F, 耀金四层 = Yao Metal 4F, 花雨洞 = Flower Rain Cave, 花雨洞二层 = Flower Rain Cave 2F, 苗疆竹林 = Miaojiang Bamboo Forest, 衡山 = Mount Heng, 衡山山洞 = Mount Heng Cave, 西南 = Southwest, 试炼幻境 = Trial Illusion, 雁荡山 = Yandang Mountain, 需要 = Required, 青水一层 = Qing Water 1F, 青水三层 = Qing Water 3F, 青水二层 = Qing Water 2F, 青水五层 = Qing Water 5F, 青水四层 = Qing Water 4F

### Conventions reported by the review pass

- **core**: 兽 = Beast; 器 = Gear; 任务 = Quest; 系 (element/style) = School; 系 (attack/defense) = Attack / Defense; 挂机 = Auto Battle; 仙侣 = Immortal Bond; 情侣 = Lovers; 魔 = Demon; 精/神 = Spirit
- **map**: 五行 => Five Elements; 洞 => Cave; 山 => Mountain / Mount; 岭 => Ridge; 林 => Forest; 岛 => Island; 谷 => Valley; 殿 => Hall; 宫 => Palace; 城 => City; 村 => Village; 镇 => Town
- **task_series**: Enclose quest series names in ASCII square brackets [ ... ].; Append ' - Immortal' for －仙 and ' - Demon' for －魔 suffixes.; Render personal and place names in pinyin without tone marks using ASCII only.; Translate non-proper terms and series titles by meaning in Title Case.; Prefer concise names up to 16 characters when UI space allows.
- **skill**: 咒 => Hex; 符 => Talisman; 雷 => Thunder / Lightning; 魂 / 魄 => Soul / Spirit; 斩 => Slash / Cleave; 刃 => Blade / Edge
- **pet**: 魔 = Demon; 仙 = Immortal (and 仙子 = Fairy where established in pet series); 精 / 精灵 = Spirit; 蜂 = Bee; 蜥蜴 = Lizard; 蝙蝠 = Bat; 蝴蝶 = Butterfly; 蟾 / 蟾蜍 = Toad; 鳄 = Crocodile; 鸡 = Chicken; 鸭 = Duck; 鹰 = Eagle
- **mount**: 仙 = Immortal; 光 / 耀 = Gleam / Radiance (consistent brightness/light imagery); 风 = Breeze / Wind; 雷 = Thunder
- **npc**: Personal names in pinyin with family name first, no tone marks, ASCII only; Titles and roles translated by meaning in Title Case; Famous mythic figures use established English names; Ordinal suffixes I, II, III, IV, VI used for 甲, 乙, 丙, 丁, 己 ranks; Honorifics like 老伯, 大叔, 大妈, 婆婆, 夫人, 小姐, 公子 placed before or after name consistently; Prefer names of at most 16 characters for 12px pixel UI; Only true NPC names/titles belong in the npc category; 老汉 = Old Man; 签 = Fortune Slip; 妖狐 = Fox Demon; 老板/掌柜 = Shop Owner / Keeper; 星 = Star
- **monster**: 妖 = Demon (unless 妖女 = Demoness); 精 = Spirit; 怪 = Fiend; 鬼 = Ghost; 魔 = Demon; 兽 = Beast; No tone marks; ASCII only; Title Case; prefer <= 16 chars; 魔 = Demon; 鬼 = Ghost; 骷髅 = Skeleton; 魂 = Soul; 鬼魅 = Specter
- **item**: 丹 = Pill; 冠 = Crown; 刀 = Saber; 剑 = Sword; 杖 = Staff; 戒指 = Ring; 护手 = Bracer; 礼包/包 = Pack or Box; 钥匙 = Key; 散 = Powder; 水晶/结晶 = Crystal; 飞升 = Ascension
- **item_quest**: Tome = 地书, Scroll = 天书; 元神 in Eight Immortals context = Spirit; Personal names in pinyin without spaces (e.g., Sun Bingxue, Lian Chengbi); Quest items must strictly adhere to <= 16 ASCII characters for 12px UI display; 符 = Talisman; 纸 = Paper; 肉 = Meat; 羽 = Feather; 草 = Herb or Grass; 魂 / 魄 = Soul or Essence; Personal names in pinyin without tone marks; Title Case and ASCII only
- **task_title**: 魔 = Demon; 妖 / 妖怪 = Fiend; 仙 = Immortal; 精 = Spirit; 魅 = Phantom; Personal names and place names in unaccented Pinyin; UI text target length <= 16 ASCII characters

## 2. Flagged terms

Flagged by validation (no valid answer), the review pass, or an English collision. `alt` is the reviewer's alternative when it gave one.

### core (27)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 仙侣 | Immortal Bond |  | 13 chars ('Immortal Bond'); check 12px UI fit | system: immortal companion/partner (couple system) |
| 儒家 | Confucian Scholar | Confucian | 17 chars ('Confucian Scholar'); exceeds 16-char preference | profession: Confucian scholar class (one of three player professions; ice/fire/l |
| 元神 | Primal Spirit |  | 13 chars ('Primal Spirit'); check vs 精神 => Spirit | stat: Primal Spirit: a cultivation stat (requirement 需要元神 on items/skills); also |
| 冰系 | Ice School |  | 10 chars ('Ice School'); verify 'School' vs 'Element' | element: Ice school (skill school / damage type); skill school |
| 冰系攻击 | Ice Attack |  | 16 chars with spaces ('Ice Attack' is 10 chars, ok); verify context | element: ice attack stat |
| 冰系防御 | Ice Defense |  | 12 chars ('Ice Defense'); check 12px UI fit | element: ice defense stat |
| 密宗 | Esoteric |  | Ambiguous in wuxia/xianxia: Esoteric Buddhism vs secret sect | skill school |
| 循环任务 | Repeatable Quest | Loop Quest | 17 chars ('Repeatable Quest'); exceeds 16-char preference | task_type: repeatable quest |
| 武道 | Martial Way |  | 11 chars ('Martial Way'); verify vs 'Martial Arts' | skill school |
| 毒系 | Poison School |  | 13 chars ('Poison School'); check 12px UI fit | element: Poison school |
| 毒系攻击 | Poison Attack |  | 13 chars ('Poison Attack'); check 12px UI fit | element: poison attack stat |
| 毒系防御 | Poison Defense |  | 15 chars ('Poison Defense'); check 12px UI fit | element: poison defense stat |
| 火系 | Fire School |  | 11 chars ('Fire School'); check UI fit | element: Fire school; skill school |
| 火系攻击 | Fire Attack |  | 11 chars ('Fire Attack'); ok | element: fire attack stat |
| 火系防御 | Fire Defense |  | 13 chars ('Fire Defense'); check 12px UI fit | element: fire defense stat |
| 电系 | Lightning School | Thunder School | 16 chars ('Lightning School'); check 12px UI fit | element: Lightning school; skill school |
| 电系攻击 | Lightning Attack | Thunder Attack | 16 chars ('Lightning Attack'); check 12px UI fit | element: lightning attack stat |
| 电系防御 | Lightning Defense | Thunder DEF | 18 chars ('Lightning Defense'); exceeds 16-char preference | element: lightning defense stat |
| 相克 | Overcoming Cycle | Counter Cycle | 15 chars ('Overcoming Cycle'); check 12px UI fit | element: overcoming cycle of the five elements |
| 禅宗 | Zen |  | Zen vs Chan Buddhism in Chinese context | skill school |
| 离线挂机 | Offline Auto Battle | Offline Auto | 18 chars ('Offline Auto Battle'); exceeds 16-char preference | system: offline idle grinding |
| 聚气 | Qi Gather |  | 9 chars ('Qi Gather'); verify noun vs verb UI usage | skill school |
| 触发任务 | Triggered Quest | Trigger Quest | 16 chars ('Triggered Quest'); check 12px UI fit | task_type: triggered quest |
| 释家 | Buddhist Monk | Buddhist | 14 chars ('Buddhist Monk'); check 12px UI fit | profession: Buddhist monk class (one of three player professions; melee) |
| 风云榜 | Top Rankings |  | 13 chars ('Top Rankings'); check meaning vs 'Hero Rankings' | system: Top-ten leaderboard (literally 'wind and cloud list'); object: 有效期内随时查看系 |
| 飞升丹 | Ascension Pill | Ascend Pill | 16 chars with spaces ('Ascension Pill'); check 12px UI fit | progression: Ascension pill item |
| 飞升任务 | Ascension Quest | Ascend Quest | 16 chars ('Ascension Quest'); check 12px UI fit | progression: Ascension quest line |

### map (27)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 五行山东 | Five Elements Mountain East |  | 28 chars exceeds 16-char UI preference; verify map label length | map (野外) in region; map in region 五行山 |
| 五行山山洞一 | Five Elements Cave 1F |  | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East | map (刷本副本) in region |
| 五行山山洞三 | Five Elements Cave 3F |  | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East | map (刷本副本) in region; map in region 五行山 |
| 五行山山洞二 | Five Elements Cave 2F |  | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East | map (刷本副本) in region 武当山洞 |
| 五行山山洞五 | Five Elements Cave 5F |  | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East | map (刷本副本) in region |
| 五行山山洞四 | Five Elements Cave 4F |  | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East | map (刷本副本) in region |
| 五行山西 | Five Elements Mountain West |  | 28 chars exceeds 16-char UI preference; verify map label length | map (野外) in region; map in region 五行山 |
| 地乾 | Earth Qian |  | 17 chars exceeds 16-char UI preference; verify if Bagua trigram label needs abbreviation | map (刷本副本) in region 武当山洞; map in region 华中 |
| 地兑 | Earth Dui |  | 16 chars (borderline); verify Bagua trigram map naming convention | map (刷本副本) in region 武当山洞; map in region 华中 |
| 地坎 | Earth Kan |  | 16 chars (borderline); verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 地坤 | Earth Kun |  | 16 chars (borderline); verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 地巽 | Earth Xun |  | 16 chars (borderline); verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 地离 | Earth Li |  | 15 chars; verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 地艮 | Earth Gen |  | 16 chars (borderline); verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 地震 | Earth Zhen |  | 17 chars exceeds 16-char UI preference; verify Bagua trigram map naming convention | map (刷本副本) in region 巫山秘道; map in region 华中 |
| 天乾 | Heaven Qian |  | 18 chars exceeds 16-char UI preference; verify if Bagua trigram label needs abbreviation | map (刷本副本) in region; map in region 华中 |
| 天兑 | Heaven Dui |  | Mistranslation ('medium') for Tian Dui trigram | map (刷本副本) in region; map in region 华中 |
| 天坎 | Heaven Kan |  | 17 chars exceeds 16-char UI preference; verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 天坤 | Heaven Kun |  | 17 chars exceeds 16-char UI preference; verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 天巽 | Heaven Xun |  | 17 chars exceeds 16-char UI preference; verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 天离 | Heaven Li |  | 16 chars (borderline); verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 天艮 | Heaven Gen |  | 17 chars exceeds 16-char UI preference; verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 天震 | Heaven Zhen |  | 18 chars exceeds 16-char UI preference; verify Bagua trigram map naming convention | map (刷本副本) in region; map in region 华中 |
| 太行山洞 | Taihang Mountain Cave | Taihang Cave | 22 chars exceeds 16-char UI preference; verify if 'Taihang Cave' is preferred | region / area containing several maps |
| 巫山 | Mount Wu |  | Inconsistent Mountain feature word with Wuyi Mountain, Wudang Mountain, etc. | map (野外) in region 巫山; region / area containing several maps; map in region 华中 |
| 武陵源 | Wulingyuan |  | Proper place name without English feature word; verify if 'Wulingyuan Scenic Area' or bare pinyin is preferred | map (野外) in region 武陵源; region / area containing several maps; map in region 华中 |
| 花雨洞二层 | Flower Rain Cave 2F |  | Inconsistent with 花雨洞 => Flower Rain Cave | map (刷本副本) in region; map in region 华东; map |

### task_series (19)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 【七星寻宝】 | [Seven Star Hunt] | [7-Star Hunt] | 16-character length check and verify Seven Star reference. | quest series name (shown in brackets) |
| 【两小无猜】 | [Childhood Sweet] | [Innocent Pair] | Idiomatic four-character phrase; verify romantic/childhood tone. | quest series name (shown in brackets) |
| 【仙河饮马】 | [Xian River Horse] | [Water Horse at Xian River] | 饮马 means watering horses; check if river is a proper place name or literal action. | quest series name (shown in brackets) |
| 【十步一杀】 | [Ten Steps Slay] |  | Literary phrase referencing Li Bai; check martial tone and brevity. | quest series name (shown in brackets) |
| 【夕阳无限】 | [Endless Sunset] |  | Poetic phrase from '夕阳无限好'; verify quest context. | quest series name (shown in brackets) |
| 【天外飞仙－仙】 | [Sky Flying Immortal - Immortal] | [Sky Immortal - Immortal] | 28 characters with suffix; exceeds 16-character UI preference and echoes 'Immortal' twice. | quest series name (shown in brackets) |
| 【智者侠义】 | [Wise Chivalry] |  | Verify chivalry nuance in wuxia context. | quest series name (shown in brackets) |
| 【月落西陲】 | [West Frontier] |  | Poetic frontier phrase; confirm whether 西陲 is a proper region or literal west border. | quest series name (shown in brackets) |
| 【潇湘五丑－魔】 | [Xiaoxiang Five Uglies - Demon] | [5 Uglies - Demon] | 27 characters with suffix; exceeds 16-character UI preference and 潇湘 may be a proper region. | quest series name (shown in brackets) |
| 【牛刀小试】 | [First Test] | [Small Blade Test] | Idiom meaning initial small test of skill; verify tone. | quest series name (shown in brackets) |
| 【璇玑图】 | [Xuanji Chart] |  | References Su Hui's palindrome brocade or astronomical armillary; verify quest context. | quest series name (shown in brackets) |
| 【纵横天下】 | [Roam the World] | [Command World] | Verify whether 天下 here refers to World or Realm. | quest series name (shown in brackets) |
| 【贞光明珠】 | [Pure Light Pearl] |  | Verify whether 贞光明珠 is a named artifact or general item. | quest series name (shown in brackets) |
| 【跃马江湖】 | [Gallop World] | [Ride Jianghu] | Verify whether 江湖 should be translated by meaning rather than romanized. | quest series name (shown in brackets) |
| 【错落江湖－仙】 | [Scattered World - Immortal] | [Mixed - Immortal] | 25 characters with suffix; exceeds 16-character UI preference. | quest series name (shown in brackets) |
| 【错落江湖－魔】 | [Scattered World - Demon] | [Mixed - Demon] | 23 characters with suffix; exceeds 16-character UI preference. | quest series name (shown in brackets) |
| 【飞飞仙女－仙】 | [Feifei Fairy - Immortal] | [Feifei - Immortal] | 25 characters with suffix; exceeds 16-character UI preference and check if Feifei is a character name. | quest series name (shown in brackets) |
| 【鬼海魔劫】 | [Ghost Sea Calamity] | [Ghost Sea Doom] | 21 characters; exceeds 16-character UI preference and check if 鬼海 is a proper place. | quest series name (shown in brackets) |
| 【魔界四将－魔】 | [Demon Realm Four Generals - Demon] | [4 Generals - Demon] | 33 characters with suffix; exceeds 16-character UI preference and repeats Demon/魔界. | quest series name (shown in brackets) |

### skill (105)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 一念穿云 | Cloud Piercing Thought | Cloud Pierce | Poetic wuxia idiom; verify intended meaning | 儒家 电系 skill (BASIC): 增加生命上限 |
| 万佛归宗 | Ten Thousand Buddhas |  | Classic wuxia/Buddhist idiom | 释家 禅宗 skill (ENHANCE): 临时增强火电冰防御 |
| 上善若水 | Supreme Water |  | Daodejing 'supreme goodness is like water' | 道家 剑术 skill (ENHANCE): 清除所有技能间隔时间 |
| 上灵启娴 | Upper Spirit |  | 启娴 looks like a personal name | Taoist summon skill: 召唤上灵启娴; object: 此物品没有简介 |
| 下灵冥芯 | Lower Spirit |  | Lower spirit nether core | Taoist summon skill: 召唤下灵冥芯; object: 此物品没有简介 |
| 乾坤万剑 | Myriad Swords |  | Qiankun (Heaven & Earth) pinyin rule check | 道家 剑术 skill (ATTACK): 召唤乾坤万剑攻击敌人 |
| 乾坤符 | Qiankun Talisman |  | Qiankun talisman | 新增 飞行 skill (ATTACK): 发出符咒伤害敌人; 道家 符术 skill (ATTACK): 发出符咒伤害敌人 |
| 五合凝神 | Fivefold Spirit |  | Fivefold spirit focus | 释家 密宗 skill (TURN): 临时反转自身攻击五行 |
| 五合升华 | Fivefold Ascent |  | Ascension term; check conflict with 飞升 | 释家 武道 skill (ENHANCE): 增强五行伤害 |
| 五合禅经 | Fivefold Sutra |  | Fivefold Zen/Chan sutra | 释家 禅宗 skill (ENHANCE): 临时增强五行防御力 |
| 五合随神 | Fivefold Guard |  | Fivefold following spirit | 释家 密宗 skill (TURN): 临时反转自身防御五行 |
| 佛法正身 | Dharma Form |  | Dharma true body | 释家 密宗 skill (ENHANCE): 临时提高攻击命中率 |
| 佛陀引路 | Buddha Path |  | Buddha guiding path | 释家 武道 skill (ENHANCE): 临时提高自身跑动速度 |
| 偷天换日 | Swap Heaven Sun |  | Idiom 'steal sky and change sun' | 儒家 电系 skill (ENHANCE): 法力代替生命承受伤害 |
| 光影流行 | Swift Light Step |  | Light & shadow flow | 儒家 火系 skill (ENHANCE): 加快移动速度 |
| 召唤共工 | Summon Gonggong |  | Gonggong is mythic water deity; verify pinyin | 道家 咒术 skill (SUMMON): 召唤一个水魔助战 |
| 召唤电魔 | Summon Demon |  | Summon thunder demon | 道家 咒术 skill (SUMMON): 召唤一个电魔助战 |
| 召唤石俑 | Summon Stone Golem |  | 石俑 may be stone statue/effigy rather than golem | 道家 咒术 skill (SUMMON): 召唤一个岩魔助战 |
| 召唤祝融 | Summon Zhurong |  | Zhurong mythic fire god | 道家 咒术 skill (SUMMON): 召唤一个火魔助战 |
| 善慧法届 | Shanhui Realm |  | 善慧 may be personal/Buddhist name; 法届 typo for 法界 | 释家 密宗 skill (BASIC): 坐下后生命恢复加速 |
| 困仙咒 | Immortal Bind |  | Immortal vs Hex phrasing | 道家 咒术 skill (ATTACK): 使范围内的敌人眩晕 |
| 圣合聚气 | Sacred Qi |  | Qi gathering school/set name | 释家 禅宗 skill (BASIC): 永久增加体力上限 |
| 圣贤净合 | Sage Pure Union |  | Classical harmony/purification term | 释家 禅宗 skill (BASIC): 永久增加物理防御上限 |
| 地煞符 | Earth Fiend |  | Earth fiend talisman | 道家 符术 skill (ENHANCE): 为自己或他人加攻加防 |
| 地龙冰牙 | Earth Ice Fang |  | Earth dragon ice fang | 新增 范围 skill (ATTACK): 从地底召唤大量地牙从地底突起攻击目标 |
| 夏灵花雨 | Summer Rain |  | Summer spirit flower rain | Taoist summon skill: 召唤夏灵花雨; object: 此物品没有简介 |
| 大日如来刃 | Vairocana Blade |  | Vairocana is Buddha name; verify length/style | 怪物 skill (ATTACK): 攻击身前范围内的敌人; 释家 武道 skill (ATTACK): 攻击身前范围内的敌人 |
| 大衍天雷 | Great Lightning |  | Dayan (Great Expansion) sky thunder | 儒家 电系 skill (BASIC): 增加法术会心一击 |
| 天地无极 | Boundless Cosmos |  | Boundless heaven and earth | 怪物 skill (ATTACK): 爆发剑气伤害定身敌人; 道家 剑术 skill (ATTACK): 爆发剑气伤害定身敌人 |
| 天外飞土 | Sky Earth Spikes |  | Literal 'flying earth from outside sky' | 新增 下落 skill (ATTACK): 大量黑色的天外泥土之尖刺斜刺向目标 |
| 天相宝轮 | Celestial Wheel |  | Celestial treasure wheel | 儒家 火系 skill (ATTACK): 燃烧的陨石从天而降 |
| 天罡符 | Astral Ward |  | Astral/Dipper talisman | 道家 符术 skill (ENHANCE): 制造吸收伤害护罩 |
| 天默人间 | Silent Mortal |  | Silent mortal realm | 儒家 火系 skill (ATTACK): 释放环形爆炸火球; 怪物 skill (ATTACK): 释放环形爆炸火球 |
| 太极符 | Taiji Talisman |  | Taiji talisman | 道家 符术 skill (ATTACK): 单体锁定攻击 |
| 夫妻对拜 | Spouse Bow |  | Wedding ceremony bow | 效果 结婚 skill (); NPC in 情缘岛; task: 完成任务所需要的物品，右键点击 |
| 央掘魔罗斩 | Angulimala Slash |  | Angulimala Buddhist figure; verify spelling | 释家 密宗 skill (ATTACK): 近距离攻击一个敌人 |
| 失心咒 | Mindless Hex |  | Mindless vs Lost Heart nuance | 道家 咒术 skill (LOWER): 产生眩晕 |
| 夺魄咒 | Soul Snatch |  | 魄 vs 魂 soul terminology | 道家 咒术 skill (LOWER): 暂时降低敌人的闪避 |
| 定身咒 | Rooting Hex |  | Rooting vs Immobilize nuance | 道家 咒术 skill (LOWER): 定身 |
| 心斋百念 | Fasting Mind Surge |  | Zhuangzi 'fasting of the mind' allusion | 儒家 火系 skill (ENHANCE): 提高火系法术伤害 |
| 息壤天落 | Xirang Skyfall |  | Xirang mythic self-renewing soil | 新增 下落 skill (ATTACK): 大量的黑色泥土以泥剑的形式从天垂直而降 |
| 惊天龙鸣 | Skyshatter Roar |  | Earth-shattering dragon roar | 怪物 skill (LOWER): 使敌人定身无法移动; 释家 密宗 skill (LOWER): 使敌人定身无法移动 |
| 我爱你 | I Love You |  | Literal phrase 'I Love You'; check UI context | 效果 结婚 skill () |
| 拜天地 | Bow to Heaven |  | Traditional wedding ritual phrase | 效果 结婚 skill (); NPC in 情缘岛; task: 完成任务所需要的物品，右键点击 |
| 拜恩师 | Bow to Mentor |  | Mentor bowing ritual | 效果 结婚 skill (); NPC in 情缘岛; task: 完成任务所需要的物品，右键点击 |
| 方星符 | Square Flame |  | Square star vs flame | 新增 飞行 skill (ATTACK): 发出方块型的火心伤害敌人 |
| 旋镖符 | Spinning Dart |  | Spinning dart/boomerang | 新增 飞行 skill (ATTACK): 发出回旋的毒门暗器伤害敌人 |
| 无相退魔斩 | Formless Purge |  | Formless / Non-sign Buddhist term | 释家 武道 skill (ATTACK): 近距离攻击一个敌人 |
| 明合凝神 | Bright Life Link |  | Bright spirit focus | 释家 禅宗 skill (RECOVER): 把自身生命转移给同伴 |
| 明合正气 | Clear Qi |  | Qi / righteousness phrasing | 释家 密宗 skill (ENHANCE): 缩短自身被缓慢时间 |
| 春灵幽梦 | Spring Dream |  | Poetic dream skill | Taoist summon skill: 召唤春灵幽梦; object: 此物品没有简介 |
| 智慧海明 | Wisdom Sea |  | Buddhist wisdom sea phrasing | 释家 密宗 skill (LOWER): 临时提高自身闪避率 |
| 月牙符 | Crescent Seal |  | Crescent talisman | 新增 飞行 skill (ATTACK): 发出月牙般的光镖伤害敌人 |
| 朱雀炎 | Vermilion Flame |  | Vermilion Bird flame | 道家 剑术 skill (ENHANCE): 提升火属性法术伤害 |
| 极乐通天斩 | Bliss Sky Cleave |  | Sukhavati / Pure Land / Bliss nuance | 怪物 skill (ATTACK): 攻击身前范围内的敌人; 释家 武道 skill (ATTACK): 攻击身前范围内的敌人 |
| 桃舞飘香 | Fragrant Peach |  | Peach dance fragrance | 效果 天气 skill (); object: 漫天散落桃花花雨 |
| 梅花符 | Plum Blossom |  | Plum blossom talisman | 新增 飞行 skill (ATTACK): 发出伤害敌人的符咒如同梅花的花瓣 |
| 梵如正术 | Brahman Art |  | Brahman / Sanskrit reference | 释家 禅宗 skill (ENHANCE): 临时减少所承受的伤害 |
| 江山易手 | Landslide Shift |  | Idiom for regime/territory change | 儒家 冰系 skill (REBOUND): 使部分伤害转为生命 |
| 灭魔神雷 | Demonbane Bolt |  | Demon-slaying divine thunder | 怪物 skill (ATTACK): 范围定点; 道家 咒术 skill (ATTACK): 范围定点 |
| 灼热之心符 | Blazing Heart |  | Blazing heart talisman | 新增 飞行 skill (ATTACK): 发出一颗灼热的火弹伤害敌人 |
| 烈火精魂 | Blazing Spirit |  | Blazing spirit soul | 新增 范围 skill (ATTACK): 多团火元素精魂成簇聚集给目标造成火性伤害 |
| 牧野流星 | Muye Meteor |  | Muye historical/mythic battle reference | 儒家 火系 skill (ATTACK): 释放一群下坠流星; 怪物 skill (ATTACK): 释放一群下坠流星 |
| 物我两忘 | Selfless Trance |  | Taoist/Zen absorption state | 道家 剑术 skill (ENHANCE): 牺牲防御来强化法攻 |
| 玄冰凝气 | Dark Ice Qi |  | Dark/Mysterious ice qi | 儒家 冰系 skill (IMMUNITY): 一段时间抵抗眩晕 |
| 玄武刺 | Black Tortoise Spike |  | Black Tortoise is cardinal beast; verify spike meaning | 道家 剑术 skill (ENHANCE): 提升冰属性法术伤害 |
| 玄雷噬血 | Blood Thunder |  | Dark/Mysterious thunder blood-devouring | 道家 咒术 skill (ATTACK): 释放天雷攻击敌人 |
| 白虎爪 | White Tiger Claw |  | White Tiger claw | 道家 剑术 skill (APPEND): 给飞剑附加定身效果 |
| 真韵圣佛击 | Sacred Buddha Hit |  | Dense Buddhist compound; verify nuance | 释家 武道 skill (ATTACK): 用强力攻击近距离敌人 |
| 破军符 | Army Breaker |  | Army breaker / Pojun star | 道家 符术 skill (ENHANCE): 为自己或他人加闪避 |
| 礼成 | Rite Complete |  | Ceremony completion phrase | 效果 结婚 skill (); NPC in 情缘岛; task: 完成任务所需要的物品，右键点击 |
| 神灵佐佑 | Divine Aid |  | Classical phrasing; verify tone and length | 道家 咒术 skill (SUMMON): 召唤一个风魔助战 |
| 禅释心经 | Zen Heart Sutra |  | Zen heart sutra | 释家 禅宗 skill (BASIC): 永久增加法术法防上限 |
| 离魂咒 | Soul Sever |  | Soul sever vs out-of-body | 道家 咒术 skill (LOWER): 暂时降低敌人的防御 |
| 秋灵依岚 | Autumn Spirit |  | 依岚 looks like a personal name | Taoist summon skill: 召唤秋灵依岚; object: 此物品没有简介 |
| 索命一剑 | Soul Reap Slash |  | Wuxia idiom for fatal strike | 道家 剑术 skill (ATTACK): 单体攻击 |
| 群体光灵蛇 | Group Light Snake |  | Light spirit serpent/snake | 新增 范围 skill (ATTACK): 召唤多道光蛇在一定范围内攻击目标。 |
| 群体幽冥红火 | Nether Red Flame |  | Netherworld red fire | 新增 范围 skill (ATTACK): 从地底召唤出大量冥红真火灼烧一定范围内的目标 |
| 群体幽冥蓝火 | Nether Blue Flame |  | Netherworld blue fire | 新增 范围 skill (ATTACK): 从地底召唤出大量冥蓝火灼烧一定范围内的目标 |
| 群体水凝结晶 | Water Crystal |  | same English as 水凝结晶 | 新增 范围 skill (ATTACK): 从土地中凝聚大量水元素用来攻击一定范围内的目标 |
| 群体玄冥鬼火 | Xuanming Ghost |  | Xuanming ghostfire | 新增 范围 skill (ATTACK): 释放出大量黄色玄冥火焰 |
| 群体金光万丈内凝剑 | Radiant Sword |  | Very long Chinese skill name | 新增 范围 skill (ATTACK): 释放多道光柱，中间凝聚起一把光剑，在一定范围内攻击目标 |
| 群体黑龙雷暴 | Black Dragon Bolt |  | same English as 黑龙雷暴 | 新增 范围 skill (ATTACK): 召唤多道黑龙轰击一定范围内的目标 |
| 般若梵兴 | Prajna Rise |  | Buddhist/Sanskrit term Prajna; verify meaning | 释家 密宗 skill (ENHANCE): 缩短自身被定身时间 |
| 菩提一气 | Bodhi Qi |  | Bodhi qi phrasing | 释家 武道 skill (BASIC): 永久增加攻击命中率 |
| 落魄咒 | Spirit Fall |  | 魄 vs Spirit fall nuance | 道家 咒术 skill (LOWER): 暂时降低敌人的攻击 |
| 达摩咒 | Daruma Hex |  | Daruma/Bodhidharma reference | 释家 禅宗 skill (ATTACK): 定点攻击敌人附加眩晕 |
| 退魔净水 | Purge Water |  | Purge water phrasing | 释家 武道 skill (ENHANCE): 为法术攻击附加冰伤害 |
| 退魔电气 | Purge Lightning |  | Purge + electric/lightning | 释家 武道 skill (ENHANCE): 为法术攻击附加电伤害 |
| 避水禅经 | Water Ward Sutra |  | Water ward sutra | 释家 禅宗 skill (ENHANCE): 临时增强冰防御力 |
| 避火禅经 | Fire Ward Sutra |  | Fire ward sutra | 释家 禅宗 skill (ENHANCE): 临时增强火防御力 |
| 避电禅经 | Lightning Ward |  | Lightning ward sutra | 释家 禅宗 skill (ENHANCE): 临时增强电防御力 |
| 金针凝爆 | Gold Needle Blast |  | Golden needle burst | 新增 范围 skill (ATTACK): 召唤大量能量针落地后爆炸攻击目标 |
| 铭心之火 | Engraved Flame |  | Engraved on heart fire | 儒家 火系 skill (BASIC): 增加法防上限 |
| 雪养天颜 | Frost Grace |  | Snow-nurtured heavenly countenance | 儒家 火系 skill (BASIC): 提高法力上限 |
| 雪崩天极 | Avalanche Zenith |  | Avalanche zenith phrasing | 儒家 冰系 skill (REBOUND): 使部分伤害转为法力 |
| 雷遁护域 | Thunder Ward |  | 遁 implies escape/stealth vs ward | 儒家 电系 skill (REBOUND): 自身范围形成一个电场 |
| 青光落地 | Cyan Light Fall |  | Cyan vs Azure/Green consistency | 新增 范围 skill (ATTACK): 从空中掉落范围青色光柱 |
| 须弥显圣刃 | Sumeru Edge |  | Mount Sumeru reference; verify localization style | 怪物 skill (ATTACK): 攻击自身周围所有敌人; 释家 武道 skill (ATTACK): 攻击自身周围所有敌人 |
| 驱神咒 | Demon Banish |  | 神 here may mean spirits/demons | 道家 咒术 skill (RECOVER): 牺牲召唤魔换取生命 |
| 高乐 | Mascot Gaole | Gaole | Proper/mascot name; verify pinyin vs English meaning | Taoist summon skill: 召唤吉祥物高乐; pet; pet: 帮助玩家战斗的宠物 |
| 鸠摩罗什刃 | Kumarajiva Blade |  | Kumarajiva is historical monk; unusual as blade | 释家 密宗 skill (ATTACK): 锁定攻击远距离敌人 |
| 鸾凤合鸣 | Phoenix Harmony |  | Luan and Feng birds harmony | 效果 结婚 skill (); NPC in 情缘岛; object: 鸾凤合鸣，情比金坚 |
| 麒麟牙 | Qilin Fang |  | Qilin fang | 道家 剑术 skill (APPEND): 给飞剑附加眩晕效果 |
| 龙凤呈祥 | Dragon Phoenix |  | Auspicious dragon and phoenix idiom | 效果 结婚 skill (); clothes: 结婚礼服，穿戴后无法攻击 |

### pet (47)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 万毒蝎王 | Myriad Venom Scorpion King | Myriad Venom King | 25 chars; exceeds 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 人参果 | Ginseng Fruit |  | Mythic item/fruit (Journey to the West) used as pet | pet; pet: 六一儿童节开出的可爱宠物 |
| 从从 | Congcong |  | Proper/pet name; verify if pinyin Congcong is desired | pet; pet: 帮助玩家战斗的宠物 |
| 优质火鸡肉 | Quality Turkey Meat | Quality Turkey | 20 chars; exceeds 16-char UI preference; meat as pet | pet; object: 优质火鸡肉，可以找杭州城NPC火鸡烹饪师烹饪； |
| 兔子 | Hare |  | same English as 兔 | pet; pet: 帮助玩家战斗的宠物 |
| 冥海龙女 | Nether Sea Dragon Maiden | Nether Dragon Girl | 23 chars; exceeds 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 冬之仙子 | Winter Fairy |  | 19 chars; exceeds 16-char UI preference | pet; pet: 试炼仙子处获得的幻灵宠物 |
| 冬之幻灵 | Winter Phantom Spirit | Winter Phantom | 22 chars; exceeds 16-char UI preference | pet; pet: 试炼仙子处获得的幻灵宠物 |
| 华南虎 | South China Tiger |  | 17 chars; slightly over 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 双尾浣熊 | Twin-Tail Raccoon |  | 17 chars; slightly over 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 启娴仙子 | Qixian Fairy |  | 19 chars; exceeds 16-char UI preference | pet; pet: 试炼仙子处获得的幻灵宠物 |
| 启娴幻灵 | Qixian Phantom Spirit | Qixian Phantom | 22 chars; exceeds 16-char UI preference | pet; pet: 试炼仙子处获得的幻灵宠物 |
| 哮天犬 | Xiaotian Hound |  | Mythic hound of Erlang Shen; verify if proper name | pet; pet: 帮助玩家战斗的宠物 |
| 嘉年华宠物 | Carnival Pet |  | 12 chars; verify event naming style | pet; pet: 帮助玩家战斗的宠物 |
| 噬炎鸟 | Flame-Devouring Bird | Flame-Devourer | 21 chars; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 多目狼蛛 | Many-Eyed Wolf Spider | Many-Eyed Spider | 21 chars; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物; enemy level 30 |
| 如烟 | Ru Yan | Ruyan | Poetic given name; verify pinyin Ru Yan vs Ruyan | pet (name) from data/pets/catalogue.json |
| 小小狗=_=! | Tiny Dog! | Tiny Dog | Emoticon/punctuation in name; verify if intended in UI | pet (name) from data/pets/catalogue.json |
| 幻月兔精灵 | Phantom Moon Spirit | Phantom Moon | 20 chars; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物，圣诞节日特色宠物； |
| 张大婶的鸡 | Aunt Zhang's Chicken | Aunt Zhang Hen | 19 chars; exceeds 16-char UI preference; Aunt Zhang | pet; pet: 张大婶家会生金蛋的鸡; enemy level 3 |
| 扣扣 | Koukou |  | Ambiguous/pet name or QQ reference; verify | pet; pet: 六一儿童节开出的可爱宠物 |
| 扬子鳄 | Yangtze Alligator | Yangtze Gator | 17 chars; slightly over 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 极品红斗篷 | Supreme Red Cloak |  | 18 chars; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 极品高乐 | Supreme Gaole |  | 高乐 likely transliteration/name; verify meaning | pet; pet: 帮助玩家战斗的宠物 |
| 水蓝妖蛛 | Azure Demon Spider |  | 19 chars; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物; enemy level 31 |
| 火鸡肉 | Turkey Meat |  | 11 chars; meat item used as pet name | pet; object: 火鸡肉，可以找杭州城NPC火鸡烹饪师烹饪； |
| 炙岩魔 | Blazing Rock Demon | Blazing Rock | 18 chars; exceeds 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 玄武地精 | Xuanwu Earth Spirit | Xuanwu Spirit | 19 chars; exceeds 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 现形的野猪 | Revealed Wild Boar | Revealed Boar | 18 chars; exceeds 16-char UI preference | pet; task: 完成任务所需要的物品 |
| 疾步龙 | Swiftstride Drake |  | 17 chars; slightly over 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 盘丝仙子 | Silk Web Fairy |  | 17 chars; slightly over 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 稚火龙 | Fledgling Fire Dragon | Fledgling Dragon | 19 chars; exceeds 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 红蚂蚁 | Red Ant |  | same English as 红蚁 | pet; pet: 帮助玩家战斗的宠物; enemy level 1 |
| 红魔鳄 | Red Demon Crocodile | Red Demon Croc | 16 chars; verify Demon Crocodile vs Demon Gator | pet; pet: 帮助玩家战斗的宠物 |
| 绿巨鳄 | Green Crocodile |  | 16 chars; verify Crocodile vs Gator | pet (name) from data/pets/catalogue.json |
| 绿魔鳄 | Green Demon Crocodile | Green Demon Croc | 17 chars; slightly over 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 腐骨恶灵 | Rotting Bone Evil Spirit | Rotting Bone Fiend | 26 chars; exceeds 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 蓝沙鳄 | Blue Sand Crocodile | Blue Sand Croc | 19 chars; exceeds 16-char UI preference | pet (name) from data/pets/catalogue.json |
| 蓝魔鳄 | Blue Demon Crocodile | Blue Demon Croc | 17 chars; slightly over 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 蓬莱地精 | Penglai Goblin |  | 15 chars; Penglai is place in pinyin, 地精 = Goblin | pet (name) from data/pets/catalogue.json |
| 西施犬 | Shih Tzu |  | Culture-bound pun/name (Xi Shi = Shih Tzu) | pet; pet: 帮助玩家战斗的宠物 |
| 超人 | Superman |  | Western superhero name in wuxia/xianxia pet list | pet (name) from data/pets/catalogue.json |
| 金甲魔蛛 | Gold Demon Spider |  | 18 chars; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物; enemy level 32 |
| 骷髅战魂 | Skeleton Battle Soul | Skeleton Soul | 20 chars; exceeds 16-char UI preference | pet; pet: 五一劳动节充值赠送的礼物 |
| 黄河象 | Yellow River Elephant | Yellow River Ele | 21 chars; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |
| 黑蚂蚁 | Black Ant |  | same English as 黑蚁 | pet; pet: 帮助玩家战斗的宠物; enemy level 14 |
| 齐天大圣 | Great Sage, Heaven's Equal | Heaven's Equal | 28 chars including spaces; exceeds 16-char UI preference | pet; pet: 帮助玩家战斗的宠物 |

### mount (3)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 七彩玉莲 | Seven-Color Jade Lotus | Seven-Color Lotus | 21 characters with spaces; exceeds 16-char pixel UI preference. | mount for 释家: 七彩魔玉炼成的云朵; mount, profession 释家: 七彩魔玉炼成的云朵 |
| 烟波浩淼 | Vast Mist |  | Poetic four-character idiom with broad water/mist imagery; 9 chars fits well but nuance can be subjective. | mount for 道家: 烟波浩淼穿云出; mount, profession 道家: 烟波浩淼穿云出 |
| 青黛 | Azure Brow |  | Literally dark indigo/cyan-black cosmetic pigment; poetic/ambiguous as a mount name. | mount for 儒家: 脑后有天神女锦黛的神鸟; mount, profession 儒家: 脑后有天神女锦黛的神鸟 |

### npc (87)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 一灯大师 | Master Yideng |  | Famous wuxia name (Master Yideng); verify IP/homage rules. | NPC in 杭州城 |
| 东施 | Dong Shi |  | Allusion to Dong Shi | quest NPC; quest giver NPC; NPC in 杭州城 |
| 九世乞丐 | Nine-Life Beggar |  | Culturally specific 'Nine Lives' beggar title; check lore meaning. | quest NPC; quest giver NPC; NPC in 杭州城 |
| 人厨子 | Human Cook |  | Literally 'Human Cook'; verify dark/cannibal lore context. | quest NPC; NPC in 雁荡山; NPC in 华东 |
| 候易 | Hou Yi | Houyi | Likely typo for Hou Yi or Houyi | quest NPC; NPC in 洞庭湖; NPC in 华中 |
| 傻柱子 | Sha Zhuzi |  | 傻 means foolish/simple; verify sensitivity/tone. | NPC in 杭州城; NPC in 华东 |
| 公子禹 | Young Master Yu |  | same English as 于公子 | quest NPC; quest giver NPC; NPC in 江陵府 |
| 删除主线序言 | Del Main Prologue |  | Looks like a quest/system action string rather than an NPC. | NPC in 杭州城 |
| 华陀 | Hua Tuo |  | Historical physician; standard pinyin is Hua Tuo (not Hua Tuo vs Hua Tuo spelling check). | quest NPC; NPC in 太湖湖底; NPC in 华东 |
| 后羿 | Hou Yi |  | Famous mythic archer Hou Yi; verify established English name. same English as 候易 | quest NPC; NPC in 华东 |
| 圣诞老人 | Santa Claus |  | Holiday NPC in a wuxia/xianxia game; confirm localization policy. | NPC |
| 天兵统帅 | Heavenly Troop Cmdr |  | Exceeds 16 characters; check celestial military hierarchy. | quest NPC |
| 太乙真人 | Taiyi Zhenren |  | Famous mythic figure; check established English name and 16-char limit. | quest NPC; NPC in 华东 |
| 太公佑 | Tai Gongyou |  | Verify pinyin/reading of name. | NPC in 杭州城; NPC in 华东 |
| 太白金星 | Taibai Jinxing |  | Mythic star deity name | NPC in 杭州城; NPC in 华东 |
| 奇门遁甲符 | Qimen Talisman | Qimen Dunjia Talisman | Qimen Dunjia talisman name | NPC in 主角; object: 传送到当前地图指定NPC身边 |
| 妖狐 | Fox Demon |  | Fox demon vs fox spirit | quest NPC; NPC in 华东; enemy |
| 嫦娥 | Chang'e |  | Missing apostrophe in machine translation ('Change'). | NPC in 杭州城; NPC in 华中 |
| 小破孩 | Little Rascal |  | Colloquial/humorous nickname ('Little Brat'). | quest NPC; quest giver NPC; NPC in 杭州城 |
| 常娥道姑 | Taoist Nun Chang'e |  | Typo for 嫦娥; exceeds 16 characters. | quest NPC; quest giver NPC; NPC in 武当山 |
| 张大妈 | Auntie Zhang |  | same English as 张大婶 | quest NPC |
| 张诚 | Zhang Cheng |  | Duplicate English 'Zhang Cheng' with 张逞. | quest NPC |
| 张逞 | Zhang Cheng |  | same English as 张诚 | quest NPC; quest giver NPC; NPC in 太湖 |
| 张道陵 | Zhang Daoling |  | Historical/mythic Taoist founder Zhang Daoling; verify established rendering. | NPC in 杭州城; NPC in 华东 |
| 张遗家人 | Zhang Yi's Family |  | 遗 may mean deceased or surname Yi; verify meaning. | quest NPC; quest giver NPC; NPC in 太湖 |
| 慧海禅师 | Zen Master Huihai |  | Exceeds 16 characters; verify UI fit. | quest NPC; NPC in 杭州城; NPC in 华东 |
| 慧缘禅师 | Zen Master Huiyuan |  | Exceeds 16 characters; verify UI fit. | quest NPC; NPC in 华东 |
| 我们的兄弟在这里浴血奋战,他们的家人都很担心，希望 | Brother Concern |  | Truncated dialogue line | npc (speaker) from task_ir:talk\武夷山秘道\李保正.txt |
| 提示_10级 | Tip Lv. 10 |  | Internal system/tip key rather than an NPC name. | NPC in 主角 |
| 提示_30级 | Tip Lv. 30 |  | Internal system/tip key rather than an NPC name. | NPC in 主角 |
| 提示_60级 | Tip Lv. 60 |  | Internal system/tip key rather than an NPC name. | NPC in 主角 |
| 搜客网 | Souke Web | Souke Net | Looks like a website/URL or UI/NPC label rather than a personal name. | npc (speaker) from task_ir:talk\杭州城\儒家传功长老.txt, task_ir:talk\杭州城\道家传功长老.txt |
| 文丑丑 | Wen Chouchou |  | Chouchou means ugly; could be a joke/opera name. | quest NPC; NPC in 武夷山秘道; NPC |
| 无名道士 | Nameless Taoist |  | Could mean Nameless Daoist or Wuming (given name). | quest NPC; NPC in 杭州城; NPC in 华东 |
| 杭州城怪人 | Hangzhou Oddity |  | Exceeds 16 characters in 12px pixel UI. | NPC |
| 杭州老妪 | Hangzhou Old Woman |  | Exceeds 16 characters; 老妪 is literary 'old woman'. | quest NPC; quest giver NPC; NPC in 杭州城 |
| 浪翻云 | Lang Fanyun |  | Classic wuxia name (Lang Fanyun); verify if homage. | quest NPC; NPC in 七星洞; NPC in 华东 |
| 混元大仙 | Grand Immortal Hunyuan |  | Exceeds 16 characters; check established mythic/xianxia rendering. | quest NPC; NPC in 五行山 |
| 清明杂货商 | Qingming Peddler |  | Qingming festival or place name; verify context. | quest NPC |
| 火鸡 | Turkey | Fire Chicken | Literally 'turkey' (bird/food), may be a pun or monster/pet. | NPC |
| 牛郎 | Niulang | Niu Lang | Folklore figure (Cowherd); verify pinyin vs established English. | NPC in 杭州城; NPC |
| 猪妖 | Boar Fiend |  | 妖 rendered as Fiend here vs Demon in 青狗妖/core 魔=Demon. | NPC in 杭州城 |
| 王二麻子 | Wang Ermazi |  | 麻子 refers to pockmarks; classic folk/wuxia rogue name. | quest NPC; enemy level 12; enemy |
| 王母娘娘 | Queen Mother West |  | Exceeds 16 characters; established mythic figure. | quest NPC; NPC in 华东 |
| 王维 | Wang Wei (Taihu) | Wang Wei | Parenthetical location tag in English; verify if '(Taihu)' is intended. | quest NPC; NPC in 太湖湖底; NPC in 华东 |
| 王道婆 | Old Taoist Woman Wang |  | 道婆 has negative/folkloric nuance; verify tone. | quest NPC; NPC in 杭州城; NPC in 华东 |
| 王难姑 | Wang Nangu |  | Nangu is rare/punny; verify name. | quest NPC; NPC in 杭州城; NPC in 华东 |
| 白夫子 | Master Bai |  | 夫子 is traditional teacher/master; verify name vs title. | quest NPC; quest giver NPC; NPC in 杭州城 |
| 白素贞 | Bai Suzhen |  | Famous mythic/folklore figure (Legend of the White Snake); check established English name. | quest NPC; NPC in 华东 |
| 百晓生 | Baixiaosheng |  | Wuxia literary name | NPC in 杭州城; NPC in 华东 |
| 百草仙 | Baicao Immortal |  | Overlaps with 百药仙; verify distinctness. | quest NPC; NPC in 奇石洞; NPC in 华东 |
| 百药仙 | Hundred-Herb Immortal |  | Overlaps with 百草仙; verify distinctness. | quest NPC |
| 相面道士 | Face-Reader Taoist |  | Face-reading fortune teller; verify UI fit. | NPC in 江陵府; NPC in 华中 |
| 知百事 | Zhi Baishi | All-Knowing | Literally 'Knows Everything'; check if nickname or title. | quest NPC; NPC in 杭州城; NPC in 华东 |
| 禁毒官 | Poison Ban Officer |  | 禁毒 usually means anti-drug/narcotics; check game context. | quest NPC |
| 第三个月。 | The Third Month |  | Looks like dialogue or event text rather than an NPC name/title. | npc (speaker) from task_ir:talk\杭州城\王大仙.txt, task_ir:talk\杭州城\茅山道士.txt |
| 第三者纠 不放。 | Third Party Clings |  | Looks like dialogue/narrative line; possible typo in source. | npc (speaker) from task_ir:talk\杭州城\王大仙.txt, task_ir:talk\杭州城\茅山道士.txt |
| 结情侣的流程 | Lovers Process |  | System/guide title in NPC list | npc (speaker) from task_ir:talk\主角\提示_10级.txt, task_ir:talk\主角\提示_30级.txt |
| 绝情仙子 | Heartless Fairy |  | Exceeds 16 characters; check lore meaning. | NPC in 杭州城; NPC in 华东 |
| 绣花婆婆 | Granny Xiu |  | 绣花 means embroidery; verify if nickname or role. | NPC in 杭州城; NPC in 华东 |
| 羊皮 | Sheepskin |  | Item or material in NPC list | NPC in 江陵府; material: 制造武器、衣服、鞋子的材料 |
| 胡人 | Foreigner |  | Hu historically refers to non-Han northern/western peoples; verify tone. | quest NPC; quest giver NPC; NPC in 太湖 |
| 胡猎人 | Hunter Hu |  | Ambiguous if Hu is surname or ethnic label. | quest NPC |
| 胡猎头 | Headhunter Hu |  | Likely typo for 胡猎人 or mercenary/bounty role. | quest giver NPC; NPC in 武夷山; NPC in 华东 |
| 苦道人 | Bitter Taoist |  | Could mean Bitter Daoist or Ku (surname) Daoist. | quest NPC; NPC in 仙霞岭; NPC in 华东 |
| 茅山道士 | Maoshan Daoist |  | Maoshan has specific cultural/occult connotations; verify policy. | NPC in 杭州城; NPC in 华东 |
| 行货商 | Traveling Peddler |  | Similar to 行脚商 (Itinerant Trader); verify distinction. | quest NPC; NPC in 杭州城; NPC in 华东 |
| 西山老妖 | West Mountain Fiend |  | Exceeds 16 characters; classic trope villain name. | quest NPC; NPC in 武夷山秘道; NPC |
| 观音大士 | Guanyin |  | Locked as Guanyin in core rules; verify if title is dropped. | quest NPC; NPC in 华东 |
| 货郎 | Traveling Peddler |  | same English as 行货商 | quest NPC; NPC in 华东 |
| 赃物处理专员 | Loot Handler |  | Exceeds 16 characters; check quest/role context. | NPC in 华东 |
| 赵大妈 | Auntie Zhao |  | same English as 赵大婶 | quest NPC; NPC in 杭州城; NPC in 华东 |
| 释武尊 | Shi Wuzun |  | Buddhist-martial尊 title; verify lore origin. | NPC in 杭州城; NPC in 华东 |
| 钟馗 | Zhong Kui |  | Famous mythic/folklore figure Zhong Kui; verify established English name. | quest NPC |
| 钥匙孔--地离 | Keyhole - Earth Li |  | Bagua trigram in name | NPC in 华中 |
| 钥匙孔--天艮 | Keyhole - Heaven Gen |  | Trigram 'Gen' in name; verify if puzzle/object label belongs in NPC. | NPC in 华中 |
| 钥匙孔--天震 | Keyhole - Heaven Zhen |  | Trigram 'Zhen' in name; verify if puzzle/object label belongs in NPC. | NPC in 华中 |
| 铁卦真人 | Perfected Tiegua |  | Tiegua vs Tiegui; check intended character/lore. | quest NPC; quest giver NPC; NPC in 江陵府 |
| 项处 | Xiang Chu |  | Verify reading/name; could be typo for 项羽 or similar. | NPC in 杭州城 |
| 风月婆婆 | Granny Fengyue |  | 风月 has romantic/brothel connotations; verify context. | NPC in 天目山; NPC in 杭州城; NPC in 华东 |
| 飞升的过程 | Ascension Steps |  | System/guide title in NPC list | npc (speaker) from task_ir:talk\主角\提示_60级.txt |
| 鬼谷 | Guigu |  | Could be Guiguzi (Master of Ghost Valley) or Guigu place/sect name. | quest NPC; quest giver NPC; NPC in 武夷山 |
| 魔教妇人 | Demon Cult Woman |  | 魔教 is Demon Cult; check if cult name is locked. | quest NPC |
| 鲁老夫子 | Old Master Lu |  | Verify if Lu is surname and Lao Fuzi is title. | quest NPC; NPC in 华东 |
| 鸥冶子 | Ou Yezi |  | Likely duplicate/typo of 欧冶子 (Ou Yezi). same English as 欧冶子 | quest NPC |
| 黑白子 | Hei Baizi |  | Go/weiqi reference ('Black and White'); verify character. | quest NPC; quest giver NPC; NPC in 杭州城 |
| 龙凤两仪 | Dragon-Phoenix Dual |  | Daoist/wuxia concept; unclear if title, pair, or artifact. | NPC in 情缘岛; object: 两心相印,情意绵绵 |

### monster (29)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 丰臣野望 | Toyotomi Yabou |  | Toyotomi Yabou (野望 = Ambition); verify Japanese/Chinese reading. | enemy level 50 |
| 华仁 | Hua Ren |  | Personal name; verify whether boss/NPC and pinyin accuracy. | enemy level 50 |
| 华府家丁 | Hua Manor Retainer | Hua Manor Servant | 华府 is a proper estate/manor name; check pinyin vs meaning. | enemy level 50 |
| 变异的慧清 | Mutated Huiqing |  | 慧清 is character name; check if boss/NPC. | enemy level 60 |
| 天兵千夫长 | Heavenly Troop Millenarian | Heavenly 1000-Man Cmdr | 25 chars exceeds 16-char UI preference; may truncate. | enemy level 50 |
| 巨狰魔 | Giant Zheng Demon | Zheng Demon | 狰 (Zheng) is a mythic beast from Shan Hai Jing; verify meaning/name | enemy level 65 |
| 巫毒象魔 | Voodoo Elephant Demon | Hex Elephant | Cultural term 'Voodoo' in xianxia setting | enemy level 66 |
| 幂海幻女 | Mihai Illusion Maiden | Minghai Illusion Maiden | 幂 is likely typo for 溟/冥 (nether/sea); check source text. | enemy level 100 |
| 张大头 | Zhang Datou |  | 大头 (Big Head) may be nickname or personal name. | enemy level 60 |
| 斑纹虎 | Striped Tiger |  | same English as 斑纹猛虎 | enemy level 18; enemy |
| 易水 | Yi Shui |  | Historic river Yi Shui; check if place or character. | enemy level 90 |
| 李继富 | Li Jifu |  | Personal name; verify pinyin. | enemy level 60; enemy |
| 林天保 | Lin Tianbao |  | Personal name; verify pinyin and boss status. | enemy level 60 |
| 树精 | Tree Spirit |  | same English as 树灵 | enemy level 25; enemy |
| 楮太守 | Chu Taishou | Chu Prefect | 楮 is rare surname Chu; 太守 is Prefect/Governor. | enemy level 65 |
| 法海 | Fahai |  | Famous monk Fahai from Legend of the White Snake. | enemy level 55 |
| 猪烈刚 | Zhu Liegang |  | Personal name with 猪 (Pig); verify boss name vs pun. | enemy level 63 |
| 田封 | Tian Feng |  | Personal name; verify pinyin. | enemy level 18 |
| 秦虎 | Qin Hu |  | Personal name Qin Hu; check pinyin. | enemy level 60; enemy |
| 绿毛水龟 | Green-Fur Turtle | Moss Water Turtle | 毛 is Fur/Hair on a turtle; verify if intentional or Moss/Algae | enemy level 62 |
| 罗刹鬼 | Rakshasa Ghost |  | Rakshasa is a mythic/Buddhist figure; verify if treated as creature type | enemy level 50 |
| 蓬蒙魔身 | Peng Meng Demon Form |  | 蓬蒙 is mythical archer Peng Meng; check pinyin. | enemy level 55 |
| 赤明 | Chi Ming |  | Mythic/daoist name Chiming; check pinyin vs established name. | enemy level 65 |
| 赤水 | Chi Shui |  | Mythic/historic river Chi Shui; check if place or character. | enemy level 45; enemy |
| 赤郎君 | Chi Langjun |  | 郎君 is honorific/lord; verify if name or title. | enemy level 35 |
| 青面羊魔 | Qing-Face Goat Demon | Cyan-Face Goat | Contains pinyin 'Qing' for 青 and exceeds 16 chars | enemy level 65 |
| 青须寒鬼 | Qing-Beard Frost Ghost | Cyan-Beard Frost | Contains pinyin 'Qing' for color 青 (Cyan/Green/Blue) and exceeds 16 chars | enemy level 62 |
| 魉 | Liang Specter | Liang | Rare mythological creature (Wangliang/Liang); verify established localization | enemy level 75 |
| 魔种慧清 | Demon-Seed Huiqing |  | 慧清 is character name; check if boss/NPC. | enemy level 35 |

### item (341)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 七宝卷轴 | Seven Treasure Scroll | Seven Treasures Scroll | 七宝 is Seven Treasures | object: 在有效期内，神器活动时使用此道具不用组队也可进入花雨洞2层活动地图 |
| 七宝神仙图 | Seven Treasure Immortal Painting |  | Over 16 chars; Seven Treasures Immortal scroll | object: 进入花雨洞二层参与神器活动所需的道具 |
| 七宝靴 | Seven Treasure Boots |  | 七宝 is Seven Treasures | shoes, profession 道家: 缝有七宝图样的靴子 |
| 七星阵 | Seven-Star Formation | Seven-Star Array | 七星阵 is Seven-Star Array/Formation | material: 制造50级以上(包含50级)某些武器的材料 |
| 万年舍利子 | Millennia Relic |  | Over 16 chars; 舍利子 = sarira/relic | gem: 与其他宝石组合可以让装备具有回复类属性 |
| 万象法袍 | Myriad-Robe | Myriad Robe | Missing Myriad noun before Robe | clothes, profession 儒家: 绘有万象更新阵的发袍 |
| 三界水 | Three Realms Water |  | Three Realms water | object: 酿酒的材料 |
| 丝缕巾 | Silk Thread Scarf |  | Silk thread scarf/kerchief | hat, profession 释家: 金丝玉缕巾 |
| 中秋国庆礼包 | Moon & Nat. Day |  | Over 16 chars; check exact title | object: 充值奖励的礼包，右键使用后会获得经验元神的奖励，还会随机获得一种特殊奖励。 |
| 丹参 | Danshen Root |  | Traditional herb; check pinyin vs meaning | object: 制药的材料 |
| 九天神蛟杖 | Nine Heaven Flood Dragon Staff |  | Over 16 chars; flood dragon (蛟) staff | weapon, profession 儒家: 被九天的圣人收复的神蛟,自动化身为法杖为圣人所用,不知何时起落入人间. |
| 九阴勾魂剑 | Nine Yin Soul Sword |  | Nine Yin / soul-hooking sword; check lore | weapon, profession 道家: 由千个得道的高僧的骨骸所锻造而成. |
| 乾坤战袍 | Qiankun War Robe | Heaven-Earth War Robe | 乾坤 is un-translated pinyin; check if Qiankun is preferred | clothes, profession 道家: 绘有袖里乾坤图的道袍 |
| 乾坤杖 | Qiankun Staff |  | Qiankun (Heaven & Earth) staff | weapon, profession 儒家: 铸有乾坤八门阵的利杖 |
| 乾坤靴 | Qiankun Boots |  | 乾坤 is Qiankun | shoes, profession 道家: 内藏乾坤的靴子. |
| 二锅头 | Erguotou |  | Erguotou liquor; pinyin kept | food: 回复法力的物品 |
| 云绕雾缭靴 | Cloud-Mist Boots |  | 云绕雾缭 is Cloud-Mist | shoes, profession 释家: 传说穿此靴能够腾云驾雾. |
| 五倍子 | Gallnut |  | Gallnut; traditional medicinal material | object: 制药的材料 |
| 五色神靴 | Five-Color Divine Boots | Five-Color Boots | 五色 is Five-Color | shoes, profession 儒家: 散发出五彩夺目光芒的精工鞋子 |
| 五色项链 | Five-Color Necklace |  | 五色 is Five-Color | adornment: 散发着五彩夺目光芒的项链 |
| 五行卷轴 | Five Elements Scroll |  | Overlaps with Five Elements Scroll same English as 五行诀 | object: 在有效期内使用不组队也可进入五行山山洞三层的道具。 |
| 亚麻 | Flax |  | 亚麻 is Flax | object: 制造衣服、帽子、护腕、鞋子的材料 |
| 人间泪 | Mortal Tear |  | Mortal realm tears | object: 完成任务所需物品 |
| 仙侣定情戒 | Bond Devotion Ring |  | Over 16 chars; immortal couple love-pledge ring | object: 情侣间不离不弃，永远相爱的象征；使用后会将玩家传送到自己情侣的身边； |
| 仙侣风云榜 | Bond Top Rank |  | Over 16 chars; check vs Top Rankings | object: 右键点击可查看仙侣排行 |
| 仙凰魔舞刃 | Phoenix Demon Blade |  | Over 16 chars | weapon, profession 释家: 用凤凰的骨头以及羽翼制成的神刃. |
| 仙宗法袍 | Imm. Sect Robe | Immortal Sect Robe | Abbreviated Imm. may exceed or clip UI | clothes, profession 儒家: 仙家宗门之法袍 |
| 仙履靴 | Immortal Slipper Boots | Immortal Boots | 仙履 is Immortal Slipper | shoes, profession 儒家: 精致的靴子 |
| 仙缘酒 | Immortal Bond Wine | Immortal Fate Wine | 仙缘 is Immortal Bond / Fate | food: 回复法力的物品 |
| 伏魔靴 | Demon-Subduing Boots |  | 伏魔 is Demon-Subduing | shoes, profession 道家: 绘有群魔伏首图样的靴子 |
| 何首乌 | Fo-Ti Root |  | Traditional herb; check if kept as Fo-Ti or pinyin Heshousu | object: 酿酒、制药的材料 |
| 佛光手镯 | Buddha Light Bangle |  | 佛光 is Buddha Light | bracer, profession 道家: 佛光普照的玄精手镯 |
| 佳偶天成 | Heaven-Made Match |  | 4-char idiom; verify item context | clothes: 结婚礼服，穿戴后无法攻击 |
| 元旦春节礼包 | New Year Pack |  | New Year + Spring Festival combined | object: 充值奖励的礼包，右键使用后会获得经验元神金钱的奖励，还会随机获得一种特殊道具奖励。 |
| 八仙靴 | Eight Immortals Boots |  | 八仙 is Eight Immortals | shoes, profession 释家: 绘有八仙图样的靴子 |
| 八宝汤圆 | Eight-Treasure Tangyuan |  | Eight-treasure sweet glutinous rice balls | food: 活动奖励，回复生命的物品 |
| 六一大礼包 | Child. Day Pack |  | June 1 Children's Day | object: 节日特色礼包，打开后可以获得总额100万的经验丹,30颗元神丹、10颗宠物经验丹以及造型可爱的极仙宠物一只. |
| 六月童趣礼包 | Childhood Pack |  | June childhood fun theme | object: 充值奖励的礼包，右键使用后会获得经验元神金钱的奖励，还会获得随机物品奖励。 |
| 兰之柬 | Orchid Invitation |  | Orchid letter/invitation | object: 结婚请柬，右键点击可传送到结婚场景桃花岛. |
| 冰莲钗 | Ice Lotus Hairpin |  | 钗 is Hairpin; verify if decorative | hat, profession 儒家: 雕有冰莲花花芯的钗子 |
| 净化紫龙晶 | Purified Purple Dragon Crystal |  | Over 16 chars | gem: 与其他宝石组合可以让装备具有提高类增强类属性攻击防御类摄取类回复类属性 |
| 凌波神冠 | Lingbo Sacred Crown |  | Lingbo (Luo River goddess); verify pinyin vs meaning | hat, profession 儒家: 凌波圣女所佩带的神冠. |
| 凌霄圣冠 | Lingxiao Saint Crown |  | Lingxiao Palace; verify pinyin vs meaning | hat, profession 儒家: 凌霄宝殿的震殿圣冠. |
| 凌霄醉太白 | Lingxiao Drunken Li Bai | Lingxiao Spirit | Culture-bound pun/literary reference (Li Bai drinking wine in Ling霄). Long name (19 chars). | food: 传说是玉帝赐给李白的仙酒，饮用瞬间恢复法力2500 |
| 凤凰项链 | Phoenix Necklace |  | 凤凰 is Phoenix | adornment: 嵌有凤凰火精的项链 |
| 凤羽钗 | Phoenix Plume Hairpin | Phoenix Feather Pin | 凤羽 is Phoenix Feather/Plume | hat, profession 道家: 加有龙筋而自形成的羽钗 |
| 凤舞星夜靴 | Phoenix Starlight Boots | Phoenix Starlight | 凤舞星夜 is Phoenix Starlight | shoes, profession 儒家: 绘有凤凰飞翔夜空的顶级靴子 |
| 分金刀 | Gold Split Saber |  | Mo Jin / tomb-raiding gold-dividing saber trope | weapon, profession 释家: 分金似天成的魔刀 |
| 创世衍宏卷轴 | Creation Grand Scroll | Creation Scroll | Long name; exceeds 16 chars | object: 重置全部生活技能的必需品 |
| 劳动礼包 | May Day Gift Pack |  | May Day / Labor Day; check vs 劳动节礼包 | object: 五一充值活动赠送的礼品 |
| 千网手镯 | Thousand-Web Bangle |  | 千网 is Thousand-Web | bracer, profession 儒家: 千年蜘蛛织就的玄精手镯 |
| 卧龙护手 | Crouching Dragon Bracer |  | Over 16 chars; Crouching Dragon motif | bracer, profession 儒家: 内有千年蛰伏的卧龙的护腕 |
| 参灵兽王酒 | Ginseng Spirit Beast King Wine | Ginseng Beast Wine | Long name; exceeds 16 chars | food: 回复法力的物品 |
| 古锭刀 | Ancient Ingot Saber |  | Famous wuxia saber (Sun Jian); check lore | weapon, profession 释家: 上古神器之一,拥有神秘的力量,传说曾经避开海水. |
| 吉祥项链 | Auspicious Necklace |  | 吉祥 is Auspicious | adornment: 仙人加持的项链 |
| 君子 | Gentleman |  | Gentleman; verify if wedding/title/item | ring: 结婚戒指，代表海枯石烂，此情不渝的的爱意 |
| 含香手镯 | Fragrant Bangle |  | 含香 is Fragrant | bracer, profession 道家: 内含异香的奇特手镯 |
| 启世轮回卷轴 | Genesis Rebirth Scroll | Rebirth Scroll | Long name; exceeds 16 chars | object: 右键使用后重置全部战斗技能点 |
| 善缘果 | Virtue Fruit |  | Virtuous affinity / good karma fruit | object: 可以洗去邪恶的仙果，使用一个洗去1点PK值 |
| 噬仙液 | Immortal Bane Liquid |  | Immortal-devouring liquid | object: 合成特殊材料的物品 |
| 噬魂血魔杖 | Soul-Devouring Blood Demon Staff |  | Over 16 chars | weapon, profession 儒家: 被恶魔下过血咒的法杖,相传能吞噬人的灵魂. |
| 噬魂靴 | Soul-Devouring Boots |  | 噬魂 is Soul-Devouring | shoes, profession 儒家: 精致到让人有一种噬魂感觉的靴子 |
| 四世开源卷轴 | Four Origins Scroll | Origin Reset Scroll | Long name; exceeds 16 chars | object: 右键使用后重置全部潜能点 |
| 四相酒 | Four Symbols Wine | Four Aspects Wine | 四相 is Four Phenomena / Aspects | food: 回复法力的物品 |
| 四飞促销礼包 | 4th Asc. Promo Box |  | Over 16 chars; 四飞 = 4th ascension | object: 为庆祝四次飞升特制定的促销礼包，右键使用后获得99个声望丹及1个四次飞升丹； |
| 回复卷轴 | Restore Scroll |  | Ambiguous restore target (HP/MP/Stamina) | object: 右键使用，激活合成栏内一件装备的回复附加属性，效果不累加 |
| 土地卷轴 | Earth God Scroll | Earth Deity Scroll | 土地 is Earth God / Land deity | object: 有效期内无限使用土地神符 |
| 圣战靴 | Holy War Boots |  | 圣战 is Holy War | shoes, profession 道家: 圣战士鲜血祝福过的神靴 |
| 地劫神剑 | Earth Calamity Sword |  | Earth Calamity / tribulation lore | weapon, profession 道家: 5000年前大地经历过一起空前浩劫,陆地上的生物几乎全部灭绝,相传正是这柄不知来历的神剑拯救了大地以及万物. |
| 坤灵丹 | Kun Spirit Pill |  | Kun (Earth/Yin) spirit pill; verify game role | food: 回复生命的物品 |
| 夜鸢靴 | Night Kite Boots |  | 夜鸢 is Night Kite | shoes, profession 儒家: 坠有夜鹫神爪的靴子 |
| 天业火剑 | Sky Karma Sword |  | Karma fire (业火) lore | weapon, profession 道家: 天庭降于人间的仙器 |
| 天书残卷 | Heavenly Tome Fragment |  | Heavenly Tome fragment; check lore | object: 学习技能所需道具；记载有绝密武功的天书，可惜已经残缺不全了； |
| 天寒戈杖 | Sky Frost Halberd Staff |  | Over 16 chars | weapon, profession 儒家: 天庭降于人间的仙器 |
| 天机法袍 | Celestial Robe | Celestial Mech Robe | 天机 is Celestial Mechanism/Fate, rendered as Celestial | clothes, profession 儒家: 含有一点天机之气的法袍 |
| 天炎钺杖 | Sky Flame Axe Staff |  | Over 16 chars | weapon, profession 儒家: 天庭降于人间的仙器 |
| 天煞魔剑 | Sky Sha Demon Sword |  | Tian Sha / calamity star lore | weapon, profession 道家: 曾经被魔怪所利用,嗜杀过天上的神仙. |
| 天融宝刀 | Sky Melt Saber |  | Verify 融 (melt/fuse) meaning | weapon, profession 释家: 天庭降于人间的仙器 |
| 天铁 | Sky Iron |  | 天铁 is Sky Iron / Meteoric Iron | material: 制造武器的材料 |
| 天魔护手 | Heaven Demon Bracer |  | Over 16 chars | bracer, profession 儒家: 天魔曾经戴过的护手 |
| 天麻 | Gastrodia |  | 天麻 is Gastrodia Root | object: 制药的材料 |
| 太古灵剑 | Ancient Spirit Sword |  | 太古 = Primordial/Ancient | weapon, profession 道家: 太古时期留下的灵剑. |
| 奇缘锁 | Fate Lock |  | 奇缘 is Miraculous Bond / Fate | object: 活动物品 |
| 女娲战袍 | Nuwa War Robe |  | Nuwa is mythic figure; check established English spelling | clothes, profession 释家: 画有女娲之相的战袍 |
| 好运发晶 | Fortune Rutilated Quartz |  | Over 16 chars | gem: 与其他宝石组合可以让装备具有属性攻击防御类摄取类回复类属性 |
| 好运当头 | Good Fortune Ahead |  | 4-char idiom; verify item context | adornment: 增加好运的腰佩 |
| 如意天翔靴 | Ruyi Sky-Soaring Boots | Ruyi Sky Boots | 如意天翔 is Ruyi Sky-Soaring | shoes, profession 儒家: 着此靴即可翱翔于仙,魔,人三界. |
| 妖魔蓝王髓 | Demon Blue King Marrow | Fiend Blue Marrow | 妖魔蓝王髓 is Fiend Blue Marrow | gem: 与其他宝石组合可以让装备具有回复类属性 |
| 完整的冰之水晶 | Intact Ice Crystal |  | Over 16 chars | gem: 完整的冰结晶 |
| 完整的火之水晶 | Intact Fire Crystal |  | Over 16 chars | gem: 完整的火结晶 |
| 完整的雷之水晶 | Intact Thunder Crystal |  | Over 16 chars | gem: 完整的雷结晶 |
| 山香 | Mountain Thyme |  | 山香 is Mountain Thyme | object: 制丹的材料 |
| 巫蛊灵刀 | Gu Spirit Saber |  | Gu poison/witchcraft lore; check sensitivity/lore | weapon, profession 释家: 传闻是苗族神秘的蛊王所打造的刀. |
| 帝光手镯 | Sovereign Gleam Bangle | Sovereign Light Bangle | 帝光 is Sovereign/Emperor Light | bracer, profession 释家: 内含千年地皇之气的玄精手镯 |
| 帝女手镯 | Imperial Daughter Bangle | Princess Bangle | 帝女 is Imperial Daughter / Princess | bracer, profession 儒家: 皇家之极品手镯 |
| 平和海蓝宝 | Peace Aquamarine |  | Over 16 chars; 平和 = peaceful/calm | gem: 与其他宝石组合可以让装备具有增强类属性攻击防御类摄取类回复类属性 |
| 平静手镯 | Serenity Bangle |  | 平静 is Serenity/Calm | bracer, profession 道家: 含有静心石炼制的手镯 |
| 幸运题 | Lucky Trivia | Lucky Quiz | 幸运题 is Lucky Quiz | object: 此物品没有简介 |
| 幻冥魔羽杖 | Illusion Nether Demon Plume Staff |  | Over 16 chars | weapon, profession 儒家: 传说冥王本体是大鹏神鸟,被收复后用它的羽翼锻造成了此法杖. |
| 幻影手镯 | Illusion Bangle |  | 幻影 is Illusion/Phantom | bracer, profession 释家: 幻魔俯身的手镯 |
| 幻月兔提升卷轴 | Phantom Moon Rabbit Boost Scroll | Moon Rabbit Scroll | Long name; exceeds 16 chars | object: 圣诞节特殊宠物幻月兔的提升卷轴，提升后幻月兔变为幻月兔精灵，形象不变各项属性会有一定幅度的提升； |
| 强化宝石碎片 | Enhance Gem Shard |  | Over 16 chars | object: 10个强化宝石碎片可。以合成1个强化宝石。 |
| 强质玉片 | Tough Jade Shard |  | Verify 强质 meaning | material: 制造装备的特殊材料 |
| 彩金项链 | Polychrome Gold Necklace | Polychrome Necklace | 彩金 is Polychrome Gold | adornment: 五彩真金打造的项链 |
| 心心相印 | Hearts Aligned |  | 4-char idiom; verify item context | object: 两心相印,情意绵绵 |
| 思念汤圆 | Yearning Tangyuan |  | Yearning tangyuan | food: 活动奖励，回复法力的物品 |
| 恶灵真元 | Evil Spirit True Qi |  | Check 灵 (Spirit) vs 魔 (Demon) usage | object: 恶灵灵气所聚之真元，可以引来黄金BOSS万恶聚灵。 |
| 情投意合 | Kindred Hearts |  | 4-char idiom; verify item context | adornment: 内蕴情投意合图的腰佩 |
| 情真意切 | True Devotion |  | 4-char idiom; verify item context | clothes: 结婚礼服，穿戴后无法攻击 |
| 慧灵酒 | Wise Spirit Wine |  | 慧灵 is Wise Spirit | food: 回复法力的物品 |
| 战神之靴 | War God Boots |  | 战神 is War God | shoes, profession 释家: 拥有战神祝福的靴子 |
| 护国礼包 | Guard Pack |  | Over 16 chars; verify event meaning | object: 右键使用，可获得经验元神声望奖励，并随机获得一种双倍或者挂机道具效果1小时 |
| 护身戒指 | Guardian Soul Ring |  | Guardian soul vs protective ring | ring: 拥有护身魂魄的戒指 |
| 推广员大礼包 | Promoter Pack |  | Over 16 chars; promoter/referral pack | object: 推广员系统的奖励，请右键使用。 |
| 揽凤靴 | Cloud-Phoenix Boots |  | 揽凤 is Cloud-Phoenix | shoes, profession 儒家: 缝制出凤舞云间的靴子 |
| 摄取卷轴 | Drain Scroll |  | Ambiguous drain target | object: 右键使用，激活合成栏内一件装备的摄取附加属性，效果不累加 |
| 斑玉手镯 | Mottled Jade Bangle |  | 斑玉 is Mottled Jade | bracer, profession 释家: 用远古斑驳玉磨制的护腕 |
| 新手卡大礼包 | Novice Card Pack |  | Over 16 chars; starter card/code pack | object: 使用新手卡获得的奖励，请右键使用。 |
| 无双手镯 | Peerless Bangle |  | 无双 is Peerless | bracer, profession 儒家: 无双天造护手镯 |
| 无常丹 | Impermanence Pill |  | Wuchang / Impermanence; check if tied to Impermanence deities | food: 回复生命的物品 |
| 无形钗 | Formless Hairpin |  | 无形 is Formless/Invisible | hat, profession 儒家: 无形即有形之钗 |
| 无色金字水晶 | Clear Pyramid Crystal |  | Over 16 chars | gem: 可镶嵌于装备上的稀有宝石 |
| 日月冠 | Sun and Moon Crown |  | Over 16 chars | hat, profession 儒家: 吸收了日,月光华的头冠. |
| 星光灿烂 | Starlight Splendor |  | Starlight splendor | object: 璀璨星光闪耀天际 |
| 星影手镯 | Star Shadow Bangle |  | 星影 is Star Shadow | bracer, profession 儒家: 天外陨石打造的手镯 |
| 普通题 | Normal Trivia | Normal Quiz | 普通题 is Normal Quiz | object: 此物品没有简介 |
| 智者之靴 | Sage Boots |  | 智者 is Sage | shoes, profession 道家: 惟有智者方可穿得上的神奇靴子 |
| 朝霞映日靴 | Dawn-Sun Glow Boots | Dawn Sun Boots | 朝霞映日 is Dawn-Sun Glow | shoes, profession 道家: 绘有朝霞映日图的神奇靴子 |
| 村酿 | Village Brew |  | 村酿 is village-brewed wine/liquor | food: 回复法力的物品 |
| 松子枣泥月饼 | Pine Date Mooncake |  | Long name; exceeds 16 chars | object: 松子和枣泥做陷，精致而甜美，右键使用。 |
| 极品卷轴 | Supreme Scroll |  | 极品 is Supreme in core vocab | object: 右键使用，将生活栏一个道具提升至极品，类别保持不变 |
| 桂花蜜露酒 | Osmanthus Dew Wine |  | Long name; exceeds 16 chars | food: 回复法力的物品 |
| 梦幻之铠 | Dreamlike Mail | Dreamlike Armor | 铠 is Armor/Mail; check consistency | clothes, profession 释家: 如梦似幻般的战甲 |
| 梦蝶血舞杖 | Dream Butterfly Blood Dance Staff |  | Over 16 chars; Zhuangzi butterfly dream motif | weapon, profession 儒家: 千只蝶精的鲜血炼制而成的法杖. |
| 死之凝魄 | Death Soul Condensation | Death Soul Shard | 死之凝魄 is Death Soul Shard | object: 完成任务所需物品 |
| 比翼双飞卷轴 | Twin Flight Scroll | Twin-Wing Scroll | 比翼双飞 is idiom for flying wing-to-wing / lovers | object: 有效期内无限双飞 |
| 水影手镯 | Water Shadow Bangle |  | 水影 is Water Shadow | bracer, profession 道家: 可以倒映人影如水般的玄精护腕 |
| 水晶百果月饼 | Crystal Mixed Fruit Mooncake | Crystal Fruit Cake | Long name; exceeds 16 chars | object: 百果陷月饼，水晶般晶莹，右键使用。 |
| 沧海法衣 | Sea-Vast Robe | Ocean Realm Robe | Ambiguous scale: 沧海 means Vast Ocean / Boundless Sea. | clothes, profession 儒家: 内蕴万千沧海的法衣 |
| 泣鬼封魔刀 | Weeping Ghost Demon-Sealing Saber |  | Over 16 chars | weapon, profession 释家: 传说是一嗜鬼灭魔的英雄所有,这柄宝刀可批天开地. |
| 流云映月靴 | Drifting Cloud Moon Boots | Drifting Cloud Boots | 流云映月 is Drifting Cloud Moon | shoes, profession 释家: 绘有流云映月图的神奇靴子 |
| 济元遁地石 | Jiyuan Escape Stone | Jiyuan Escape Gem | Jiyuan is likely a place name or proper noun in Xian Lv Qi Yuan lore. | object: 合成'五行定位符'的必需品 |
| 浪漫七夕礼包 | Qixi Romance Pack |  | Over 16 chars | object: 浪漫七夕礼包，右键使用后会获得经验、金钱、仙侣定情戒及随机获得一个特殊道具作为奖励 |
| 淑女 | Lady |  | Lady; verify if wedding/title/item | ring: 结婚戒指，代表海枯石烂，此志不渝的爱情 |
| 淑女无暇钻戒 | Lady Flawless Diamond Ring |  | Source typo 无暇 (flawless); verify text | ring: 结婚戒指，代表海枯石烂，此志不渝的爱情 |
| 深绿巾 | Deep Green Scarf |  | Deep green scarf/kerchief | hat, profession 释家: 五华翠绿丝织就的头巾 |
| 清酒 | Clear Wine |  | 清酒 can mean clear wine or Japanese sake | food: 回复法力的物品 |
| 渺世道冠 | World-Detached Tao Crown |  | Over 16 chars | hat, profession 道家: 传闻带上它即可渺视天下众生. |
| 澜沧法裙 | Lancang Skirt |  | Lancang is Lancang River; verify if place/name | clothes, profession 儒家: 缝有澜沧天轮图的法裙 |
| 灵参酒 | Spirit Ginseng Wine |  | 灵参 is Spirit Ginseng | food: 回复法力的物品 |
| 灵宝道袍 | Lingbao Robe | Lingbao Tao Robe | Lingbao is Taoist treasure/deity; verify proper name | clothes, profession 道家: 负有神明祝福的道袍. |
| 灵气发晶 | Qi Rutilated Quartz |  | Over 16 chars | material: 制造装备的特殊材料 |
| 灵气天铁 | Qi Sky Iron |  | Qi Sky Iron; verify consistency | material: 制造装备的特殊材料 |
| 灵气玉髓 | Qi Chalcedony |  | 灵气玉髓 is Qi Chalcedony | material: 制造装备的特殊材料 |
| 灵气紫龙晶 | Qi Purple Dragon Crystal |  | Over 16 chars | material: 制造装备的特殊材料 |
| 灵气舍利子 | Qi Sarira |  | Sarira with Qi; check vs Relic/Sarira | material: 制造装备的特殊材料 |
| 灵气蓝王髓 | Qi Blue King Marrow | Qi Larimar | 灵气蓝王髓 is Qi Larimar | material: 制造装备的特殊材料 |
| 灵气金字水晶 | Qi Golden Character Crystal |  | Over 16 chars | material: 制造装备的特殊材料 |
| 灵气闪灵钻 | Qi Flash Spirit Diamond | Qi Flash Diamond | Herkimer Qtz vs Flash Spirit Diamond | material: 制造装备的特殊材料 |
| 灵犀道冠 | Spirit Insight Tao Crown |  | Lingxi (heart-to-heart) idiom/motif | hat, profession 道家: 带此头盔能够洞察天机,与神仙无异. |
| 灵芝仙酒 | Lingzhi Immortal Wine |  | 灵芝 is Lingzhi mushroom | food: 万年灵芝所化仙酒，饮用瞬间恢复法力5000 |
| 灵花酒 | Spirit Flower Wine |  | 灵花 is Spirit Flower | food: 回复法力的物品 |
| 灵草酒 | Spirit Herb Wine |  | 灵草 is Spirit Herb | food: 回复法力的物品 |
| 灵韵发晶 | Aura Rutilated Quartz |  | Over 16 chars | material: 制造武器的材料 |
| 灵韵海蓝宝 | Aura Aquamarine |  | Over 16 chars | material: 制造武器的材料 |
| 灼热项链 | Scorching Necklace |  | 灼热 is Scorching | adornment: 注有火精魄的散发着温暖的项链 |
| 炉顶冠 | Furnace Top Crown |  | Verify meaning/typo for 炉鼎 (alchemical furnace) | hat, profession 儒家: 炉顶金华冠 |
| 炎蛇食妖剑 | Flame Serpent Fiend-Devouring Sword |  | Over 16 chars; 妖 vs 魔 | weapon, profession 道家: 由地狱曾经的守护神兽炎蛇化身而成的剑. |
| 点金杖 | Gold-Dotted Staff |  | Touch-of-gold / alchemy staff | weapon, profession 儒家: 点点金斑的钝杖 |
| 炼兽卷轴 | Beast Scroll | Smelt Beast Scroll | 炼兽 is beast refining/smelting | object: 右键使用，把生活技能栏内一只低于80级的宠物等级提高到80级 |
| 烈焰护手 | Blazing Flame Bracer |  | Over 16 chars | bracer, profession 儒家: 可以散发出火焰的护手 |
| 烧酒 | Distilled Wine |  | 烧酒 is distilled liquor / baijiu / soju | food: 回复法力的物品 |
| 牛黄 | Ox Bezoar |  | 牛黄 is Ox Bezoar | object: 酿酒、制药的材料 |
| 犀角 | Rhino Horn |  | Rhino Horn is simple; verify if monster drop name | object: 酿酒、制药的材料 |
| 狂战靴 | Berserker Boots |  | 狂战 is Berserker | shoes, profession 释家: 狂神鲜血熔炼而出的神奇靴子 |
| 玄铁剑 | Dark Iron Sword |  | Wuxia dark/cold iron material; check series | weapon, profession 道家: 含有玄铁的好剑 |
| 玉石项链 | Jade Necklace |  | 玉石 is Jade | adornment: 玉精质地的项链 |
| 玉莲钗 | Jade Lotus Hairpin |  | 玉莲 is Jade Lotus | hat, profession 道家: 雕有莲花宝座的钗子 |
| 玉蓝珊冠 | Jade Blue Coral Crown |  | Over 16 chars; 珊 = coral | hat, profession 道家: 蓝田玉芯珊瑚冠 |
| 玉髓 | Chalcedony | Jade Marrow | 玉髓 is Jade Marrow | material: 制造武器的材料 |
| 王不留行 | Cowherb Seed | Vaccaria Seed | Herb name with literal meaning 'King cannot stop'. Standard TCM term Wangbuliuxing / Cowherb seed. | object: 制药的材料 |
| 王者之靴 | Sovereign Boots |  | 王者 is Sovereign | shoes, profession 儒家: 拥有王者之气的神靴 |
| 珍珠丸子 | Pearl Meatballs |  | Pearl meatballs; check vs Glazed Meatballs | food: 回复体力的物品 |
| 珍珠项链 | Pearl Necklace |  | 珍珠 is Pearl | adornment: 蚌精珍珠串就的项链 |
| 珠联璧合 | Pearl & Jade Match |  | 4-char idiom; verify item context | clothes: 结婚礼服，穿戴后无法攻击 |
| 琉光剑 | Glazed Gleam Sword |  | 琉 = glazed/lapis; check against 琉璃 | weapon, profession 道家: 通体闪着金光的宝剑,相传的由天宫琉璃所制. |
| 琉璃丸子 | Glazed Meatballs |  | Glazed meatballs; 琉璃 = glazed/lapis | food: 回复体力的物品 |
| 瑶池仙姬裙 | Yaochi Fairy Skirt |  | 瑶池 is Yaochi (Jade Pool); verify mythic name | clothes, profession 儒家: 瑶池仙子穿的仙裙. |
| 璇玑冠 | Xuanji Crown |  | Xuanji (armillary/dipper star); verify pinyin vs meaning | hat, profession 道家: 内藏璇玑的头冠. |
| 甘草白果酒 | Licorice Ginkgo Nut Wine | Licorice Ginkgo Wine | Long name; exceeds 16 chars | food: 回复法力的物品 |
| 生之凝魄 | Life Soul Condensation | Birth Soul Shard | 生之凝魄 is Birth Soul Shard | object: 完成任务所需物品 |
| 画魂符卷 | Soul Sketch Talisman Scroll |  | Over 16 chars; soul-painting talisman | object, profession 道家: 成捆出售的画魂纸右键点击即可获得 |
| 疾电护手 | Swift Lightning Bracer |  | Over 16 chars | bracer, profession 儒家: 疾风闪电魂的手镯 |
| 病之凝魄 | Illness Soul Condensation | Sickness Soul Shard | 病之凝魄 is Sickness Soul Shard | object: 完成任务所需物品 |
| 白虎之铠 | White Tiger Armor |  | 白虎 is White Tiger (Four Symbols) | clothes, profession 释家: 嵌有白虎之牙的铠甲 |
| 百花妖鸣钗 | Hundred Flowers Demon Cry Hairpin | Hundred Flower Pin | Long name; exceeds 16 chars | hat, profession 儒家: 由上百只得道的花妖锻炼成的发钗. |
| 相思剑 | Yearning Sword |  | Lovesickness / Xiangsi motif | weapon, profession 道家: 相思化作锋刃的利剑 |
| 真武道袍 | True Martial Robe | Zhenwu Tao Robe | Zhenwu is deity/martial term; verify rendering | clothes, profession 道家: 真武真君祝福的道袍 |
| 知世酒 | Worldly Wisdom Wine | Worldly Wine | 知世 is worldly wisdom | food: 回复法力的物品 |
| 知音百年 | Century Soulmate |  | Century-long soulmate; verify item context | clothes: 结婚礼服，穿戴后无法攻击 |
| 破军宝铠 | Pojun Armor |  | 破军 is Pojun / Army-Breaking star | clothes, profession 释家: 传闻一将军曾穿此宝甲,成为战无不胜的神话人物. |
| 破空神刃 | Sky-Rending Divine Blade |  | Over 16 chars | weapon, profession 释家: 相传此神刃本是一上古魔物所有,它更凭借此魔物辟开过天空. |
| 碎钻 | Diamond Shard |  | 碎钻 is Diamond Shard/Chip | object: 细碎的钻石 |
| 祝融宝刀 | Zhurong Treasure Saber |  | Zhurong (fire god) lore; verify name/meaning | weapon, profession 释家: 火神祝融火元炼就的宝刀 |
| 神女冠 | Goddess Crown |  | Goddess vs Wushan Goddess | hat, profession 儒家: 天上的神女所佩带的头冠. |
| 神秘天铁 | Mystic Meteor Iron | Mystic Sky Iron | 神秘 is Mystic/Mysterious | gem: 与其他宝石组合可以让装备具有回复类属性 |
| 神鸢冠 | Divine Vulture Crown |  | 神鸢 = divine kite/hawk; check set/lore | hat, profession 释家: 注有神鹫之魄的发冠 |
| 神鸢法袍 | Divine Eagle Robe | Divine Kite Robe | 神鸢 is divine kite/hawk | clothes, profession 儒家: 神鹫附身的法袍 |
| 神龙酒 | Divine Dragon Wine |  | 神龙 is Divine Dragon | food: 回复法力的物品 |
| 福气东来 | Blessings Donglai |  | Good fortune coming from the East | adornment: 拥有福气仙缘气的通灵玉佩 |
| 福禄冕 | Fortune and Emolument Crown |  | Over 16 chars; Fu-Lu ceremonial crown | hat, profession 道家: 福禄天齐的道冠 |
| 秋水碧玉靴 | Autumn Jade Boots |  | 秋水碧玉 is Autumn Jade | shoes, profession 儒家: 上古碧玉混合蓝田秋水打造而成的靴子. |
| 移星追月靴 | Star-Shifting Moon Boots | Star-Shifting Boots | 移星追月 is Star-Shifting Moon | shoes, profession 儒家: 传说能够跟上星星移动的速度,追上月亮的脚步. |
| 紫参 | Purple Ginseng |  | Check if purple ginseng or distinct herb | object: 制药的材料 |
| 紫微帝袍 | Ziwei Emperor Robe |  | Ziwei is star/emperor title | clothes, profession 儒家: 相传此袍为皇帝所有,由于色彩微微泛紫而得名. |
| 紫晶项链 | Violet Crystal Necklace | Amethyst Necklace | 紫晶 is Violet Crystal / Amethyst | adornment: 镶嵌有万年紫精心的项链 |
| 紫蓝钻戒 | Violet-Blue Diamond Ring |  | Over 16 chars | ring: 紫蓝之精打造的戒指 |
| 紫金散 | Purple Gold Powder |  | Purple-gold powder; check mineral/herb lore | food: 回复生命的物品 |
| 紫霞玄天刀 | Purple Mist Mystic Sky Saber |  | Over 16 chars; Zixia (Purple Mist) wuxia motif | weapon, profession 释家: 九天玄幻的紫霞凝结而成的神刃. |
| 紫霞逐月靴 | Purple Dawn Moon Boots | Purple Dawn Boots | 紫霞逐月 is Purple Dawn Moon | shoes, profession 儒家: 布有移星追月阵的神奇靴子 |
| 紫魔法裙 | Demon Magic Skirt | Purple Demon Skirt | 紫魔 is Purple Demon; verify if set prefix | clothes, profession 儒家: 紫肤魔瞳皮制造的法裙 |
| 紫麻 | Purple Hemp |  | 紫麻 is Purple Hemp | object: 制造衣服、鞋子的材料 |
| 紫龙晶 | Purple Dragon Crystal |  | Over 16 chars | material: 制造武器的材料 |
| 红升散 | Red Ascent Powder |  | Traditional powder/alchemical medicine | food: 回复生命的物品 |
| 红玉金冠 | Red Jade Gold Crown |  | Over 16 chars | hat, profession 释家: 好似千年红玉般的金冠 |
| 红花蜜露酒 | Safflower Dew Wine |  | Long name; exceeds 16 chars | food: 回复法力的物品 |
| 红花酒 | Safflower Wine |  | 红花 is Safflower | food: 回复法力的物品 |
| 纳华水 | Essence Water |  | Verify 纳华 meaning or pinyin | object: 合成特殊材料的物品 |
| 绮罗灵冠 | Fine Silk Spirit Crown |  | Over 16 chars; 绮罗 = fine silk | hat, profession 道家: 带有绮丽香气的道家灵冠. |
| 绯焰手镯 | Crimson Flame Bangle |  | 绯焰 is Crimson Flame | bracer, profession 释家: 用火焰精魄所释放的绯红火焰炼制的手镯 |
| 绯红项链 | Crimson Necklace |  | 绯红 is Crimson | adornment: 含有了千年的少女绯红血的项链 |
| 绿宝石戒指 | Emerald Ring |  | same English as 翠绿戒指 | ring: 嵌有绿宝石的戒指 |
| 缘启之戒 | Bond Dawn Ring |  | same English as 启缘之戒 | ring: 用启缘明芯打造的戒指 |
| 缘启金戒 | Bond Dawn Gold Ring |  | same English as 启缘金戒 | ring: 用启缘明芯打造的戒指 |
| 缘启钻戒 | Bond Dawn Diamond Ring |  | same English as 启缘钻戒 | ring: 用启缘明芯打造的戒指 |
| 缘启铜戒 | Bond Dawn Copper Ring |  | same English as 启缘铜戒 | ring: 用启缘明芯打造的戒指 |
| 缘启银戒 | Bond Dawn Silver Ring |  | same English as 启缘银戒 | ring: 用启缘明芯打造的戒指 |
| 缥灵通神衣 | Piaoling God Robe | Eth.-Spirit God Robe | Piaoling is ambiguous/poetic; check if proper name or epithet | clothes, profession 道家: 相传此衣上负有神明的灵魂,穿此衣者可受到其庇佑. |
| 羞月手镯 | Moon-Shying Bangle |  | 羞月 is Moon-Shying | bracer, profession 儒家: 羞月女神的手镯 |
| 翔羽杖 | Soaring Plume Staff |  | Soaring plume staff | weapon, profession 儒家: 嵌有飞翔之羽的硬杖 |
| 老之凝魄 | Old Age Soul Condensation | Old Age Soul Shard | 老之凝魄 is Old Age Soul Shard | object: 完成任务所需物品 |
| 老白干 | Laobaigan |  | Laobaigan liquor; pinyin kept | food: 回复法力的物品 |
| 聚灵露 | Spirit Dew |  | 聚灵露 is Spirit-Gathering Dew | object: 合成特殊材料的物品 |
| 聚神魄 | Gather Soul Essence | Soul Essence | 聚神魄 is Soul Essence | object: 合成特殊材料的物品 |
| 能力提高卷轴 | Ability Scroll | Capability Scroll | 能力 is Ability/Capability | object: 右键使用，激活合成栏内一件装备的增强力量敏捷体质精神附加属性，效果不累加 |
| 腾龙游天刀 | Soaring Dragon Sky-Roaming Saber |  | Over 16 chars | weapon, profession 释家: 刀身上刻有腾龙游天图案的刀 |
| 舍利子 | Sarira |  | Sarira / Buddhist relic; check consistency | material: 制造武器的材料 |
| 花妖之心 | Flower Demon Heart |  | Flower demon/fiend heart; check 妖 vs 魔 | object: 百年花妖的花心，集齐3个可以在百花仙子处兑换一个仙侣定情戒 |
| 花灵玉露酒 | Flower Jade Dew Wine |  | Long name; exceeds 16 chars | food: 回复法力的物品 |
| 花雕 | Huadiao Wine |  | 花雕 is Huadiao wine | food: 回复法力的物品 |
| 花雕戒指 | Floral Carved Ring |  | Huadiao / carved floral ring | ring: 雕有鲜花绽放的乌金戒指 |
| 英雄帖 | Hero Invitation |  | Hero invitation/challenge scroll | object: 帮派比武大会入场券 |
| 荧光点点 | Firefly Sparks |  | Firefly sparks | object: 散落星星点点的萤光之火 |
| 莲玉手镯 | Lotus Jade Bangle |  | 莲玉 is Lotus Jade | bracer, profession 释家: 千年莲花玉打造的手镯 |
| 莲芯隐珠靴 | Lotus Core Hidden Pearl Boots | Lotus Pearl Boots | Long name; exceeds 16 chars | shoes, profession 道家: 坠有莲花芯并用珍珠串联的靴子 |
| 莲花环绕靴 | Lotus Ring Boots |  | 莲花环绕 is Lotus Ring | shoes, profession 道家: 冰莲环绕的神奇靴子 |
| 菊之柬 | Chrysanthemum Invitation |  | Chrysanthemum letter/invitation | object: 结婚请柬，右键点击可传送到结婚场景情缘岛 |
| 菩提灵冠 | Bodhi Spirit Crown |  | Over 16 chars; Bodhi = 菩提 | hat, profession 道家: 菩提祖师曾佩带的灵冠. |
| 葛布 | Kudzu Cloth |  | Kudzu cloth; verify material name | object: 制造衣服、帽子、护腕、鞋子的材料 |
| 蒴翟叶 | Elder Leaf |  | Botanical/herb name; verify reading and meaning | object: 制药的材料 |
| 蓝染巾 | Blue Dyed Scarf |  | Blue-dyed scarf/kerchief | hat, profession 道家: 蕴有蓝灵之魂的道巾 |
| 蓝王髓 | Blue King Marrow |  | 蓝王髓 is Blue King Marrow | material: 制造武器的材料 |
| 蓝色极光 | Blue Aurora |  | Over 16 chars; check if cosmetic/title/item | ring: 活动奖励 |
| 蛇胆酒 | Snake Gall Wine |  | 蛇胆 is Snake Gallbladder | food: 回复法力的物品 |
| 蜜椒田鸡 | Honey Pepper Frog |  | 蜜椒田鸡 is Honey Pepper Frog | food: 回复体力的物品 |
| 蜜露酒 | Nectar Wine |  | 蜜露 is Nectar / Honey Dew | food: 回复法力的物品 |
| 蝉雨靴 | Cicada Rain Boots |  | 蝉雨 is Cicada Rain | shoes, profession 道家: 由千年雨水凝结成的薄如蝉翼般的靴子. |
| 蟹肉烧麦 | Crab Shumai |  | Crab Shumai | food: 回复体力的物品 |
| 血色玉髓 | Blood Chalcedony |  | 血色玉髓 is Blood Chalcedony | gem: 可镶嵌于装备上的稀有宝石 |
| 行天圣靴 | Skywalk Saint Boots | Skywalk Saint | 行天圣 is Skywalk Saint | shoes, profession 儒家: 行走于天地之间的圣靴. |
| 观音渡莲靴 | Guanyin Crossing Lotus Boots | Guanyin Lotus Boots | Long name; exceeds 16 chars | shoes, profession 道家: 传说观音大士曾穿此靴踏莲而行度过南海. |
| 试炼卷轴 | Trial Scroll |  | Duplicates Trial Manual / 试炼诀 | object: 在有效期内使用不组队也可进入试炼幻境的道具。 |
| 试炼诀 | Trial Manual | Trial Scroll | 诀 vs 卷轴 translation consistency | object: 进入试炼幻境所必须的物品，组满队右键使用。 |
| 诸葛帽 | Zhuge Hat |  | Zhuge Liang style hat; check pinyin vs meaning | hat, profession 道家: 仿制诸葛武侯所带之冠 |
| 豹纹靴 | Leopard Print Boots | Leopard Boots | 豹纹 is Leopard Print | shoes, profession 释家: 绘有豹纹的普通鞋子 |
| 豹肉烧烤 | Roast Leopard Meat |  | Over 16 chars | food: 回复体力的物品 |
| 赤壁回春 | Chibi Spring Return |  | Chibi / Red Cliffs spring-return motif | adornment: 由千年青玉雕刻出玉佩 |
| 赤血神靴 | Crimson Blood Divine Boots | Crimson Blood Boots | 赤血 is Crimson Blood | shoes, profession 道家: 赤血魔鲜血熔炼而成的神奇靴子 |
| 跌打散 | Bruise Powder |  | Trauma/bruise liniment powder | food: 回复生命的物品 |
| 踏云靴 | Cloudstep Boots |  | 踏云 is Cloudstep | shoes, profession 释家: 踏云仙子祝福过的神奇靴子 |
| 踏浪靴 | Wavestep Boots |  | 踏浪 is Wavestep | shoes, profession 儒家: 缝有群浪逐云的精致靴子 |
| 轮回法杖 | Samsara Staff |  | Samsara / reincarnation staff | weapon, profession 儒家: 轮回大阵定身的轮回法杖 |
| 运和三才 | Fortune Three Talents |  | Three Talents (Heaven/Earth/Man) luck motif | adornment: 雕有运和三才图的腰佩 |
| 连枝相依 | Twin-Branch Bond |  | Poetic idiom; verify item type and effect | clothes: 结婚礼服，穿戴后无法攻击 |
| 追星踏影靴 | Star-Chasing Shadow-Step Boots | Starshadow Boots | Long name; exceeds 16 chars | shoes, profession 释家: 绘有追星踏月图的神奇靴子 |
| 追风靴 | Wind-Chasing Boots | Windchaser Boots | 追风 is Windchaser | shoes, profession 道家: 绘有追风赶月阵的极品靴子 |
| 逆天道冠 | Heaven-Defying Tao Crown |  | Over 16 chars | hat, profession 道家: 可以改变命运,逆天而行的道冠. |
| 醉魔神靴 | Drunken Demon Divine Boots | Drunken Demon Boots | 醉魔 is Drunken Demon | shoes, profession 释家: 酒仙附魔的靴子 |
| 野味火锅 | Game Hotpot |  | 野味 is Game Meat | food: 回复体力的物品 |
| 金丝束霞靴 | Gold Thread Dawn Boots | Gold Dawn Boots | 金丝束霞 is Gold Dawn | shoes, profession 儒家: 纳有彩霞并用金丝围边的鞋子 |
| 金字水晶 | Golden Character Crystal |  | Over 16 chars; verify 金字 meaning | material: 制造武器的材料 |
| 金束蓝珊靴 | Gold Coral Boots |  | 金束蓝珊 is Gold Coral | shoes, profession 道家: 用金丝束边海蓝珊瑚为图的极品靴子 |
| 金玉神靴 | Gold Jade Divine Boots | Gold Jade Boots | 金玉 is Jin Yu | shoes, profession 儒家: 上古黄玉打造成的神靴. |
| 金环三蛇酒 | Gold-Ring Three-Snake Wine | Gold-Ring Snake Wine | Long name; exceeds 16 chars | object: 使用三条金环剧毒蛇所泡之酒，饮用瞬间恢复法力500 |
| 金绣革履 | Gold Stitch Shoes |  | Over 16 chars; gold-embroidered leather shoes | shoes, profession 道家: 金丝缝就的葛靴 |
| 金蝶钗 | Golden Butterfly Hairpin | Golden Butterfly Pin | 金蝶 is Golden Butterfly | hat, profession 道家: 雕满金蝶祝福的头盔 |
| 银光手镯 | Silver Glow Bangle |  | 银光 is Silver Glow | bracer, profession 释家: 银光流萤的手镯 |
| 销魂羽衣 | Soul-Stirring Feather Robe | Rapturous Feather Robe | 销魂 can mean soul-stirring or ecstatically moving | clothes, profession 道家: 如梦似幻般销魂的羽衣 |
| 闪灵钻 | Flash Spirit Diamond |  | 闪灵钻 translated as Flash Spirit Diamond | material: 制造武器的材料 |
| 闪烁手镯 | Shimmer Bangle |  | 闪烁 is Shimmer/Twinkle | bracer, profession 儒家: 有着闪烁之光的手镯 |
| 闪电神靴 | Lightning Divine Boots | Lightning Boots | 闪电 is Lightning | shoes, profession 道家: 电母附魔之靴 |
| 防风 | Saposhnikovia |  | 防风 is Saposhnikovia herb | object: 制药的材料 |
| 降真香 | Dragon Blood Wood |  | 降真香 is Dragon Blood Wood | object: 制药的材料 |
| 降魔圣靴 | Demon-Subduing Saint Boots | Demonbane Boots | 降魔 is Demonbane | shoes, profession 道家: 菩提祖师降魔时曾经所穿的圣靴. |
| 陨星杖 | Meteorite Staff |  | Meteorite staff | weapon, profession 儒家: 由天外飞石,打造的法杖. |
| 隐珠靴 | Hidden Pearl Boots |  | 隐珠 is Hidden Pearl | shoes, profession 释家: 隐有群珠连环扣的靴子 |
| 雄黄 | Realgar |  | 雄黄 is Realgar | object: 炼制丹药的材料 |
| 雪纷飞 | Snow Flurry |  | 雪纷飞 is Drifting Snow | object: 漫天散落洁白的雪片 |
| 雷鸣护手 | Thunderclap Bracer |  | Over 16 chars | bracer, profession 儒家: 雷鸣巨人鲜血炼制的护手 |
| 霜华耀日靴 | Frost Sun Boots |  | 霜华耀日 is Frost Sun | shoes, profession 释家: 吸收了玄霜以及太阳的光华的靴子. |
| 霸王帖 | Overlord Notice |  | Overlord notice/challenge scroll | object: 个人比武大赛入场券 |
| 霹雳护手 | Tempest Bracer |  | Over 16 chars | bracer, profession 儒家: 加有霹雳阵的护手 |
| 青冥宝剑 | Cyan Nether Treasure Sword |  | Over 16 chars; Qingming sky/nether | weapon, profession 道家: 冥界的宝剑,剑身泛着青紫色的流光. |
| 青埃散 | Green Dust Powder |  | Verify 埃 meaning/typo | food: 回复生命的物品 |
| 青芒鳞靴 | Azure Awn Scale Boots | Azure Scale Boots | 青芒鳞 is Azure Scale | shoes, profession 儒家: 嵌有青龙鳞的神奇靴子 |
| 青锋剑 | Qingfeng Sword |  | Famous wuxia sword name; pinyin kept | weapon, profession 道家: 清光利锋的宝剑 |
| 青霜剑 | Cyan Frost Sword |  | Wuxia sword name; check frost/cyan consistency | weapon, profession 道家: 剑出鞘便有青霜扑面的宝剑 |
| 题卷 | Quiz Scroll |  | Exam/quiz scroll; verify gameplay use | object: 此物品没有简介 |
| 飞火流星靴 | Flying Fire Meteor Boots | Fire Meteor Boots | 飞火流星 is Fire Meteor | shoes, profession 释家: 传闻有流星般速度,泛着飞火般微光的靴子. |
| 飞鹿靴 | Flying Deer Boots |  | 飞鹿 is Flying Deer | shoes, profession 释家: 缝有鹿腾九天图样的鞋子 |
| 食用蛛卵 | Edible Spider Egg |  | Edible spider egg; verify item context | object: 烹饪的材料 |
| 馒头 | Mantou |  | Steamed bun; check vs 包子 | food: 回复体力的物品 |
| 驱云手镯 | Cloud-Drive Bangle |  | 驱云 is Cloud-Drive | bracer, profession 道家: 传说能够驱云吞物的手镯 |
| 驳雾手镯 | Mist-Part Bangle |  | 驳雾 is Mist-Part | bracer, profession 释家: 可以驱雾惑敌的手镯 |
| 驿站卷轴 | Post Scroll | Post Station Scroll | 驿站 is courier/post station | object: 有效期内无限使用驿站符 |
| 鬼泣魔冠 | Ghost Weep Demon Crown |  | Over 16 chars | hat, profession 儒家: 相传由魔鬼的眼泪凝结成的魔冠. |
| 魔战靴 | Demon War Boots |  | 魔战 is Demon War | shoes, profession 释家: 用魔战神的鲜血浸泡过的神靴 |
| 魔舞之靴 | Demon Dance Boots |  | 魔舞 is Demon Dance | shoes, profession 儒家: 善魔护体的神奇靴子 |
| 魔魄 | Demon Soul |  | 魔魄 is Demon Soul | object: 活动物品，可以兑换神秘奖励 |
| 鳄鱼浓汤 | Crocodile Broth |  | Over 16 chars | food: 回复体力的物品 |
| 鸳鸯剑 | Mandarin Duck Twin Swords |  | Mandarin duck pair motif; check if paired item | weapon, profession 道家: 蕴有鸳鸯泣血的道家双剑 |
| 鹤顶丹 | Crane Crest Pill |  | Crane-crest / traditional poison trope | food: 回复生命的物品 |
| 麒麟道冠 | Qilin Tao Crown |  | Over 16 chars; Qilin = 麒麟 | hat, profession 道家: 注有麒麟宝血的道冠 |
| 黄酒 | Yellow Wine |  | 黄酒 is Yellow Rice Wine | food: 回复法力的物品 |
| 黑暗闪灵钻 | Dark Flash Spirit Diamond | Dark Flash Diamond | Dark Herkimer vs Dark Flash Diamond | gem: 与其他宝石组合可以让装备具有提高类增强类属性攻击防御类摄取类回复类属性 |
| 黛玉手镯 | Dark Jade Bangle |  | 黛玉 is Dark Jade / Daiyu | bracer, profession 释家: 千年黛玉手镯 |
| 龙凤汤圆 | Dragon-Phoenix Tangyuan |  | Dragon-phoenix tangyuan | food: 活动奖励，回复体力的物品 |
| 龙战靴 | Dragon War Boots |  | 龙战 is Dragon War | shoes, profession 释家: 拥有战龙之魂的神靴 |
| 龙斩宝刀 | Dragon-Slaying Treasure Saber |  | Over 16 chars | weapon, profession 释家: 相传二郎神用这柄宝刀怒斩龙王十三太子. |
| 龙虎宝酒 | Dragon Tiger Wine |  | 龙虎 is Dragon and Tiger | food: 回复法力的物品 |
| 龙鳖跌打酒 | Dragon Softshell Turtle Bruise Wine | Dragon Turtle Wine | Long name; exceeds 16 chars | object: 百年龙鳖之血酒，敷用瞬间恢复体力500 |

### item_quest (127)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 《冥冥定数》 | Fated Destiny |  | Book title format with double angle brackets; check if UI supports brackets or if standard text is preferred | task: 完成任务所需要的物品 |
| 《江湖笑料集》残页 | Jianghu Jests Page |  | Fragment of 'Jianghu Jokes Collection'; length is 21 chars | task: 完成任务所需要的物品 |
| 一封盘缠 | Travel Purse | Travel Funds | Measure word '一封' for travel money/purse | task: 完成任务所需要的物品 |
| 万灵草 | Myriad Spirit Herb | All-Spirit Herb | Herb name; verify 'Myriad Spirit' vs 'All-Spirit' | task |
| 三凶徒头颅 | Third Ruffian Head | Third Ruffian's Head | Third ruffian's head | task |
| 三叶圣食 | Three-Leaf Food | Three-Leaf Sacred Food | Three-leaf sacred food | task |
| 三潭印月 | Three Pools Moon | 3 Pools Moon | Famous scenic spot (Three Pools Mirroring the Moon); shortened for 16-char UI limit | task: 秋月落水，三潭月影 |
| 九凤镯 | Nine Phoenix Bangle |  | Nine-Phoenix bangle | task: 完成千年之恋任务所需的物品 |
| 九阳草 | Nine-Yang Herb |  | Daoist/xianxia term 'Nine Yang' | task |
| 二凶徒头颅 | Second Ruffian Head | Second Ruffian's Head | Second ruffian's head | task |
| 云南白药 | Yunnan Baiyao |  | Real-world patent medicine brand; verify inclusion in game | task: 任务物品 |
| 云锦 | Cloud Brocade |  | Yunjin (Cloud Brocade) | task |
| 五色仙石之仙 | 5-Color Stone Xian | 5-Color Xian Gem | Ambiguous Chinese wording (ends with 之仙) | task: 五色仙石之一极为重要 |
| 五香粉 | Five-Spice Powder |  | Culinary spice blend; verify 'Five-Spice Powder' | task |
| 仙灵芝 | Immortal Lingzhi |  | Immortal Ganoderma / Lingzhi | task |
| 伏魔铃 | Demon-Subduing Bell |  | Demon-subduing bell | task |
| 佛佑结缘锁 | Buddha Bond Lock |  | Buddha-blessed bonding lock | task |
| 元宵馅 | Tangyuan Filling |  | Tangyuan (sweet rice ball) filling | task: 装着元宵馅的包裹。 |
| 冰凝滴露 | Ice Dewdrop |  | Congealed ice dewdrop | task |
| 冰魄 | Ice Soul |  | Ice soul/essence | task: 完成任务所需要的物品 |
| 凶徒头颅 | Thug's Head | Ruffian's Head | Ruffian's head | task |
| 刀魔隼的长羽 | Blade Demon Falcon Plume | Blade Demon Plume | Monster name 'Blade Demon Falcon'; verify length (25 chars) | task: 完成任务所需要的物品 |
| 刘彦昌魂魄 | Liu Yanchang Soul |  | Personal name 'Liu Yanchang' (from Baolian Deng legend) | task: 完成任务所需要的物品 |
| 匿脏包裹 | Stolen-Loot Bundle | Stolen Bundle | Typo 匿脏 for 匿赃 (concealing stolen goods) | task: 盗贼藏匿赃物的包裹，上缴给杭州城的赃物处理专员可以获得奖 |
| 千年玄铁 | Millennium Iron | Millennium Dark Iron | Millennium Xuan Iron (black/dark iron) | task |
| 千年雪莲 | Millennium Lotus | Millennium Snow Lotus | Millennium snow lotus | task |
| 千里香 | Thousand-Li Scent |  | Thousand-Li Scent (osmanthus or herb) | task |
| 古棋谱 | Ancient Go Manual |  | Ancient Go (Weiqi) manual | task |
| 同心锁 | Unison Lock |  | Unison / concentric lock | task: 完成任务所需要的物品 |
| 吞云谱 | Swallow-Cloud Book | Swallow-Cloud Manual | Swallow-Cloud manual/score | task |
| 啸傲风月 | Roam Wind & Moon | Wind & Moon | Idiomatic expression / literary quest item name; difficult to translate concisely | task: 增加经验或金钱或元神 |
| 四凶徒头颅 | Four Ruffian Head | Fourth Ruffians' Head | Fourth ruffian's head | task |
| 土狼之魂 | Coyote Soul | Earth Wolf Soul | Earth wolf / jackal soul | task |
| 圣诞变身符 | Santa Disguise Talisman | Holiday Disguise Talisman | Western holiday reference ('Santa') in xianxia setting | task: 使用后变身成为圣诞老人，帮圣诞老人送礼盒给杭州城居民； |
| 地书卷辰 | Earth Scroll Chen |  | Earth Book Scroll Chen (5th Earthly Branch) | task |
| 地书卷酉 | Earth Scroll You |  | Earth Book Scroll You (10th Earthly Branch) | task |
| 外卖酒水钱 | Wine Delivery Fee | Drinks Delivery Fee | Wine/drinks delivery fee | task: 外卖酒水的银两,交回酒店小二处,天道酬勤活动的道具; |
| 外卖饭菜 | Takeout Meals |  | Modern/colloquial 'takeout meals' in game | task: 酒店外卖的饭菜,天道酬勤活动的道具; |
| 外卖饭菜钱 | Meal Delivery Fee |  | Meal delivery fee | task: 外卖饭菜的银两,交回酒店小二处,天道酬勤活动的道具; |
| 大凶徒头颅 | Ruffian Head | Great Ruffian's Head | Great/big ruffian's head | task |
| 天书卷辛 | Heaven Scroll Xin |  | Heaven Book Scroll Xin (8th Heavenly Stem) | task |
| 天香豆 | Sky Fragrant Bean |  | Sky-Fragrant Bean | task |
| 如花似月 | Flower and Moon | Flower & Moon | Idiomatic phrase describing beauty; ambiguous quest context | task: 中秋佳节，花月共赏 |
| 妖魄元魂 | Fiend Primal Soul | Demon Primal Soul | Demon/fiend primal soul | task |
| 子午虫 | Zi Wu Worm | Midnight-Noon Worm | Zi-Wu (Midnight-Noon) worm; verify pinyin vs meaning | task |
| 定风罩 | Wind-Calming Bell | Wind-Calming Shroud | Artifact name; verify 'Bell' vs 'Cover/Shroud' | task: 任务物品，右键使用可招出炎龙！ |
| 宣纸 | Xuan Paper |  | Traditional Xuan paper; verify pinyin 'Xuan Paper' | task: 写字用的宣纸 |
| 寻宝锄 | Treasure Hoe |  | Treasure-seeking hoe | task: 五一活动道具，玩家在未锄草的田地附近使用此物品就可以获得奖励； |
| 小五的信笺 | Xiao Wu's Note |  | Personal name 'Xiao Wu' in pinyin; verify if nickname is accurate | task |
| 尺素仙笺 | Silk Letter | Immortal Silk Letter | Literary allusion '尺素' (silk letter) | task: 助您追寻亘古神话的仙外奇书,右键点击，天书现字. |
| 岳无瑕头钗 | Yue Wuxia's Hairpin |  | Personal name 'Yue Wuxia' in pinyin | task: 完成任务所需要的物品 |
| 崔护的情诗 | Cui Hu's Love Poem | Cui Hu's Poem | Tang poet Cui Hu's love poem | task |
| 幻梦晨露 | Dream Dew | Dream Morning Dew | Illusion/dream morning dew | task |
| 幽冥邪魄 | Nether Evil Soul | Nether Evil Essence | Nether evil soul/essence | task |
| 广陵散曲谱 | Guangling Score | Guangling San Score | Famous guqin piece 'Guangling San' score | task |
| 影狼之魂 | Shadow Wolf Soul |  | Shadow wolf soul | task |
| 忘心菊 | Heart-Forgetting Mum |  | Heart-forgetting chrysanthemum | task: 完成任务所需要的物品 |
| 戒毒药 | Detox Pill | Detox Medicine | Detox/addiction medicine; verify context | task: 可以戒掉毒瘾的药品，禁毒活动相关物品 |
| 拾骨魂魄 | Bone-Gathering Soul |  | Bone-gathering soul | task: 完成任务所需要的物品 |
| 月色丁香 | Moonlit Lilac |  | Moonlit lilac | task |
| 木魈头颅 | Wood Sprite Head | Wood Spirit Head | Wood Xiao (mountain/wood spirit) head | task |
| 朱妮的包裹 | Zhu Ni's Bundle |  | Personal name 'Zhu Ni' in pinyin | task |
| 楚王宝箱 | King Chu's Chest |  | Historical/mythic figure 'King Chu'; verify if pinyin 'Chu Wang' is preferred | task: 完成任务所需要的物品 |
| 武陵图略 | Wuling Map Sketch | Wuling Map Plan | Wuling is a famous geographic/mythic region; verify if specific historical map is meant | task: 完成任务所需要的物品 |
| 比翼斗篷 | Twin-Wing Cloak | Paired-Wing Cloak | Allusion to '比翼鸟' (wing-to-wing birds, symbolizing lovers) | task: 完成任务所需要的物品 |
| 流星魂魄 | Meteor Soul |  | Meteor soul | task: 完成任务所需要的物品 |
| 济民粮草 | Relief Rations | People's Relief Rations | Relief rations for the people | task: 禁毒活动相关物品，包内是救济百姓的粮草，但感觉怪怪的 |
| 混沌一气符 | Chaos Qi Talisman | Primordial Chaos Talisman | Daoist/xianxia term '混沌一气' (Primordial Chaos Qi) | task |
| 火焰精魄 | Flame Essence |  | Flame essence/spirit | task |
| 火狼之魂 | Fire Wolf Soul |  | Fire wolf soul | task |
| 火狼髓 | Fire Wolf Marrow |  | Fire wolf marrow | task |
| 灵骨 | Spirit Bone |  | Spirit bone | task: 完成任务所需要的物品 |
| 炙甘草 | Roasted Licorice |  | Roasted/honey-fried licorice | task |
| 照夜玉狮子马 | Night Jade Lion |  | Famous steed name 'Zhaoye Yu Lion' (Night-Shining Jade Lion); length is 16 chars | task: 完成任务所需要的物品 |
| 特制礼花 | Special Flare | Ceremonial Flare | Special ceremonial firework/flare | task: 特制礼花，右键使用。 |
| 狐狸之魂 | Fox Soul |  | Fox soul | task |
| 猴儿酒 | Monkey Wine |  | Monkey wine (wuxia trope) | task |
| 玉逍遥 | Jade Carefree |  | Jade Carefree; Daoist/Zhuangzi allusion | task |
| 玲珑镜 | Linglong Mirror |  | Linglong (exquisite/ingenious) mirror | task |
| 田封的头颅 | Tian Feng's Skull | Tian Feng's Head | Tian Feng's head/skull; personal name 'Tian Feng' | task: 完成任务所需要的物品 |
| 癸水魔符 | Gui Water Demon Talisman | Gui Water Talisman | Heavenly Stem '癸' (Gui) in pinyin; verify if pinyin is desired for stems | task: 任务物品,右键使用可召唤魔蛟！ |
| 白狼之魂 | White Wolf Soul |  | White wolf soul | task |
| 白虎骨 | White Tiger Bone |  | White Tiger bone; mythic beast White Tiger | task: 完成任务所需要的物品 |
| 百年人蛇胆 | Century Snake Gall | Century Human-Snake Gall | Mythic creature 'Human-Snake' (人蛇) aged 100 years | task: 完成任务所需要的物品 |
| 百草鉴 | Hundred Herb Codex |  | Hundred-Herb Mirror/Codex | task |
| 相思鐲 | Xiangsi Bangle |  | Xiangsi (yearning/lovesickness) bangle; non-ASCII/traditional 鐲 | task |
| 真麝香 | True Musk | Genuine Musk | True/genuine musk | task |
| 秋风碧露 | Autumn Wind Dew | Autumn Azure Dew | Autumn wind azure/jade dew | task |
| 竹叶青的胆 | Bamboo Viper Gall |  | Snake species 'Bamboo Leaf Green' (Trimeresurus); verify 'Bamboo Viper' | task |
| 粉红色花粉 | Pink Pollen |  | Redundant '粉' (pink/powder); verify 'Pink Pollen' | task |
| 紫缨葫芦 | Purple Tassel Gourd |  | Gourd with purple tassel | task |
| 紫罗兰蕊 | Violet Stamen |  | Violet flower stamen | task |
| 紫钻镏金镯 | Purple Gilt Bangle | Gilded Bangle | Purple diamond gilded bangle; length is 22 chars | task: 完成任务所需要的物品 |
| 翠玉镯 | Cuiyu Bangle | Emerald Bangle | Cuiyu (emerald/jade) bangle; verify meaning | task: 良缘藏在山羊身上的镯子。 |
| 花生酱 | Peanut Butter |  | Peanut butter | task: 制作元宵定做的元宵用材料 |
| 茱萸 | Cornel | Evodia | Cornel / Evodia; verify consistency with 茱萸草 | task: 重阳活动所需物品。 |
| 茱萸草 | Evodia Herb |  | Evodia / Cornel herb | task |
| 莲花身 | Lotus Body |  | Lotus body | task |
| 蒙汗药 | Knockout Drug |  | Wuxia trope knockout drug (menghanyao) | task: 完成任务所需要的物品 |
| 装古董的包袱 | Antique Bundle |  | Bundle containing antiques | task |
| 订做的饭菜 | Custom Meal |  | Custom-ordered meals | task: 陆管家从火得罡处订做的饭菜。 |
| 谪仙露 | Banished Immortal Dew |  | Banished Immortal dew (Li Bai allusion) | task: 活动物品，用来参与寿星活动的必须道具 |
| 赵虎的首级 | Zhao Hu's Head |  | Personal name 'Zhao Hu'; verify pinyin | task: 完成任务所需要的物品 |
| 道德经 | Tao Te Ching | Daodejing | Classic Daoist text; 'Tao Te Ching' vs 'Daodejing' | task |
| 邪灵元魄 | Evil Soul Essence | Evil Spirit Essence | Evil spirit primal soul | task: 兑换100级必须道具，积攒齐5个后找杭州城守将消耗一定的声望及仙币兑换； |
| 金蚕蛊 | Golden Silkworm Venom | Golden Silkworm Gu | Gu poison / golden silkworm Gu | task: 完成任务所需要的物品 |
| 金蟾蜍 | Golden Toad |  | Golden toad | task |
| 金蟾衣 | Gold Toad Shed | Golden Toad Shedding | Golden toad shedding/skin | task |
| 铝粉 | Aluminum Powder |  | Modern metal 'Aluminum' in xianxia setting | task: 制作特制鞭炮礼花所需物品 |
| 闭香草 | Scent-Lock Herb |  | Herb that locks/conceals scent | task |
| 雪芙蓉 | Snow Hibiscus |  | Snow hibiscus | task: 完成任务所需要的物品 |
| 雪里烧酒 | Xuelishao Wine |  | Xuelishao wine; verify pinyin vs meaning | task |
| 飞香 | Flying Incense | Flying Fragrance | Flying incense/fragrance | task |
| 马钱草 | Nux Vomica Herb |  | Botanical name 'Strychnos nux-vomica' (Nux Vomica) | task |
| 鬼火魂魄 | Will-o'-the-Wisp Soul | Ghost Fire Soul | Will-o'-the-wisp / ghost fire soul | task: 完成任务所需要的物品 |
| 鬼魄元魂 | Ghost Soul Essence | Ghost Primal Soul | Ghost primal soul | task |
| 魃魄 | Ba Soul | Ba Demon Soul | Ba (drought demon) soul/essence | task |
| 魔魄元魂 | Demon Soul Essence | Demon Primal Essence | Demon primal soul | task |
| 鳄嘴钥 | Crocodile Key |  | Crocodile-mouth key | task |
| 鸯箭 | Yang Arrow | Yuan Arrow | Part of '鸳鸯' (mandarin duck); verify 'Yuan' vs 'Yang' pairing | task |
| 鸳箭 | Yuan Arrow | Yang Arrow | Part of '鸳鸯' (mandarin duck); verify 'Yuan' vs 'Yang' pairing | task |
| 麒麟角 | Qilin Horn |  | Mythic Qilin horn | task: 传说中麒麟的角。 |
| 麝香虎骨膏 | Musk Tiger-Bone Plaster | Musk Tiger Plaster | Traditional medicine plaster; length is 24 chars | task |
| 黑光铠 | Blacklight Armor |  | Blacklight armor | task |
| 龙蜒草 | Dragon-Ambergris Herb | Dragon Ambergris Herb | Typo in Chinese 龙蜒 (ambergris/dragon drool); verify | task |
| 龙蜕筋 | Dragon Shedding Sinew | Dragon Molt Sinew | Meaning 'Dragon Shedding Sinew'; verify if 'Shed' or 'Molt' fits better | task |
| 龟蛇酒 | Turtle-Snake Wine |  | Turtle-snake wine | task |

### task_title (9)

| zh | en | alt | reason | context |
|---|---|---|---|---|
| 三娘教子 | Third Lady's Lesson | 3rd Lady's Lesson | Culture-bound tale reference (San Niang Teaches Her Son). Contextual check recommended. | quest title |
| 五子闯天关 | Five Youths' Trial | 5 Youths' Trial | Length constraint: 'Five Youths' Trial' is 18 characters. | quest title |
| 制造师鲁南 | Artisan Lu Nan | Lu Nan Artisan | Ambiguous proper name / title length: 'Artisan Lu Nan' (14 chars). Fits, but Lu Nan is a personal name in Pinyin. | quest title |
| 意气素霓生 | White Rainbow Spirit | Noble Rainbow Spirit | Poetic idiom / cultural reference (from Li Bai's poem Xi Ke Xing). Check translation choice for natural English. | quest title |
| 捕捉草精 | Catch Grass Spirit |  | same English as 捉万年草精 | quest title |
| 无支祁 | Wuzhiqi |  | Mythological figure (Wuzhiqi, water demon king). Confirm established spelling. | quest title; quest NPC; enemy level 43; enemy |
| 有教无脚 | Teach Without Foot | Footless Teaching | Pun/Wordplay on 有教无类 (Education for all / Teach without class). Context check advised. | quest title |
| 殊途同归之飞仙 | Same Goal: Immortal | Fly Immortal | Length constraint (16 characters max for 12px UI). Original string 'Same Goal: Ascend to Immortal' is 27 chars long. | quest title |
| 殊途同归之飞魔 | Same Goal: Demon | Fly Demon | Length constraint (16 characters max for 12px UI). Original string 'Same Goal: Same Goal: Ascend to Demon' is 25 chars long. | quest title |

## 3. Changed by the consistency pass

578 entries were changed by the review model (first machine rendering -> final). Spot-check a few.

| category | zh | first | final | reason |
|---|---|---|---|---|
| core | 仙侣奇缘 | Fated Immortals | Xian Lv Qi Yuan | Game title/proper name rule requires pinyin (no tone marks) |
| core | 仙侣结 | Bond Knot | Immortal Bond Knot | Inconsistent with 仙侣 => Immortal Bond |
| core | 佩戴 | Adornment | Equip | Mistranslation; 佩戴 means to wear/equip gear |
| core | 好友 | Friends | Friend | UI labels use singular (cf. 情侣 => Lovers, 夫妻 => Spouses, 积分 => Points) |
| core | 情侣任务 | Lover Quest | Lovers Quest | Inconsistent with 情侣 => Lovers |
| core | 离线挂机 | Offline Grind | Offline Auto Battle | Inconsistent with 挂机 => Auto Battle |
| core | 精品 | Fine | Fine Quality | Distinct from 物品 => Item and 极品 => Supreme |
| map | 五行山山洞一 | Wuxing Cave 1F | Five Elements Cave 1F | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East |
| map | 五行山山洞三 | Wuxing Cave 3F | Five Elements Cave 3F | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East |
| map | 五行山山洞二 | Wuxing Cave 2F | Five Elements Cave 2F | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East |
| map | 五行山山洞五 | Wuxing Cave 5F | Five Elements Cave 5F | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East |
| map | 五行山山洞四 | Wuxing Cave 4F | Five Elements Cave 4F | Inconsistent with 五行山 => Five Elements Mountain and 五行山东 => Five Elements Mountain East |
| map | 天兑 | medium | Heaven Dui | Mistranslation ('medium') for Tian Dui trigram |
| map | 巫山 | Wushan | Mount Wu | Inconsistent Mountain feature word with Wuyi Mountain, Wudang Mountain, etc. |
| map | 花雨洞二层 | Huayu Cave 2F | Flower Rain Cave 2F | Inconsistent with 花雨洞 => Flower Rain Cave |
| task_series | 【仙河饮马】 | [Immortal River] | [Xian River Horse] | Keep brackets, translate by meaning, and avoid generic 'Immortal' for 仙 when 'Xian' fits river. |
| task_series | 【仙道降龙】 | [Dragon Subdue] | [Dragon Subduer] | Keep brackets and fix grammar to noun phrase. |
| task_series | 【天外飞仙－仙】 | [Sky Immortal - Immortal] | [Sky Flying Immortal - Immortal] | Keep brackets, translate 飞仙 by meaning, and keep ' - Immortal' suffix. |
| task_series | 【潇湘五丑－魔】 | [Five Uglies - Demon] | [Xiaoxiang Five Uglies - Demon] | Keep brackets, romanize Xiaoxiang in pinyin without tone marks, and keep ' - Demon' suffix. |
| task_series | 【纵横天下】 | [Rule the Realm] | [Roam the World] | Keep brackets and translate 天下 as World per core vocabulary. |
| task_series | 【贞光明珠】 | [True Light Pearl] | [Pure Light Pearl] | Keep brackets and translate 贞 as Pure rather than True. |
| task_series | 【跃马江湖】 | [Gallop Jianghu] | [Gallop World] | Keep brackets and translate 江湖 by meaning without pinyin. |
| task_series | 【错落江湖－仙】 | [Mixed Jianghu - Immortal] | [Scattered World - Immortal] | Keep brackets, translate 错落 and 江湖 by meaning, and keep ' - Immortal' suffix. |
| task_series | 【错落江湖－魔】 | [Mixed Jianghu - Demon] | [Scattered World - Demon] | Keep brackets, translate 错落 and 江湖 by meaning, and keep ' - Demon' suffix. |
| task_series | 【飞飞仙女－仙】 | [Fairy Feifei - Immortal] | [Feifei Fairy - Immortal] | Keep brackets, keep Feifei in pinyin without tone marks, translate 仙女 as Fairy, and keep ' - Immortal' suffix. |
| task_series | 【魔界四将－魔】 | [Four Generals - Demon] | [Demon Realm Four Generals - Demon] | Keep brackets, translate 魔界 as Demon Realm per core vocabulary, and keep ' - Demon' suffix. |
| skill | 万仞穿心 | Ten Thousand Pierces | Ten Thousand Pierce | Exceeds 16-character UI limit (21 chars) |
| skill | 三花聚点 | Triple Bloom Hit | Triple Bloom | Exceeds 16-character UI limit (17 chars) |
| skill | 三花聚点齐放 | Volley Bloom Hit | Bloom Volley | Exceeds 16-character UI limit (22 chars) |
| skill | 上善若水 | Supreme Water Flow | Supreme Water | Exceeds 16-character UI limit (19 chars) |
| skill | 上灵启娴 | Upper Spirit Qixian | Upper Spirit | Exceeds 16-character UI limit (19 chars); 启娴 is personal name |
| skill | 下灵冥芯 | Lower Spirit Mingxin | Lower Spirit | Exceeds 16-character UI limit (19 chars); 冥芯 is core/essence |
| skill | 乾坤万剑 | Qiankun Myriad Swords | Myriad Swords | Exceeds 16-character UI limit (22 chars) |
| skill | 仙风诀 | Immortal Breeze Art | Immortal Breeze | Exceeds 16-character UI limit (18 chars) |
| skill | 偷天换日 | Swap Heaven & Sun | Swap Heaven Sun | Exceeds 16-character UI limit (16 chars); avoid '&' |
| skill | 光明正气刃 | Righteous Light Blade | Righteous Blade | Exceeds 16-character UI limit (21 chars) |
| skill | 光芒冰晶 | Radiant Ice Crystal | Radiant Ice | Exceeds 16-character UI limit (19 chars) |
| skill | 冬灵霜华 | Winter Spirit Frost | Winter Frost | Exceeds 16-character UI limit (19 chars) |
| skill | 冰剑符 | Ice Sword Talisman | Ice Sword | Exceeds 16-character UI limit (19 chars) |
| skill | 冰河寒冬 | Frozen River Winter | Frozen River | Exceeds 16-character UI limit (19 chars) and duplicates winter/frozen |
| skill | 召唤电魔 | Summon Thunder Demon | Summon Demon | Exceeds 16-character UI limit (19 chars); keep Thunder Demon |
| skill | 困仙咒 | Immortal Binding Hex | Immortal Bind | Exceeds 16-character UI limit (19 chars) |
| skill | 圣合聚气 | Sacred Qi Gather | Sacred Qi | Exceeds 16-character UI limit (17 chars) |
| skill | 圣地诀 | Sacred Ground Art | Sacred Ground | Exceeds 16-character UI limit (13 chars) |
| skill | 夏灵花雨 | Summer Blossom Rain | Summer Rain | Exceeds 16-character UI limit (17 chars) |
| skill | 大衍天雷 | Great Sky Lightning | Great Lightning | Exceeds 16-character UI limit (19 chars) |
| skill | 天相宝轮 | Celestial Treasure Wheel | Celestial Wheel | Exceeds 16-character UI limit (19 chars) |
| skill | 天降怒雷 | Wrathful Sky Bolt | Wrathful Bolt | Exceeds 16-character UI limit (18 chars) |
| skill | 天默人间 | Silent Mortal Fire | Silent Mortal | Exceeds 16-character UI limit (18 chars) |
| skill | 夺魄咒 | Soul Snatch Hex | Soul Snatch | Exceeds 16-character UI limit (18 chars) |
| skill | 心雷天凑 | Heart Thunder Volley | Heart Thunder | Exceeds 16-character UI limit (20 chars) |
| skill | 怒雪狂暴 | Furious Snow Fury | Furious Snow | Exceeds 16-character UI limit (19 chars) |
| skill | 斗神附体 | Battle God | Battle God Vessel | Inconsistent with 天神附体 (Celestial Vessel) which includes Vessel |
| skill | 方星符 | Square Flame Talisman | Square Flame | Exceeds 16-character UI limit (21 chars) |
| skill | 旋镖符 | Spinning Dart Talisman | Spinning Dart | Exceeds 16-character UI limit (13 chars) |
| skill | 春灵幽梦 | Spring Spirit Dream | Spring Dream | Exceeds 16-character UI limit (19 chars) |
| skill | 月牙符 | Crescent Talisman | Crescent Seal | Exceeds 16-character UI limit (17 chars) |
| skill | 朱雀炎 | Vermilion Bird Flame | Vermilion Flame | Exceeds 16-character UI limit (21 chars) |
| skill | 梅花符 | Plum Blossom Talisman | Plum Blossom | Exceeds 16-character UI limit (21 chars) |
| skill | 梵如正术 | Brahman True Art | Brahman Art | Exceeds 16-character UI limit (17 chars) |
| skill | 灵台幻火 | Spirit Terrace Flame | Spirit Flame | Exceeds 16-character UI limit (20 chars) |
| skill | 灵合归元 | Spirit Return HP | Spirit Return | Trailing 'HP' is untranslated/extraneous and inconsistent with 灵合 series |
| skill | 灵水诀 | Spirit Water Art | Spirit Water | Exceeds 16-character UI limit (12 chars) |
| skill | 灼热之心符 | Blazing Heart Talisman | Blazing Heart | Exceeds 16-character UI limit (23 chars) |
| skill | 炼火连绵 | Endless Fire Wall | Endless Fire | Exceeds 16-character UI limit (17 chars) |
| skill | 烽火无尽 | Endless Beacon Fire | Endless Beacon | Exceeds 16-character UI limit (20 chars) |
| skill | 玄冰凝气 | Dark Ice Gather | Dark Ice Qi | Exceeds 16-character UI limit (16 chars) |
| skill | 玄雷噬血 | Blood Thunder Hex | Blood Thunder | Exceeds 16-character UI limit (17 chars) |
| skill | 电疾之悟 | Swift Thunder Insight | Swift Insight | Exceeds 16-character UI limit (22 chars) |
| skill | 疾雷断月 | Swift Thunder Sever | Swift Sever | Exceeds 16-character UI limit (18 chars) |
| skill | 百念雷动 | Hundred Thunder Stir | Hundred Thunder | Exceeds 16-character UI limit (21 chars) |
| skill | 真韵圣佛击 | Sacred Strike | Sacred Buddha Hit | Exceeds 16-character UI limit (17 chars) and misses 佛 (Buddha) |
| skill | 神火诀 | Divine Fire Art | Divine Fire | Exceeds 16-character UI limit (11 chars) |
| skill | 离魂咒 | Soul Sever Hex | Soul Sever | Exceeds 16-character UI limit (16 chars) |
| skill | 秋灵依岚 | Autumn Spirit Mist | Autumn Spirit | Exceeds 16-character UI limit (19 chars); 依岚 is personal name |
| skill | 索命一剑 | Soul Reaping Slash | Soul Reap Slash | Exceeds 16-character UI limit (18 chars) |
| skill | 紫焰符 | Purple Flame Talisman | Purple Flame | Exceeds 16-character UI limit (19 chars) |
| skill | 群体冰雪陨落 | Group Frost Mete | Group Frost | Exceeds 16-character UI limit (22 chars) |
| skill | 群体幽冥红火 | Nether Crimson Flame | Nether Red Flame | Exceeds 16-character UI limit (20 chars) |
| skill | 群体幽冥蓝火 | Nether Azure Flame | Nether Blue Flame | Exceeds 16-character UI limit (19 chars) |
| skill | 群体水凝结晶 | Water Crystal Burst | Water Crystal | Exceeds 16-character UI limit (20 chars) |
| skill | 群体玄冥鬼火 | Xuanming Ghostfire | Xuanming Ghost | Exceeds 16-character UI limit (21 chars) |
| skill | 群体落剑术 | Falling Sword Volley | Falling Sword | Exceeds 16-character UI limit (21 chars) |
| skill | 群体金光万丈内凝剑 | Radiant Sword Convergence | Radiant Sword | Exceeds 16-character UI limit (25 chars) |
| skill | 群体黑龙雷暴 | Black Dragon Tempest | Black Dragon Bolt | Exceeds 16-character UI limit (21 chars) |
| skill | 菩提渡凡 | Bodhi Ferrying | Bodhi Ferry | Exceeds 16-character UI limit (17 chars) |
| skill | 落雷术 | Bolt Strike Art | Bolt Strike | Exceeds 16-character UI limit (15 chars) |
| skill | 落魄咒 | Spirit Fall Hex | Spirit Fall | Exceeds 16-character UI limit (17 chars); 魄/魂 aligned |
| skill | 达摩咒 | Daruma Incant | Daruma Hex | Inconsistent with 咒 => Hex across other hexes |
| skill | 追魂咒 | Soul Chase Hex | Soul Chase | Exceeds 16-character UI limit (16 chars) |
| skill | 逆天刀 | Heaven Defying | Heaven Defiance | Missing noun/meaningful skill word (15 chars) |
| skill | 金针凝爆 | Gold Needle Burst | Gold Needle Blast | Exceeds 16-character UI limit (17 chars) |
| skill | 铭心之火 | Engraved Heartfire | Engraved Flame | Exceeds 16-character UI limit (20 chars) |
| skill | 闪雷之劫 | Flash Thunder Calamity | Flash Calamity | Exceeds 16-character UI limit (22 chars) |
| skill | 雪养天颜 | Frost Nourish Grace | Frost Grace | Exceeds 16-character UI limit (19 chars) |
| skill | 零度时刻 | Zero Degree Moment | Zero Moment | Exceeds 16-character UI limit (19 chars) |
| skill | 雷啸千里 | Thunder Roar Miles | Thunder Roar | Exceeds 16-character UI limit (19 chars) |
| skill | 雷憾山川 | Mountain Shaking Thunder | Mountain Thunder | Exceeds 16-character UI limit (23 chars) |
| skill | 雷盾之华 | Thunder Shield Glow | Thunder Shield | Exceeds 16-character UI limit (19 chars) |
| skill | 雷遁护域 | Thunder Escape Ward | Thunder Ward | Exceeds 16-character UI limit (19 chars) |
| skill | 雷霆万道 | Thunderclap Volley | Thunderclap | Exceeds 16-character UI limit (17 chars) |
| skill | 须弥显圣刃 | Sumeru Saint Edge | Sumeru Edge | Exceeds 16-character UI limit (19 chars) |
| skill | 风雷刃 | Wind & Thunder Blade | Wind Thunder Blade | Avoid '&' symbol in ASCII-clean skill names |
| skill | 风驰电擎 | Wind Speed Thunder | Wind Thunder | Exceeds 16-character UI limit (18 chars) |
| skill | 飞剑追魂 | Soul Chasing Sword | Soul Chase Sword | Exceeds 16-character UI limit (16 chars); matches 追魂 |
| skill | 驱神咒 | Demon Banish Hex | Demon Banish | Exceeds 16-character UI limit (19 chars) |
| skill | 鸠摩罗什刃 | Kumarajiva Edge | Kumarajiva Blade | Exceeds 16-character UI limit (17 chars); Blade matches 刃 |
| skill | 黑陨天降 | Black Meteor Fall | Black Meteor | Exceeds 16-character UI limit (17 chars) |
| pet | 兔 | Rabbit | Hare | Inconsistent with 兔子 => Hare; keep same-meaning entries consistent |
| pet | 冬之仙子 | Winter Immortal Fairy | Winter Fairy | 仙 is Immortal, not Fairy; matches 盘丝仙子 => Silk Web Fairy |
| pet | 启娴仙子 | Qixian Immortal Fairy | Qixian Fairy | 仙 is Immortal, not Fairy; matches 盘丝仙子 => Silk Web Fairy |
| pet | 幻月兔精灵 | Phantom Moon Sprite | Phantom Moon Spirit | 精灵/精 rendered as Spirit in 火蟾精; over 16 chars |
| pet | 玄武地精 | Xuanwu Earth Sprite | Xuanwu Earth Spirit | 地精 rendered as Goblin in 蓬莱地精; consistent Spirit for 精 |
| pet | 红蚂蚁 | Crimson Ant | Red Ant | Majority rendering with 红蚁 |
| pet | 红魔鳄 | Red Demon Croc | Red Demon Crocodile | 魔 is Demon in core vocab; consistent Crocodile with 绿巨鳄 |
| pet | 绿魔鳄 | Green Demon Croc | Green Demon Crocodile | 魔 is Demon in core vocab; consistent Crocodile |
| pet | 蓝沙鳄 | Blue Sand Croc | Blue Sand Crocodile | Consistent Crocodile across 鳄 series |
| pet | 蓝魔鳄 | Blue Demon Croc | Blue Demon Crocodile | 魔 is Demon in core vocab; consistent Crocodile |
| pet | 长尾兔 | Longtail Rabbit | Longtail Hare | Consistent with Hare for 兔/兔子 |
| pet | 黑蚂蚁 | Black Pismire | Black Ant | Duplicate English with 黑蚁; Pismire is obscure and inconsistent |
| mount | 云晶雀 | Cloud Crystal Bird | Cloud Crystal Finch | 雀 refers to a sparrow or finch-like bird, distinct from generic bird. |
| mount | 化神剑 | Spirit Sword | Deified Sword | 化神 is a cultivation stage (Deification/Spirit Transformation), not 灵/神 spirit. |
| npc | 万事通 | Know-It-All | Wan Shitong | Personal name in pinyin with family name first. |
| npc | 万百问 | Wan Baiwen | Wan Bai Wen | Separate two-syllable given name in pinyin. |
| npc | 东来 | Dong Lai | Donglai | Given name split with space |
| npc | 丫鬟小红 | Maid Xiaohong | Maid Xiao Hong | Consistent given-name spacing with Xiao Cui, Xiao Wei, Xiao Qing. |
| npc | 丫鬟小翠 | Maid Xiaocui | Maid Xiao Cui | Match Xiao Cui spacing. |
| npc | 丫鬟小莲 | Maid Xiaolian | Maid Xiao Lian | Separate two-syllable given name in pinyin. |
| npc | 丫鬟小薇 | Maid Xiaowei | Maid Xiao Wei | Match Xiao Wei spacing. |
| npc | 丫鬟小青 | Maid Xiaoqing | Maid Xiao Qing | Match Xiao Qing spacing. |
| npc | 丫鬟翠霞 | Maid Cuixia | Maid Cui Xia | Separate two-syllable given name in pinyin. |
| npc | 五行山使者 | Five Elements Envoy | Wuxing Mountain Envoy | Pinyin for Wuxing Mountain per rules and prompt example. |
| npc | 兰亭雪 | Lan Tingxue | Lan Ting Xue | Separate two-syllable given name in pinyin. |
| npc | 冯重阳 | Feng Chongyang | Feng Chong Yang | Separate two-syllable given name in pinyin. |
| npc | 凌源 | Ling Yuan | Lingyuan | Given name split with space |
| npc | 刑无量 | Xing Wuliang | Xing Wu Liang | Separate two-syllable given name in pinyin. |
| npc | 刘政雪 | Liu Zhengxue | Liu Zheng Xue | Separate two-syllable given name in pinyin. |
| npc | 叶冠英 | Ye Guanying | Ye Guan Ying | Separate two-syllable given name in pinyin. |
| npc | 圣诞老人 | Father Christmas | Santa Claus | Prefer Santa Claus over Father Christmas. |
| npc | 天一居士 | Tianyijushi | Tianyi Layman | 居士 is Layman in 红叶居士. |
| npc | 天兵统帅 | Heavenly Troop Commander | Heavenly Troop Cmdr | Exceeds 16 chars. |
| npc | 天命道人 | Tianming Taoist | Tianming Daoist | Match Daoist rendering for 道人. |
| npc | 太湖龙王 | Lake Tai Dragon | Lake Tai Dragon King | Includes King title |
| npc | 嫣红 | Yanhong | Yan Hong | Separate two-syllable given name in pinyin. |
| npc | 嫦娥 | Change | Chang'e | Restore apostrophe in Chang'e. |
| npc | 孙冰雪 | Sun Bingxue | Sun Bing Xue | Separate two-syllable given name in pinyin. |
| npc | 孙大贵 | Sun Dagui | Sun Da Gui | Separate two-syllable given name in pinyin. |
| npc | 守阵一族--天星 | Formation Clan - Tianxing | Array Guard - Tianxing | Inconsistent with Array Guard series |
| npc | 寿星 | Shouxing | Shouxing Star | Consistent with Star series |
| npc | 小菏 | Xiaohe | Xiao He | Separate two-syllable given name in pinyin. |
| npc | 小虎 | Xiaohu | Xiao Hu | Separate two-syllable given name in pinyin. |
| npc | 小诚 | Xiaocheng | Xiao Cheng | Separate two-syllable given name in pinyin. |
| npc | 小豆 | Xiaodou | Xiao Dou | Separate two-syllable given name in pinyin. |
| npc | 小鱼 | Xiaoyu | Xiao Yu | Separate two-syllable given name in pinyin. |
| npc | 山泉水 | Mtn Spring Water | Mountain Spring Water | Expanded abbreviation |
| npc | 崔晓莹 | Cui Xiaoying | Cui Xiao Ying | Separate two-syllable given name in pinyin. |
| npc | 张大妈 | Ma Zhang | Auntie Zhang | Match Auntie Yang / Auntie Zhao. |
| npc | 张大贵 | Zhang Dagui | Zhang Da Gui | Separate two-syllable given name in pinyin. |
| npc | 彩霞 | Caixia | Cai Xia | Separate two-syllable given name in pinyin. |
| npc | 慕容小弱 | Murong Xiao Ruo | Murong Xiaoruo | Given name split with space |
| npc | 李保正 | Baozheng Li | Li Baozheng | Family name first |
| npc | 李四齐 | Li Siqi | Li Si Qi | Separate two-syllable given name in pinyin. |
| npc | 李富贵 | Li Fugui | Li Fu Gui | Separate two-syllable given name in pinyin. |
| npc | 李碧莲 | Li Bilian | Li Bi Lian | Separate two-syllable given name in pinyin. |
| npc | 李道长 | Taoist Priest Li | Daoist Li | Standardize 道长 to Daoist. |
| npc | 杭州老妪 | Old Woman of Hangzhou | Hangzhou Old Woman | Exceeds 16 chars. |
| npc | 柳魂道人 | Taoist Liuhun | Liuhun Daoist | Put pinyin name first like other Daoists. |
| npc | 沉香 | Chenxiang | Chen Xiang | Separate two-syllable given name in pinyin. |
| npc | 火得罡 | Huo Degang | Huo De Gang | Separate two-syllable given name in pinyin. |
| npc | 灵鼠精 | Spirit Rat Fiend | Spirit Rat Spirit | Standardize 精 to Spirit instead of Fiend. |
| npc | 炼魂 | Lianhun | Lian Hun | Separate two-syllable given name in pinyin. |
| npc | 猪精 | Boar Demon | Boar Spirit | Standardize 精 to Spirit instead of Demon. |
| npc | 王母娘娘 | Queen Mother of the West | Queen Mother West | Exceeds 16 chars. |
| npc | 王道婆 | Old Taoist Wang | Old Taoist Woman Wang | 道婆 is female Taoist/witch. |
| npc | 白豆豆 | Bai Doudou | Bai Dou Dou | Separate two-syllable given name in pinyin. |
| npc | 白铁匠 | Blacksmith Bai | Tinsmith Bai | 白铁匠 is Tinsmith, not Blacksmith. |
| npc | 程富远 | Cheng Fuyuan | Cheng Fu Yuan | Separate two-syllable given name in pinyin. |
| npc | 第○○一签 | Lot No. 1 | Fortune Slip 001 | Inconsistent with Fortune Slip |
| npc | 第○○七签 | Lot No. 7 | Fortune Slip 007 | Inconsistent with Fortune Slip |
| npc | 第○○三签 | Lot No. 3 | Fortune Slip 003 | Inconsistent with Fortune Slip |
| npc | 第○○九签 | Lot No. 9 | Fortune Slip 009 | Inconsistent with Fortune Slip |
| npc | 第○○二签 | Lot No. 2 | Fortune Slip 002 | Inconsistent with Fortune Slip |
| npc | 第○○五签 | Lot No. 5 | Fortune Slip 005 | Inconsistent with Fortune Slip |
| npc | 第○○八签 | Lot No. 8 | Fortune Slip 008 | Inconsistent with Fortune Slip |
| npc | 第○○六签 | Lot No. 6 | Fortune Slip 006 | Inconsistent with Fortune Slip |
| npc | 第○○四签 | Lot No. 4 | Fortune Slip 004 | Inconsistent with Fortune Slip |
| npc | 第○一○签 | Lot No. 10 | Fortune Slip 010 | Inconsistent with Fortune Slip |
| npc | 第○一一签 | Lot No. 11 | Fortune Slip 011 | Inconsistent with Fortune Slip |
| npc | 第○一七签 | Lot No. 17 | Fortune Slip 017 | Inconsistent with Fortune Slip |
| npc | 第○一三签 | Lot No. 13 | Fortune Slip 013 | Inconsistent with Fortune Slip |
| npc | 第○一九签 | Lot No. 19 | Fortune Slip 019 | Inconsistent with Fortune Slip |
| npc | 第○一二签 | Lot No. 12 | Fortune Slip 012 | Inconsistent with Fortune Slip |
| npc | 第○一五签 | Lot No. 15 | Fortune Slip 015 | Inconsistent with Fortune Slip |
| npc | 第○一八签 | Lot No. 18 | Fortune Slip 018 | Inconsistent with Fortune Slip |
| npc | 第○一六签 | Lot No. 16 | Fortune Slip 016 | Inconsistent with Fortune Slip |
| npc | 第○一四签 | Lot No. 14 | Fortune Slip 014 | Inconsistent with Fortune Slip |
| npc | 第○七○签 | Lot No. 70 | Fortune Slip 070 | Inconsistent with Fortune Slip |
| npc | 第○七一签 | Lot No. 71 | Fortune Slip 071 | Inconsistent with Fortune Slip |
| npc | 第○六七签 | Fortune Slip 67 | Fortune Slip 067 | Padded slip number |
| npc | 第○六三签 | Fortune Slip 63 | Fortune Slip 063 | Padded slip number |
| npc | 第○六九签 | Fortune Slip 69 | Fortune Slip 069 | Padded slip number |
| npc | 第○六二签 | Fortune Slip 62 | Fortune Slip 062 | Padded slip number |
| npc | 第○六五签 | Fortune Slip 65 | Fortune Slip 065 | Padded slip number |
| npc | 第○六八签 | Fortune Slip 68 | Fortune Slip 068 | Padded slip number |
| npc | 第○六六签 | Fortune Slip 66 | Fortune Slip 066 | Padded slip number |
| npc | 第○六四签 | Fortune Slip 64 | Fortune Slip 064 | Padded slip number |
| npc | 第○四○签 | Fortune Slip 40 | Fortune Slip 040 | Padded slip number |
| npc | 第○四一签 | Fortune Slip 41 | Fortune Slip 041 | Padded slip number |
| npc | 第○四七签 | Fortune Slip 47 | Fortune Slip 047 | Padded slip number |
| npc | 第○四三签 | Fortune Slip 43 | Fortune Slip 043 | Padded slip number |
| npc | 第○四九签 | Fortune Slip 49 | Fortune Slip 049 | Padded slip number |
| npc | 第○四二签 | Fortune Slip 42 | Fortune Slip 042 | Padded slip number |
| npc | 第○四五签 | Fortune Slip 45 | Fortune Slip 045 | Padded slip number |
| npc | 第○四八签 | Fortune Slip 48 | Fortune Slip 048 | Padded slip number |
| npc | 第○四六签 | Fortune Slip 46 | Fortune Slip 046 | Padded slip number |
| npc | 第○四四签 | Fortune Slip 44 | Fortune Slip 044 | Padded slip number |
| npc | 第三八一签 | Lot No. 381 | Fortune Slip 381 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第三八三签 | Lot No. 383 | Fortune Slip 383 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第三八二签 | Lot No. 382 | Fortune Slip 382 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第三八四签 | Lot No. 384 | Fortune Slip 384 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○○签 | Lot No. 200 | Fortune Slip 200 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○一签 | Lot No. 201 | Fortune Slip 201 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○七签 | Lot No. 207 | Fortune Slip 207 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○三签 | Lot No. 203 | Fortune Slip 203 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○九签 | Lot No. 209 | Fortune Slip 209 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○二签 | Lot No. 202 | Fortune Slip 202 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○五签 | Lot No. 205 | Fortune Slip 205 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○八签 | Lot No. 208 | Fortune Slip 208 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○六签 | Lot No. 206 | Fortune Slip 206 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二○四签 | Lot No. 204 | Fortune Slip 204 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一○签 | Lot No. 210 | Fortune Slip 210 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一一签 | Lot No. 211 | Fortune Slip 211 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一七签 | Lot No. 217 | Fortune Slip 217 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一三签 | Lot No. 213 | Fortune Slip 213 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一九签 | Lot No. 219 | Fortune Slip 219 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一二签 | Lot No. 212 | Fortune Slip 212 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一五签 | Lot No. 215 | Fortune Slip 215 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一八签 | Lot No. 218 | Fortune Slip 218 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一六签 | Lot No. 216 | Fortune Slip 216 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二一四签 | Lot No. 214 | Fortune Slip 214 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七○签 | Lot No. 270 | Fortune Slip 270 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七一签 | Lot No. 271 | Fortune Slip 271 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七七签 | Lot No. 277 | Fortune Slip 277 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七三签 | Lot No. 273 | Fortune Slip 273 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七九签 | Lot No. 279 | Fortune Slip 279 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七二签 | Lot No. 272 | Fortune Slip 272 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七五签 | Lot No. 275 | Fortune Slip 275 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七八签 | Lot No. 278 | Fortune Slip 278 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七六签 | Lot No. 276 | Fortune Slip 276 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二七四签 | Lot No. 274 | Fortune Slip 274 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二三○签 | Lot No. 230 | Fortune Slip 230 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二三一签 | Lot No. 231 | Fortune Slip 231 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二三七签 | Lot No. 237 | Fortune Slip 237 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二三三签 | Lot No. 233 | Fortune Slip 233 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二三九签 | Lot No. 239 | Fortune Slip 239 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二四二签 | Lot No. 242 | Fortune Slip 242 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二四五签 | Lot No. 245 | Fortune Slip 245 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二四八签 | Lot No. 248 | Fortune Slip 248 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二四六签 | Lot No. 246 | Fortune Slip 246 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 第二四四签 | Lot No. 244 | Fortune Slip 244 | Standardize 签 to Fortune Slip instead of Lot No. |
| npc | 紫玉 | Zi Yu | Ziyu | Given name split with space |
| npc | 翠兰 | Cuilan | Cui Lan | Match two-syllable pinyin spacing. |
| npc | 翠霞 | Cuixia | Cui Xia | Separate two-syllable given name in pinyin. |
| npc | 肉铺掌柜 | Butcher Shopkeeper | Butcher Shop Keeper | Inconsistent with Butcher Shopkeeper |
| npc | 臭蛋 | Choudan | Chou Dan | Separate two-syllable given name in pinyin. |
| npc | 苏散骑 | Su Sanqi | Su San Qi | Separate two-syllable given name in pinyin. |
| npc | 莫再讲 | Mo Zaijiang | Mo Zai Jiang | Separate two-syllable given name in pinyin. |
| npc | 莫道长 | Taoist Master Mo | Daoist Mo | Standardize 道长 to Daoist. |
| npc | 菜店老板 | Veggie Shopkeeper | Veggie Shop Owner | Consistent with Shop Owner |
| npc | 虎虎 | Huhu | Hu Hu | Separate two-syllable given name in pinyin. |
| npc | 蛋蛋 | Dandan | Dan Dan | Separate two-syllable given name in pinyin. |
| npc | 贺道长 | Taoist Master He | Daoist He | Standardize 道长 to Daoist. |
| npc | 赤魔侯 | Marquis Chi Mo | Marquis Chimo | Use pinyin name Chimo or Red Demon Marquis. |
| npc | 赵大妈 | Mother Zhao | Auntie Zhao | Match Auntie Yang and prompt example. |
| npc | 辛可鉴 | Xin Kejian | Xin Ke Jian | Separate two-syllable given name in pinyin. |
| npc | 郑铁口 | Zheng Tie kou | Zheng Tie Kou | Remove space in Zheng Tie kou. |
| npc | 金玉 | Jin Yu | Jinyu | Given name split with space |
| npc | 铁匠徒弟 | Blacksmith Appren. | Blacksmith Apprentice | Truncated word |
| npc | 铁卦真人 | Perfected Tiegui | Perfected Tiegua | 卦 is Gua, not Gui. |
| npc | 银尾妖狐 | Silver-Tail Fox | Silver-Tail Fox Demon | Consistent with Fox Demon |
| npc | 阿蛮 | A-Man | A Man | ASCII only; remove hyphen. |
| npc | 陆童 | Lu Tong | Lutong | Given name split with space |
| npc | 隐士王方平 | Hermit Wang Fangp. | Hermit Wang Fangping | Truncated pinyin name |
| npc | 青狗妖 | Green Hound Demon | Green Hound Fiend | 妖 is Fiend/Demon in series. |
| npc | 马致远 | Ma Zhiyuan | Ma Zhi Yuan | Separate two-syllable given name in pinyin. |
| npc | 魅 | Mei | Mei Spirit | Standardize 魅 as Spirit rather than bare pinyin. |
| npc | 魍 | Wang | Wang Spirit | Standardize 魍 as Spirit rather than bare pinyin. |
| npc | 魑 | Chi Demon | Chi Spirit | Standardize 精/魅/魍/魑 consistently. |
| npc | 鳄鱼精 | Crocodile Demon | Crocodile Spirit | Standardize 精 to Spirit instead of Demon. |
| npc | 黄大嫂 | Auntie Huang | Sister-in-Law Huang | Match Sister-in-Law Li/Chen. |
| npc | 黑熊精 | Black Bear Demon | Black Bear Spirit | Standardize 精 to Spirit instead of Demon. |
| monster | 万年树妖 | 10k-Yr Tree Fiend | 10k-Yr Tree Demon | 妖 is Demon/Fiend, not Fiend mixed with 树精 Tree Fiend; also 10k-Yr Tree Clone. |
| monster | 万年树妖分身 | 10k-Yr Tree Clone | 10k-Yr Tree Demon Clone | 妖 = Demon; matches 10k-Yr Tree Demon. |
| monster | 万恶聚灵 | Vile Qi Gatherer | Vile Qi Spirit | 灵 is Spirit; 聚灵 is Qi gathering. |
| monster | 三叶花妖 | Trefoil Flower | Trefoil Flower Demon | 妖 rendered as Demon; missing Demon/Fiend monster suffix. |
| monster | 三色花妖 | Tricolor Flower | Tricolor Flower Demon | 妖 rendered as Demon; missing Demon/Fiend monster suffix. |
| monster | 九尾狐妖 | Nine-Tail Fox Fiend | Nine-Tail Fox Demon | 妖 is Demon, inconsistent with Nine-Tail Fox Fiend. |
| monster | 乱木 | Wildwood | Chaotic Wood | 乱 means chaotic/disorderly, not wild. |
| monster | 五毒虫王 | Five-Venom King | Five-Venom Bug King | 虫 = Bug/Worm; avoid collision with Five-Element King. |
| monster | 五行妖王 | Five-Element King | Five-Element Demon King | 五行 = Five Elements, 妖 = Demon, 王 = King. |
| monster | 偷礼物的小妖 | Gift-Stealing Imp | Gift-Stealing Demon | 小妖 is Demon, inconsistent with 护宝小妖 Treasure Guard Imp. |
| monster | 八卦极冰阵 | Bagua Deep Ice | Bagua Extreme Ice Array | 极冰 = Extreme Ice, matching Bagua Ice Array. |
| monster | 八卦烈火阵 | Bagua Blazing Array | Bagua Blazing Fire Array | 烈火 = Blazing Fire, matching Bagua Fire Array. |
| monster | 八卦疾雷阵 | Bagua Gale Array | Bagua Swift Thunder Array | 疾雷 = Swift/Gale Thunder, matching Bagua Array. |
| monster | 冥金熊 | Nether Metal Bear | Nether Gold Bear | 金 is Gold/Metal per core vocabulary. |
| monster | 千年树妖 | 1k-Yr Tree Fiend | 1k-Yr Tree Demon | 妖 is Demon, inconsistent with 10k-Yr Tree Fiend. |
| monster | 天兵十夫长 | Heavenly Troop Captain of Ten | Heavenly Troop Decurion | Ten-man commander; fits 16-char UI limit. |
| monster | 天兵千夫长 | Heavenly Troop Captain of Thousand | Heavenly Troop Millenarian | Thousand-man commander; check UI length. |
| monster | 天兵百夫长 | Heavenly Troop Captain of Hundred | Heavenly Troop Centurion | Hundred-man commander; fits 16-char UI limit. |
| monster | 天庭大将 | Heavenly Court Grand General | Heavenly Court Gen | 大将 is General, not Grand General; shortened for 16-char limit. |
| monster | 巨斧牛头怪 | Greataxe Bull Fiend | Greataxe Ox Fiend | Inconsistent with Ox-Head Demon/Guard/Warrior; use Ox Fiend. |
| monster | 巨蛙水妖 | Giant Frog Water Demon | Giant Frog Demon | 妖 rendered as Demon; 18 chars exceeds 16-char preference. |
| monster | 幽冥守将 | Nether Defender General | Nether Guard Gen | 守将 is Guard General; shortened to fit 16-char limit. |
| monster | 幽冥战将 | Nether War General | Nether War Gen | 战将 is War General; shortened to fit 16-char limit. |
| monster | 怒斩金将 | Furious Blade Gold General | Furious Blade Gen | Shortened to fit 16-char limit. |
| monster | 斑纹虎 | Striped Bengal | Striped Tiger | 虎 = Tiger; avoid collision with 斑纹猛虎 Striped Tiger. |
| monster | 无头魔甲妖 | Headless Demon Fiend | Headless Demon Armor Demon | 妖 rendered as Demon, not Fiend. |
| monster | 树精 | Tree Fiend | Tree Spirit | 精 = Spirit consistently across 精 entries. |
| monster | 沼泽癞蛤蟆 | Swamp Toad | Swamp Scabby Toad | 癞蛤蟆 is Scabby Toad per 赖蛤蟆. |
| monster | 涅火刀将 | Nirvana Blade General | Nirvana Blade Gen | Shortened to fit 16-char limit. |
| monster | 湖底蛟怪 | Lake Flood Dragon | Lake Flood Fiend | 蛟怪 has 怪 Fiend; 16 chars fits UI. |
| monster | 滇池蛟怪 | Dianchi Flood Dragon | Dianchi Flood Fiend | 蛟怪 has 怪 Fiend; 16 chars fits UI. |
| monster | 火刀将 | Fire Blade General | Fire Blade Gen | 刀将 is Blade General; shortened to fit 16-char limit. |
| monster | 火魔牛妖 | Fire Demon Ox Fiend | Fire Demon Ox Demon | 妖 rendered as Demon, not Fiend. |
| monster | 灰熊 | Gray Bear | Grey Bear | Consistent spelling. |
| monster | 灰猛熊 | Gray Fierce Bear | Grey Fierce Bear | Consistent spelling. |
| monster | 狼牙猪妖 | Wolf-Fang Boar | Wolf-Fang Boar Demon | 妖 rendered as Demon consistently. |
| monster | 玄冥妖王 | Xuanming Demon Lord | Xuanming Demon King | 妖 = Demon, 王 = King. |
| monster | 玄冰守护 | Xuanbing Guard | Xuanbing Guardian | 守护 is Guardian in 冰之守护 and 火之守护. |
| monster | 白虎煞神 | White Tiger Bane | White Tiger Bane God | 煞神 is Bane/Fiend God; keep God for clarity. |
| monster | 白骨女妖 | White Bone Hag | White Bone Demoness | 妖女 is Demoness; avoid Hag. |
| monster | 百年花妖 | Century Flower | Century Flower Demon | 妖 rendered as Demon; missing Demon suffix. |
| monster | 百眼蛇妖 | Hundred-Eye Snake | Hundred-Eye Snake Demon | 妖 rendered as Demon; missing Demon suffix. |
| monster | 真雷守护 | True Thunder Guard | True Thunder Guardian | 守护 is Guardian in 冰之守护 and 火之守护. |
| monster | 石化毒蛛王 | Petrified Spider | Petrified Venom Spider King | 毒蛛 = Venom Spider; 王 = King. |
| monster | 石皮鬼煞 | Stone-Skin Ghost | Stone-Skin Ghost Fiend | 鬼煞 has 煞 Fiend/Bane; distinct from Ghost. |
| monster | 索命白无常 | White Wuchang | Soul White Wuchang | 索命 is Soul-Reaping as in 索命无常; shortened for 16 chars. |
| monster | 羊头武士 | Ramhead Warrior | Goat-Head Warrior | Inconsistent with Goat-Head Demon and Goat-Head Guard. |
| monster | 虾将 | Shrimp General | Shrimp Gen | 将 is General; shortened to fit 16-char limit. |
| monster | 蟹将 | Crab General | Crab Gen | 将 is General; shortened to fit 16-char limit. |
| monster | 蟹魔将 | Crab Demon General | Crab Demon Gen | 魔将 is Demon General; shortened to fit 16-char limit. |
| monster | 裂刀将 | Riftblade General | Riftblade Gen | 将 is General; shortened to fit 16-char limit. |
| monster | 迷惑鬼骷 | Bewildered Skull | Bewildered Ghost Skull | Inconsistent 'Ghost Skull' rendering for 鬼骷 and 18 chars |
| monster | 邪战将 | Evil War General | Evil War Gen | 战将 is War General; shortened to fit 16-char limit. |
| monster | 金光斧将 | Gold Axe General | Gold Axe Gen | 将 is General; shortened to fit 16-char limit. |
| monster | 金甲牛头怪 | Gold Armor Ox | Gold Armor Ox Fiend | 怪 = Fiend; shortened to fit 16-char UI. |
| monster | 金身虎王 | Gold Tiger King | Gold Body Tiger King | 王 = King. |
| monster | 雷之守护 | Lightning Guard | Lightning Guardian | 守护 is Guardian in 冰之守护 and 火之守护. |
| monster | 食人妖女 | Man-Eating Ogress | Man-Eating Demoness | 妖女 is Demoness in 蜘蛛妖女; avoid 'Man-Eating' collision with 食人草. |
| monster | 骷髅战将 | Skeleton Warlord | Skeleton War Gen | 战将 is War General, distinct from 骷髅将军 Skeleton General. |
| monster | 魔将 | Demon General | Demon Gen | 魔将 is Demon General; shortened to fit 16-char limit. |
| monster | 魔幻水灵 | Illusory Demon Water Spirit | Illusion Water Spirit | 魔幻 is illusion/magic; 18 chars exceeds 16 chars. |
| monster | 魔牛将 | Demon Ox General | Demon Ox Gen | 牛将 is Ox General; shortened to fit 16-char limit. |
| monster | 魔界刀将 | Demon Realm Blade General | Demon Realm Gen | 魔界 is Demon Realm per core vocabulary; shortened to fit 16 chars. |
| monster | 魔界统领真身 | Demon Realm Commander True Form | Demon Realm Lord True Form | 魔界 = Demon Realm; 统领 = Lord/Commander. |
| monster | 鹰身女妖 | Harpy | Harpy Demoness | 妖女 is Demoness; Harpy is a distinct mythical creature. |
| monster | 黑暗龙女 | Dark Dragon Lady | Dark Dragon Maiden | 龙女 is Maiden in 洞庭龙女 and 滇池龙女. |
| monster | 黑白无常 | Black & White Guard | Black White Wuchang | 无常 is Wuchang, not Guard; ASCII only. |
| monster | 龙女 | Dragon Lady | Dragon Maiden | 龙女 is Maiden in 洞庭龙女 and 滇池龙女. |
| item | 一次飞升丹 | 1st Ascend Pill | 1st Ascension Pill | Matches '4th Ascension Pill' |
| item | 一级药包 | Lv. 1 Med Pack | Tier 1 Med Pack | Matches 'Tier 2–6 Med Pack' |
| item | 七夕充值礼包 | Qixi Top-Up Pack | Qixi Top-Up Box | Matches 'Qixi Gift Box' |
| item | 七彩珍珠 | Seven-Color Pearl | Rainbow Pearl | Style/conciseness: 'Seven-Color' is literal; 'Rainbow Pearl' is standard RPG term for 七彩. |
| item | 七彩荧光珍珠 | Seven-Color Glow Pearl | Glow Rainbow Pearl | Inconsistent prefix: harmonize 七彩 to Rainbow. |
| item | 七彩金色珍珠 | Seven-Color Gold Pearl | Gold Rainbow Pearl | Inconsistent prefix: harmonize 七彩 to Rainbow. |
| item | 七星剑 | Seven Star Sword | Seven-Star Sword | Matches 'Seven-Star Taoist Crown' |
| item | 七月清爽包 | July Refresh Pack | July Refresh Box | Matches 'July Refresh Pack' |
| item | 三次飞升丹 | 3rd Ascend Pill | 3rd Ascension Pill | Matches '4th Ascension Pill' |
| item | 三霄法裙 | Three-Xiao Skirt | Three Xiao Skirt | Pinyin name Xiao without hyphen |
| item | 二次飞升丹 | 2nd Ascend Pill | 2nd Ascension Pill | Matches '4th Ascension Pill' |
| item | 五狱引神符 | 5-Peak Boss Charm | 5-Hell Boss Charm | Mistranslation: 五狱 means Five Hells/Underworlds, not 5-Peak. |
| item | 五色珍珠 | Five-Color Pearl | 5-Color Pearl | Character count limit & consistency with 5E/5-Color abbreviations. |
| item | 五行传送卷轴 | 5E Teleport Scroll | Five Elements TP Scroll | 五行 = Five Elements (consistent across set) |
| item | 五行传送符 | Five Elements Port | 5E Port Charm | Inconsistency: Port vs Port Talisman, and 5E abbreviation across 五行 talisman set. |
| item | 五行土之符 | Earth Talisman | 5E Earth Charm | Inconsistency: 5E abbreviation. |
| item | 五行定位卷轴 | 5E Mark Scroll | Five Elements Mark Scroll | 五行 = Five Elements (consistent across set) |
| item | 五行定位符 | Five Elements Anchor Talisman | 5E Anchor Charm | Inconsistency: 5E abbreviation and Charm vs Talisman. |
| item | 五行幻石 | 5E Illusion Stone | 5E Phntm Stone | Character count limit: '5E Illusion Stone' is 17 chars (max 16). |
| item | 五行开仓卷轴 | 5E Storage Scroll | Five Elements Storage Scroll | 五行 = Five Elements (consistent across set) |
| item | 五行木之符 | Wood Talisman | 5E Wood Charm | Inconsistency: 5E abbreviation. |
| item | 五行水之符 | Water Talisman | 5E Water Charm | Inconsistency: 5E abbreviation. |
| item | 五行火之符 | Fire Talisman | 5E Fire Charm | Inconsistency: 5E abbreviation. |
| item | 五行金之符 | Metal Talisman | 5E Metal Charm | Inconsistency: 5E abbreviation. |
| item | 五行随机符 | Five Elements Talisman | 5E Random Charm | Inconsistency: 5E abbreviation and missing 'Random' in machine translation. |
| item | 五行驯化符 | Five Elements Taming Talisman | 5E Taming Charm | Inconsistency: 5E abbreviation. |
| item | 亮干肉 | Bright Jerky | Sun-Dried Meat | Mistranslation: 亮干肉 refers to air-dried/sun-dried meat, not 'Bright Jerky'. |
| item | 催命七星阵 | Seven-Star Hex Array | Seven-Star Fatal Array | 催命 = Fatal/Life-Urging |
| item | 免死金牌 | Death-Defying Plaque | Death-Exempt Plaque | Character count limit: 'Death-Defying Plaque' is 20 chars (max 16 chars for 12px UI). |
| item | 公明华衣 | Gongming Garb | Gongming Robe | Inconsistency: 华衣 rendered as Garb while standard armor set uses Robe/Armor. |
| item | 冰缕靴 | Ice-Thread Boots | Ice Strand Boots | 缕 = Strand |
| item | 净化紫龙晶 | Purify Purpurite | Purified Purple Dragon Crystal | Matches 'Purple Dragon Crystal' |
| item | 凤鸾舞风靴 | Phoenix Wind-Dance Boots | Phoenix Luan Wind-Dance Boots | 凤鸾 = Phoenix and Luan |
| item | 创世衍宏卷轴 | Creation Scroll | Creation Grand Scroll | 衍宏 = Grand/Expansive |
| item | 华光钗 | Radiant Hairpin | Huaguang Hairpin | 华光 = Huaguang |
| item | 华彩七彩珍珠 | Prismatic Pearl | Prism Rainbow Pearl | Inconsistent set prefix: 华彩 is translated as Prismatic/Lustrous/Shimmer/Moonlight/Golden/Sparkle/Dusk across pearl set. |
| item | 华彩五色珍珠 | Lustrous 5-Color Pearl | Prism 5-Color Pearl | Inconsistent set prefix for 华彩. |
| item | 华彩微光珍珠 | Shimmer Pearl | Prism Glimmer Pearl | Inconsistent set prefix for 华彩. |
| item | 华彩月光珍珠 | Moonlight Pearl | Prism Lunar Pearl | Inconsistent set prefix for 华彩 and inconsistent rendering of 月光 (Moonlight vs Lunar). |
| item | 华彩荧光珍珠 | Glow Pearl | Prism Glow Pearl | Inconsistent set prefix for 华彩. |
| item | 华彩金色珍珠 | Golden Pearl | Prism Gold Pearl | Inconsistent set prefix for 华彩. |

## 4. Low confidence (not flagged)

工作一 = Job 1, 徒弟奖励 = Apprentice Reward, 锤魔束缚 = Hammer Demon Bound, 青木 = Qing Wood, 青水龟将 = Qing Water Turtle Gen, 逆回城卷轴 = Reverse Town Scroll, 青炔火玉 = Qingyan Fire Jade

## 5. Over 16 characters (may not fit fixed UI slots)

仙侣结 = Immortal Bond Knot (18), 儒家 = Confucian Scholar (17), 新手大礼包 = Starter Gift Pack (17), 电系防御 = Lightning Defense (17), 离线挂机 = Offline Auto Battle (19), 七星洞二层 = Seven Star Cave 2F (18), 万邪岭 = Ten Thousand Evils Ridge (24), 五行山 = Five Elements Mountain (22), 五行山东 = Five Elements Mountain East (27), 五行山山洞一 = Five Elements Cave 1F (21), 五行山山洞三 = Five Elements Cave 3F (21), 五行山山洞二 = Five Elements Cave 2F (21), 五行山山洞五 = Five Elements Cave 5F (21), 五行山山洞四 = Five Elements Cave 4F (21), 五行山西 = Five Elements Mountain West (27), 仙霞岭秘道 = Xianxia Ridge Secret Path (25), 太行山洞 = Taihang Mountain Cave (21), 奇石洞 = Strange Stone Cave (18), 好的，我现在要去杭州城。 = I will go to Hangzhou City now. (31), 好的，我要去! = I am ready to go! (17), 好的，我要去衡山。 = I will go to Mount Heng. (24), 巫山秘道 = Wushan Secret Path (18), 情缘岛室内 = Romance Island Indoors (22), 是的我想开始经受考验。 = Yes, I am ready for the trial. (30), 杭州东门 = Hangzhou East Gate (18), 杭州北门 = Hangzhou North Gate (19), 杭州南门 = Hangzhou South Gate (19), 杭州西门 = Hangzhou West Gate (18), 桃花岛 = Peach Blossom Island (20), 桃花岛室内 = Peach Blossom Island Indoors (28), 桐柏山秘道 = Tongbai Mountain Secret Path (28), 桐柏山秘道二层 = Tongbai Secret Path 2F (22), 武夷山秘道 = Wuyi Mountain Secret Path (25), 武当山洞 = Wudang Mountain Cave (20), 江陵府 = Jiangling Prefecture (20), 江陵府东门 = Jiangling East Gate (19), 江陵府北门 = Jiangling North Gate (20), 江陵府南门 = Jiangling South Gate (20), 江陵府西门 = Jiangling West Gate (19), 没问题，包在我身上。 = No problem, leave it to me. (27), 洞庭湖底 = Dongting Lake Bed (17), 花雨洞二层 = Flower Rain Cave 2F (19), 苗疆竹林 = Miaojiang Bamboo Forest (23), 【七星寻宝】 = [Seven Star Hunt] (17), 【两小无猜】 = [Childhood Sweet] (17), 【仙河饮马】 = [Xian River Horse] (18), 【八仙】 = [Eight Immortals] (17), 【天外飞仙－仙】 = [Sky Flying Immortal - Immortal] (32), 【潇湘五丑－魔】 = [Xiaoxiang Five Uglies - Demon] (31), 【贞光明珠】 = [Pure Light Pearl] (18), 【错落江湖－仙】 = [Scattered World - Immortal] (28), 【错落江湖－魔】 = [Scattered World - Demon] (25), 【飞飞仙女－仙】 = [Feifei Fairy - Immortal] (25), 【鬼海魔劫】 = [Ghost Sea Calamity] (20), 【魔界四将－魔】 = [Demon Realm Four Generals - Demon] (35), 一念穿云 = Cloud Piercing Thought (22), 万仞穿心 = Ten Thousand Pierce (19), 万佛归宗 = Ten Thousand Buddhas (20), 三昧真火 = Samadhi True Fire (17), 内观百念 = Inner Sight Surge (17), 千剑万仞 = Thousand Sword Wall (19), 召唤石俑 = Summon Stone Golem (18), 心斋百念 = Fasting Mind Surge (18), 斗神附体 = Battle God Vessel (17), 明心一念 = Clear Mind Strike (17), 玄武刺 = Black Tortoise Spike (20), 真韵圣佛击 = Sacred Buddha Hit (17), 群体光灵蛇 = Group Light Snake (17), 群体双龙戏珠 = Group Twin Dragon (17), 群体幽冥蓝火 = Nether Blue Flame (17), 群体黑龙雷暴 = Black Dragon Bolt (17), 金光万丈内凝剑 = Golden Light Blade (18), 金针凝爆 = Gold Needle Blast (17), 风雷刃 = Wind Thunder Blade (18), 黑龙雷暴 = Black Dragon Bolt (17), 万毒蝎王 = Myriad Venom Scorpion King (26), 仙灵兽 = Immortal Spirit Beast (21), 优质火鸡肉 = Quality Turkey Meat (19), 冥海龙女 = Nether Sea Dragon Maiden (24), 冬之幻灵 = Winter Phantom Spirit (21), 华南虎 = South China Tiger (17), 双尾浣熊 = Twin-Tail Raccoon (17), 启娴幻灵 = Qixian Phantom Spirit (21), 噬炎鸟 = Flame-Devouring Bird (20), 多目狼蛛 = Many-Eyed Wolf Spider (21), 小飞鱼 = Little Flying Fish (18), 山鸡 = Mountain Pheasant (17), 幻月兔 = Phantom Moon Rabbit (19), 幻月兔精灵 = Phantom Moon Spirit (19), 张大婶的鸡 = Aunt Zhang's Chicken (20), 扬子鳄 = Yangtze Alligator (17), 极品红斗篷 = Supreme Red Cloak (17), 水蓝妖蛛 = Azure Demon Spider (18), 炙岩魔 = Blazing Rock Demon (18), 玄武地精 = Xuanwu Earth Spirit (19), 现形的野猪 = Revealed Wild Boar (18), 疾步龙 = Swiftstride Drake (17), 稚火龙 = Fledgling Fire Dragon (21), 红魔鳄 = Red Demon Crocodile (19), 绿魔鳄 = Green Demon Crocodile (21), 腐骨恶灵 = Rotting Bone Evil Spirit (24), 花蝴蝶 = Flowery Butterfly (17), 蓝沙鳄 = Blue Sand Crocodile (19), 蓝灵兽 = Blue Spirit Beast (17), 蓝魔鳄 = Blue Demon Crocodile (20), 赤蜈蚣 = Crimson Centipede (17), 金甲魔蛛 = Gold Demon Spider (17), 金钱豹 = Gold Spot Leopard (17), 骷髅战魂 = Skeleton Battle Soul (20), 黄河象 = Yellow River Elephant (21), 齐天大圣 = Great Sage, Heaven's Equal (26), 七彩玉莲 = Seven-Color Jade Lotus (22), 九天玄凰 = Nine Heavens Phoenix (20), 云晶雀 = Cloud Crystal Finch (19), 天灵焰 = Heavenly Spirit Flame (21), 一号天官 = Celestial Officer 1 (19), 一级灵石 = Tier 1 Spirit Ore (17), 七级灵石 = Tier 7 Spirit Ore (17), 万年草精 = Millennia Grass Spirit (22), 三号天官 = Celestial Officer 3 (19), 三生石 = Three Lives Stone (17), 三级灵石 = Tier 3 Spirit Ore (17), 主角死亡 = Protagonist Death (17), 二号天官 = Celestial Officer 2 (19), 二级灵石 = Tier 2 Spirit Ore (17), 五号天官 = Celestial Officer 5 (19), 五损魔君 = Five-Loss Demon Lord (20), 五级灵石 = Tier 5 Spirit Ore (17), 五行山使者 = Wuxing Mountain Envoy (21), 五行灵矿 = 5-Elem Spirit Ore (17), 仙霞岭农田 = Xianxia Ridge Farmland (22), 元宵商人 = Tangyuan Merchant (17), 六号天官 = Celestial Officer 6 (19), 六级灵石 = Tier 6 Spirit Ore (17), 刑部尚书 = Minister of Justice (19), 删除主线序言 = Del Main Prologue (17), 厉妄魔君 = Demon Lord Liwang (17), 发货商人 = Shipping Merchant (17), 古岩精的宝箱 = Ancient Rock Spirit Chest (25), 周年庆典使者 = Anniversary Envoy (17), 四号天官 = Celestial Officer 4 (19), 四级灵石 = Tier 4 Spirit Ore (17), 土地神符 = Earth God Talisman (18), 城门守卫长 = Gate Guard Captain (18), 大盗无影 = Grand Bandit Wuying (19), 天兵统帅 = Heavenly Troop Cmdr (19), 天兵统领 = Celestial Commander (19), 天台山农田 = Tiantai Mountain Farmland (25), 天台山马夫 = Tiantai Mountain Groom (22), 天目山农田 = Tianmu Mountain Farmland (24), 天目山马夫 = Tianmu Mountain Groom (21), 太上道君 = Supreme Taoist Lord (19), 太湖边界石 = Lake Tai Border Stone (21), 太湖龙王 = Lake Tai Dragon King (20), 头饰店老板 = Headgear Shopkeeper (19), 孙氏祖坟 = Sun Ancestral Tomb (18), 守阵一族--万象 = Formation Clan - Wanxiang (25), 守阵一族--地星 = Array Guard - Earth Star (24), 守阵一族--天星 = Array Guard - Tianxing (22), 守阵一族--宝星 = Array Guard - Baoxing (21), 守阵一族--罗刹 = Formation Clan - Luosha (23), 小学徒 = Little Apprentice (17), 小强母 = Xiaoqiang's Mother (18), 山泉水 = Mountain Spring Water (21), 常娥道姑 = Taoist Nun Chang'e (18), 帽子商人 = Headgear Merchant (17), 府衙执事 = Prefecture Steward (18), 开服奖励使者 = Launch Gift Envoy (17), 张遗家人 = Zhang Yi's Family (17), 徐氏祖坟 = Xu Ancestral Tomb (17), 徒弟奖励 = Apprentice Reward (17), 忘情仙子 = Forget-Love Fairy (17), 慧海禅师 = Zen Master Huihai (17), 慧缘禅师 = Zen Master Huiyuan (18), 护寺武僧 = Temple Martial Monk (19), 旅行商人 = Traveling Merchant (18), 无赖张四 = Scoundrel Zhang Si (18), 木材店伙计 = Lumber Shop Clerk (17), 机关摇杆-东 = East Mechanism Lever (20), 机关摇杆-西 = West Mechanism Lever (20), 杂货铺掌柜 = General Shopkeeper (18), 杨二爷 = Second Master Yang (18), 杨氏祖坟 = Yang Ancestral Tomb (19), 杭州城守卫 = Hangzhou City Guard (19), 杭州守将 = Hangzhou Commander (18), 杭州老妪 = Hangzhou Old Woman (18), 柳氏祖坟 = Liu Ancestral Tomb (18), 校场守卫 = Drill Ground Guard (18), 梦影石 = Dreamshadow Stone (17), 棺材铺老板 = Coffin Shop Owner (17), 武器铺老板 = Weapon Shop Owner (17), 武夷山边界石 = Wuyi Border Stone (17), 毒瘟魔蛟 = Venom Plague Jiao (17), 沈公子 = Young Master Shen (17), 洞庭船夫 = Dongting Ferryman (17), 混元大仙 = Grand Immortal Hunyuan (22), 灵鼠精 = Spirit Rat Spirit (17), 王怪医 = Eccentric Healer Wang (21), 王母娘娘 = Queen Mother West (17), 王道婆 = Old Taoist Woman Wang (21), 瓷器商人 = Porcelain Merchant (18), 生活技能商人 = Life Skill Merchant (19), 白发老人 = White-Haired Elder (18), 百花仙子 = Hundred Flowers Fairy (21), 百药仙 = Hundred-Herb Immortal (21), 相面道士 = Face-Reader Taoist (18), 祈缘仙子 = Fate Prayer Fairy (17), 禁毒官 = Poison Ban Officer (18), 符纸商人 = Talisman Merchant (17), 第三者纠 不放。 = Third Party Clings (18), 纳凉老者 = Cool-Breeze Elder (17), 缚魂塔 = Soul-Binding Tower (18), 羊皮卷拓本内容 = Sheepskin Rubbing (17), 肉铺掌柜 = Butcher Shop Keeper (19), 肉铺老板 = Butcher Shop Owner (18), 花炮商 = Firework Merchant (17), 茶摊伙计 = Tea Stall Attendant (19), 荒废的农田 = Abandoned Farmland (18), 菜店老板 = Veggie Shop Owner (17), 薛神医 = Divine Doctor Xue (17), 藏珍阁 = Treasure Pavilion (17), 藏经阁执事 = Scripture Steward (17), 血灵食 = Blood Spirit Food (17), 行货商 = Traveling Peddler (17), 衡山船夫 = Mount Heng Boatman (18), 西山老妖 = West Mountain Fiend (19), 许真君 = Perfected Lord Xu (17), 象魔的宝箱 = Elephant Demon Chest (20), 货郎 = Traveling Peddler (17), 转职丹效果 = Class Pill Effect (17), 迷宫铜宝箱 = Maze Copper Chest (17), 迷宫银宝箱 = Maze Silver Chest (17), 送货伙计 = Delivery Attendant (18), 通灵传送符 = Spirit Warp Talisman (20), 通灵召唤符 = Spirit Summon Talisman (22), 通灵恢复丹 = Spirit Restore Pill (19), 金黎天君 = Celestial Lord Jinli (20), 钥匙孔--地兑 = Keyhole - Earth Dui (19), 钥匙孔--地巽 = Keyhole - Earth Xun (19), 钥匙孔--地离 = Keyhole - Earth Li (18), 钥匙孔--天乾 = Keyhole - Heaven Qian (21), 钥匙孔--天艮 = Keyhole - Heaven Gen (20), 钥匙孔--天震 = Keyhole - Heaven Zhen (21), 铁匠徒弟 = Blacksmith Apprentice (21), 铁匠杜衡 = Blacksmith Du Heng (18), 铁铺掌柜 = Smithy Shopkeeper (17), 银尾妖狐 = Silver-Tail Fox Demon (21), 镜花缘的奖励 = Jinghuayuan Reward (18), 陈大嫂 = Sister-in-Law Chen (18), 降龙木 = Dragon-Subduing Wood (20), 隐士王方平 = Hermit Wang Fangping (20), 青狗妖 = Green Hound Fiend (17), 鞭炮摊贩 = Firecracker Peddler (19), 饰品店老板 = Accessory Shop Owner (20), 高氏祖坟 = Gao Ancestral Tomb (18), 魔刀将 = Demon Blade General (19), 魔界妇人 = Demon Realm Woman (17), 魔界统领 = Demon Realm Commander (21), 黄大嫂 = Sister-in-Law Huang (19), 黑熊精 = Black Bear Spirit (17), 龙凤两仪 = Dragon-Phoenix Dual (19), 七彩锦鸡 = Prismatic Pheasant (18), 万年树妖 = 10k-Yr Tree Demon (17), 万年树妖分身 = 10k-Yr Tree Demon Clone (23), 三叶花妖 = Trefoil Flower Demon (20), 三色花妖 = Tricolor Flower Demon (21), 九凤守将 = Nine-Phoenix Guard (18), 九尾冥狐 = Nine-Tail Nether Fox (20), 九尾狐妖 = Nine-Tail Fox Demon (19), 九尾狐王 = Nine-Tail Fox King (18), 九尾狐祖 = Nine-Tail Patriarch (19), 九幽魔君 = Nether Demon Lord (17), 五毒虫王 = Five-Venom Bug King (19), 五行妖王 = Five-Element Demon King (23), 倭寇刀卫 = Wokou Blade Guard (17), 倭寇小队长 = Wokou Squad Leader (18), 偷礼物的小妖 = Gift-Stealing Demon (19), 八卦极冰阵 = Bagua Extreme Ice Array (23), 八卦烈火阵 = Bagua Blazing Fire Array (24), 八卦疾雷阵 = Bagua Swift Thunder Array (25), 八卦雷阵 = Bagua Thunder Array (19), 六角魔牛 = Six-Horn Demon Ox (17), 凶狼怪 = Fierce Wolf Fiend (17), 凶鬼屠魔 = Fierce Demon Slayer (19), 刀魔隼 = Blade Demon Falcon (18), 剪刀羊精 = Shear Goat Spirit (17), 千年古藤 = 1k-Yr Ancient Vine (18), 千年龙蜕 = 1k-Yr Dragon Molt (17), 华府家丁 = Hua Manor Retainer (18), 双斧猪妖 = Twin-Axe Boar Demon (19), 双斧魔将 = Twin-Axe Demon General (22), 双锤牛头怪 = Twin-Hammer Ox Fiend (20), 变异竹蛇王 = Mutated Bamboo Snake King (25), 古木精 = Ancient Wood Spirit (19), 吸血蝠王 = Bloodsucking Bat King (21), 啖炎魔 = Flame-Devouring Demon (21), 嗜血蝎子王 = Bloodthirsty Scorpion King (26), 噬灵魔魂 = Soul-Devouring Demon Soul (25), 噬魂魔 = Soul-Devouring Demon (20), 地府牛头妖 = Underworld Ox Demon (19), 地府青羊魔 = Underworld Blue Goat Demon (26), 大力狼魔 = Mighty Wolf Demon (17), 大力羊魔 = Mighty Goat Demon (17), 大力象魔 = Mighty Elephant Demon (21), 天兵十夫长 = Heavenly Troop Decurion (23), 天兵千夫长 = Heavenly Troop Millenarian (26), 天兵百夫长 = Heavenly Troop Centurion (24), 天兵统帅真身 = Heavenly Troop Commander True Form (34), 天宫刀兵 = Celestial Palace Blade Soldier (30), 天帅侍卫 = Heavenly Marshal Guard (22), 天庭大将 = Heavenly Court Gen (18), 天庭追兵 = Heavenly Court Pursuer (22), 媚影狐妖 = Bewitching Shadow Fox Demon (27), 媚狐妖 = Bewitching Fox Demon (20), 守月毒蟾蜍 = Moon-Guarding Venom Toad (24), 守月火蟾精 = Moon-Guarding Fire Toad Spirit (30), 守月绿毒蛙 = Moon-Guarding Green Venom Frog (30), 守月蓝毒蛙 = Moon-Guarding Blue Venom Frog (29), 寒冰尸魔 = Frost Corpse Demon (18), 尸刀鬼 = Corpse-Blade Ghost (18), 尸刀鬼魅 = Corpse-Blade Wraith (19), 巡湖虾兵 = Lake-Patrolling Shrimp Soldier (30), 巨斧恶鬼头领 = Greataxe Ghost Chief (20), 巨斧熊妖 = Greataxe Bear Demon (19), 巨斧熊魔 = Greataxe Bear Fiend (19), 巨斧牛头怪 = Greataxe Ox Fiend (17), 巨斧牛魔 = Greataxe Bull Demon (19), 巨灵山怪 = Goliath Mountain Fiend (22), 巨灵花蝴蝶 = Goliath Flowery Butterfly (25), 巨灵血蝴蝶 = Goliath Blood Butterfly (23), 巨爪熊怪 = Giant Claw Bear Fiend (21), 巨狰魔 = Giant Zheng Demon (17), 巫毒象魔 = Voodoo Elephant Demon (21), 幂海幻女 = Mihai Illusion Maiden (21), 幻魔武士 = Phantom Demon Warrior (21), 幽冥光虎 = Nether Light Tiger (18), 幽冥厉鬼 = Nether Vengeful Ghost (21), 幽冥火蟾精 = Nether Fire Toad Spirit (23), 幽冥狂牛 = Nether Frenzied Ox (18), 幽冥界之鬼 = Nether Realm Ghost (18), 幽冥血王 = Nether Blood King (17), 幽冥象魔 = Nether Elephant Demon (21), 幽冥赤影 = Nether Crimson Shadow (21), 幽冥鬼众 = Nether Ghost Throng (19), 幽冥鬼王 = Nether Ghost King (17), 幽冥鬼王的分身 = Nether Ghost King Clone (23), 幽冥鹰王 = Nether Eagle King (17), 异域修罗分身 = Foreign Asura Clone (19), 异域鹰王 = Foreign Eagle King (18), 弯刀象魔 = Scimitar Elephant Demon (23), 影狼妖 = Shadow Wolf Demon (17), 怒斩金将 = Furious Blade Gen (17), 慧清的魔宠 = Huiqing's Demon Pet (19), 战魔元帅 = War Demon Marshal (17), 战魔先锋 = War Demon Vanguard (18), 战魔士兵 = War Demon Soldier (17), 战魔将军 = War Demon General (17), 护宝小妖 = Treasure Guard Imp (18), 护山熊精 = Mountain Guard Bear Spirit (26), 拾骨骷髅 = Bone Gatherer Skeleton (22), 控灵巫师 = Soul Control Warlock (20), 摄魂魔 = Soul Seizing Demon (18), 收魂鸟 = Soul Reaping Bird (17), 无名水魔 = Nameless Water Demon (20), 无头刑天 = Headless Xingtian (17), 无头战甲魔 = Headless Armor Demon (20), 无头战魔 = Headless War Demon (18), 无头鬼煞 = Headless Ghost Fiend (20), 无头魔甲妖 = Headless Demon Armor Demon (26), 暗纹烈豹 = Dark Flame Leopard (18), 暗翼蝠王 = Dark Wing Bat King (18), 暗魔巨石怪 = Dark Giant Rock Fiend (21), 枯木怪 = Withered Wood Fiend (19), 枯木花妖 = Withered Wood Demon (19), 枯藤妖王 = Withered Vine Demon King (24), 桃树精 = Peach Tree Spirit (17), 毒刺兰 = Poison Thorn Orchid (19), 毒斧猪妖 = Poison Axe Boar Demon (21), 毒根妖 = Poison Root Demon (17), 毒根怪 = Poison Root Fiend (17), 毒火蝎精 = Venom Fire Scorpion Spirit (26), 毒蝎精 = Venom Scorpion Spirit (21), 水魔蝎 = Water Demon Scorpion (20), 沼泽毒蛙 = Swamp Poison Frog (17), 沼泽癞蛤蟆 = Swamp Scabby Toad (17), 沼泽绿蛇 = Swamp Green Snake (17), 沼泽花蜘蛛 = Swamp Flower Spider (19), 沼泽蓝蛛 = Swamp Blue Spider (17), 沼泽蜘蛛王 = Swamp Spider King (17), 沼泽蟒蛇王 = Swamp Python King (17), 洞庭龙女 = Dongting Dragon Maiden (22), 海幻女 = Sea Phantom Maiden (18), 涅火刀将 = Nirvana Blade Gen (17), 滇池守护神 = Dianchi Guardian God (20), 滇池虾兵 = Dianchi Shrimp Soldier (22), 滇池蛟怪 = Dianchi Flood Fiend (19), 滇池龙女 = Dianchi Dragon Maiden (21), 滇池龟甲武士 = Dianchi Turtle Warrior (22), 激怒的年兽 = Enraged Nian Beast (18), 火融兽 = Fire Fusion Beast (17), 火魔牛妖 = Fire Demon Ox Demon (19), 火龙蛟 = Fire Dragon Flood (17), 炙炎虎王 = Blazing Tiger King (18), 炼狱九尾 = Purgatory Nine-Tail (19), 炼狱魔神 = Purgatory Demon God (19), 烈火守护 = Blazing Fire Guard (18), 烈焰猪怪 = Blazing Boar Fiend (18), 烈金刀隼 = Fierce Metal Falcon (19), 烈金狐王 = Fierce Metal Fox King (21), 烈鬼巨象 = Fierce Ghost Elephant (21), 狂暴的山鸡 = Frenzied Mountain Pheasant (26), 狂暴的野兔 = Frenzied Wild Hare (18), 狐妖小九 = Fox Demon Xiao Jiu (18), 狩猎毒蜂王 = Hunting Venom Bee Queen (23), 独木怪人 = Single-Tree Fiend (17), 独角妖鳄 = Horned Demon Croc (17), 狼牙猪妖 = Wolf-Fang Boar Demon (20), 玄冥妖王 = Xuanming Demon King (19), 玄冰守护 = Xuanbing Guardian (17), 白木蝠王 = Whitewood Bat King (18), 白虎煞神 = White Tiger Bane God (20), 白骨女妖 = White Bone Demoness (19), 百年人蛇 = Century Snake-Man (17), 百年花妖 = Century Flower Demon (20), 百眼蛇妖 = Hundred-Eye Snake Demon (23), 真雷守护 = True Thunder Guardian (21), 石化毒蛛王 = Petrified Venom Spider King (27), 石皮鬼煞 = Stone-Skin Ghost Fiend (22), 碧玉螳螂王 = Jasper Mantis King (18), 索命无常 = Soul-Reaping Wuchang (20), 索命白无常 = Soul White Wuchang (18), 羊头武士 = Goat-Head Warrior (17), 花蜈蚣王 = Flower Centipede King (21), 荆刺猪王 = Bramble Boar King (17), 蓬蒙魔身 = Peng Meng Demon Form (20), 蝠翼鬼王 = Bat-Wing Ghost King (19), 血刀猪妖 = Bloodblade Boar Demon (21), 血刀魔卫 = Bloodblade Demon Guard (22), 血斧战神 = Blood-Axe War God (17), 血狼魔王 = Bloodwolf Demon King (20), 血眼豹王 = Blood-Eyed Leopard King (23), 血祭葵 = Blood Sacrifice Sunflower (25), 血腥冥鬼 = Bloody Nether Ghost (19), 血魔象 = Blood Demon Elephant (20), 衡山匪王 = Mount Heng Bandit King (22), 裂木牛魔 = Riftwood Ox Demon (17), 诅咒火蟾精 = Cursed Fire Toad Spirit (23), 象魔巫师 = Elephant Demon Warlock (22), 财宝守护兽 = Treasure Guardian Beast (23), 贲牛怪 = Charging Ox Fiend (17), 赤发鬼王 = Red-Haired Ghost King (21), 赤影狼魔 = Crimson Shadow Wolf Demon (25), 赤血蝶 = Crimson Blood Butterfly (23), 赤角仙 = Crimson-Horned Immortal (23), 赤角仙分身 = Crimson-Horned Immortal Clone (29), 远古神兽 = Ancient Divine Beast (20), 迷惑鬼骷 = Bewildered Ghost Skull (22), 邪灵猪仙 = Evil Pig Immortal (17), 邪眼山神 = Evil-Eye Hill God (17), 金斧牛怪 = Gold Axe Ox Fiend (17), 金甲牛头怪 = Gold Armor Ox Fiend (19), 金甲牛神 = Gold Armor Ox God (17), 金甲狂魔 = Gold Berserk Demon (18), 金线蛙王 = Gold Line Frog King (19), 金线蜈蚣 = Gold Thread Centipede (21), 金身虎王 = Gold Body Tiger King (20), 金锤盗贼 = Gold Hammer Bandit (18), 铁翼寒鹰 = Iron-Wing Frost Hawk (20), 银甲牛神 = Silver Armor Ox God (19), 银翼鹰王 = Silver Wing Hawk King (21), 银铠牛神 = Silver Mail Ox God (18), 锤木巨人 = Hammer Wood Giant (17), 锤象魔 = Hammer Elephant Demon (21), 锤魔束缚 = Hammer Demon Bound (18), 镇灵花妖 = Guard Flower Demon (18), 雷之守护 = Lightning Guardian (18), 青木蝠王 = Qing Wood Bat King (18), 青水龟将 = Qing Water Turtle Gen (21), 青面羊魔 = Qing-Face Goat Demon (20), 青须寒鬼 = Qing-Beard Frost Ghost (22), 食人妖女 = Man-Eating Demoness (19), 食人花 = Man-Eating Flower (17), 食人鳄 = Man-Eating Crocodile (20), 食土兽 = Earth-Eating Beast (18), 鬼兵头目 = Ghost Soldier Chief (19), 鬼兵精锐 = Elite Ghost Soldier (19), 鬼火骷髅 = Ghostfire Skeleton (18), 鬼王刀兵 = Ghost King Blade Soldier (24), 鬼王戬兵 = Ghost King Halberd Soldier (26), 鬼王近卫头目 = Ghost King Guard Chief (22), 鬼王近卫精锐 = Elite Ghost King Guard (22), 鬼王锤兵 = Ghost King Hammer Soldier (25), 魔土怪 = Demon Earth Fiend (17), 魔域刀骷髅 = Demon Domain Blade Skeleton (27), 魔域厉鬼 = Demon Domain Fierce Ghost (25), 魔域幽魂 = Demon Domain Wraith (19), 魔域火骷髅 = Demon Domain Fire Skeleton (26), 魔域骨魔 = Demon Domain Bone Demon (23), 魔域骷髅 = Demon Domain Skeleton (21), 魔域鬼王 = Demon Domain Ghost King (23), 魔帅侍卫 = Demon Marshal Guard (19), 魔幻水灵 = Illusion Water Spirit (21), 魔水怪 = Demon Water Fiend (17), 魔水灵 = Demon Water Spirit (18), 魔界守门犬 = Demon Realm Gate Hound (22), 魔界统领真身 = Demon Realm Lord True Form (26), 魔石怪 = Demon Stone Fiend (17), 魔种慧清 = Demon-Seed Huiqing (18), 魔蛟 = Demon Flood Dragon (18), 魔蝶仙子 = Demon Butterfly Fairy (21), 魔锤羊护卫 = Demon Hammer Ram Guard (22), 魔龙蜕 = Demon Dragon Shed (17), 鹰爪翼人 = Talon Winged Human (18), 黄风怪 = Yellow Wind Fiend (17), 黑暗龙女 = Dark Dragon Maiden (18), 黑猪将军 = Black Boar General (18), 黑白无常 = Black White Wuchang (19), 70级坐骑升级符 = Lv. 70 Mount Upgrade Talisman (29), 一次飞升丹 = 1st Ascension Pill (18), 一级材料箱钥匙 = Tier 1 Mat Chest Key (20), 七宝卷轴 = Seven Treasure Scroll (21), 七宝神仙图 = Seven Treasure Immortal Painting (32), 七宝靴 = Seven Treasure Boots (20), 七彩石 = Seven-Color Stone (17), 七彩荧光珍珠 = Glow Rainbow Pearl (18), 七彩金丹 = Seven-Color Gold Pill (21), 七彩金色珍珠 = Gold Rainbow Pearl (18), 七星符 = Seven Star Talisman (19), 七星道冠 = Seven-Star Taoist Crown (23), 七星阵 = Seven-Star Formation (20), 万绫之甲 = Myriad-Silk Armor (17), 三世轮回丹 = Three-Life Samsara Pill (23), 三次飞升丹 = 3rd Ascension Pill (18), 三次飞升礼包 = 3rd Ascension Pack (18), 三界水 = Three Realms Water (18), 三级材料箱钥匙 = Tier 3 Mat Chest Key (20), 三藏洗髓经 = Sanzang Marrow Sutra (20), 丝缕巾 = Silk Thread Scarf (17), 乘风追月靴 = Wind-Chasing Moon Boots (23), 九天神蛟杖 = Nine Heaven Flood Dragon Staff (30), 九转金丹 = Nine-Turn Golden Pill (21), 九阴勾魂剑 = Nine Yin Soul Sword (19), 九龙碧玉甲 = Nine-Dragon Armor (17), 二次飞升丹 = 2nd Ascension Pill (18), 二级材料箱钥匙 = Tier 2 Mat Chest Key (20), 五宝丹 = Five-Treasure Pill (18), 五狱引神符 = 5-Hell Boss Charm (17), 五级材料箱钥匙 = Tier 5 Mat Chest Key (20), 五色仙石丹 = Five-Color Immortal Stone Pill (30), 五色神靴 = Five-Color Divine Boots (23), 五色项链 = Five-Color Necklace (19), 五行传送卷轴 = Five Elements TP Scroll (23), 五行卷轴 = Five Elements Scroll (20), 五行定位卷轴 = Five Elements Mark Scroll (25), 五行开仓卷轴 = Five Elements Storage Scroll (28), 五行诀 = Five Elements Scroll (20), 人物变身符 = Person Morph Talisman (21), 仙云护腕 = Immortal Cloud Bracer (21), 仙侣定情戒 = Bond Devotion Ring (18), 仙凰魔舞刃 = Phoenix Demon Blade (19), 仙履靴 = Immortal Slipper Boots (22), 仙缘酒 = Immortal Bond Wine (18), 仙豹皮 = Immortal Leopard Hide (21), 仙豹筋 = Immortal Leopard Sinew (22), 伏魔靴 = Demon-Subduing Boots (20), 佛光戒指 = Buddha Light Ring (17), 佛光手镯 = Buddha Light Bangle (19), 佳偶天成 = Heaven-Made Match (17), 催命七星阵 = Seven-Star Fatal Array (22), 元宵贺礼 = Lantern Gift Pack (17), 元神丹 = Primal Spirit Pill (18), 元神果 = Primal Spirit Fruit (19), 免死金牌 = Death-Exempt Plaque (19), 八仙靴 = Eight Immortals Boots (21), 八宝汤圆 = Eight-Treasure Tangyuan (23), 公聊令牌 = Public Chat Token (17), 六级材料箱钥匙 = Tier 6 Mat Chest Key (20), 兰之柬 = Orchid Invitation (17), 兽魂护腕 = Beast Soul Bracer (17), 冰莲钗 = Ice Lotus Hairpin (17), 冰魄补心丹 = Ice Soul Heart Pill (19), 净化紫龙晶 = Purified Purple Dragon Crystal (30), 凌波神冠 = Lingbo Sacred Crown (19), 凌霄圣冠 = Lingxiao Saint Crown (20), 凌霄醉太白 = Lingxiao Drunken Li Bai (23), 凝情丹 = Focus Affec. Pill (17), 凝水石 = Condense Water Stone (20), 凤武圣甲 = Phoenix War Armor (17), 凤眼笄 = Phoenix Eye Bodkin (18), 凤羽钗 = Phoenix Plume Hairpin (21), 凤翎冠 = Phoenix Quill Crown (19), 凤舞冠 = Phoenix Dance Crown (19), 凤舞星夜靴 = Phoenix Starlight Boots (23), 凤鸾舞风靴 = Phoenix Luan Wind-Dance Boots (29), 刀伤药 = Blade Wound Medicine (20), 创世衍宏卷轴 = Creation Grand Scroll (21), 动物变身符 = Animal Morph Talisman (21), 劳动礼包 = May Day Gift Pack (17), 勇气虎眼石 = Valor Tiger's Eye (17), 千年玄玉 = Millennium Dark Jade (20), 千网手镯 = Thousand-Web Bangle (19), 华中传送符 = Central China Port (18), 华中土地符 = Central Earth Tal (17), 华中驿站符 = Central Relay Tal (17), 华彩七彩珍珠 = Prism Rainbow Pearl (19), 华彩五色珍珠 = Prism 5-Color Pearl (19), 华彩微光珍珠 = Prism Glimmer Pearl (19), 华彩月光珍珠 = Prism Lunar Pearl (17), 华彩闪光珍珠 = Prism Sparkle Pearl (19), 华彩黑珍珠 = Prism Black Pearl (17), 卧龙习心经 = Wolong Mind Sutra (17), 卧龙护手 = Crouching Dragon Bracer (23), 参灵兽王酒 = Ginseng Spirit Beast King Wine (30), 古玉环 = Ancient Jade Ring (17), 古蓝护腕 = Ancient Blue Bracer (19), 古铜护腕 = Ancient Bronze Bracer (21), 古铜甲 = Ancient Bronze Mail (19), 古锭刀 = Ancient Ingot Saber (19), 号天令牌 = Heaven Call Token (17), 吉祥项链 = Auspicious Necklace (19), 君子完美钻戒 = Gentleman Perfect Diamond Ring (30), 君子无暇钻戒 = Gentleman Flawless Diamond Ring (31), 君子精致钻戒 = Gentleman Fine Diamond Ring (27), 君子金戒 = Gentleman Gold Ring (19), 君子钻戒 = Gentleman Diamond Ring (22), 启世轮回卷轴 = Genesis Rebirth Scroll (22), 启缘金戒 = Bond Dawn Gold Ring (19), 启缘钻戒 = Bond Dawn Diamond Ring (22), 启缘铜戒 = Bond Dawn Copper Ring (21), 启缘银戒 = Bond Dawn Silver Ring (21), 周年庆典奖券 = Anniversary Ticket (18), 噬仙液 = Immortal Bane Liquid (20), 噬魂血魔杖 = Soul-Devouring Blood Demon Staff (32), 噬魂靴 = Soul-Devouring Boots (20), 四世开源卷轴 = Four Origins Scroll (19), 四月充值礼包 = April Top-Up Pack (17), 四次飞升丹 = 4th Ascension Pill (18), 四次飞升礼包 = 4th Ascension Pack (18), 四相酒 = Four Symbols Wine (17), 四级材料箱钥匙 = Tier 4 Mat Chest Key (20), 四飞促销礼包 = 4th Asc. Promo Box (18), 四飞充值礼包 = 4th Asc. Top-Up Pack (20), 四飞充值礼盒 = 4th Asc. Top-Up Box (19), 回城卷轴 = Town Portal Scroll (18), 回城符 = Town Return Talisman (20), 回复体力卷轴 = Restore Stamina Scroll (22), 回复法力卷轴 = Restore MP Scroll (17), 回复生命卷轴 = Restore HP Scroll (17), 回锅肉 = Twice-Cooked Pork (17), 回阳正气丹 = Yang-Restoring Pill (19), 回馈充值礼包 = Appreciation Top-Up Box (23), 固魂符 = Soul Anchor Talisman (20), 国庆大礼包 = National Day Pack (17), 土方石 = Earth Square Stone (18), 土灵石 = Earth Spirit Stone (18), 圣灵冠 = Sacred Spirit Crown (19), 圣灵杖 = Saint Spirit Staff (18), 圣灵玄天衣 = Sacred Xuantian Robe (20), 圣诞宝箱钥匙 = Christmas Chest Key (19), 地刹护手 = Earth Rakshasa Bracer (21), 地劫神剑 = Earth Calamity Sword (20), 增强电攻卷轴 = Lightning ATK Scroll (20), 增强电防卷轴 = Lightning DEF Scroll (20), 大元神丹 = Greater Spirit Pill (19), 大冥心丹 = Greater Quiet Mind Pill (23), 大冥神丹 = Greater Quiet Soul Pill (23), 大凝心丹 = Greater Focus Mind Pill (23), 大凝情丹 = Greater Focus Affec. Pill (25), 大凝神丹 = Greater Focus Soul Pill (23), 大嗜血丹 = Greater Bloodlust Pill (22), 大强命丹 = Greater Vital Pill (18), 大炼兽丹 = Greater Beast Pill (18), 大破包 = Large Tattered Bag (18), 大神农丹 = Greater Farm Pill (17), 大聚力丹 = Greater Might Pill (18), 大钢体丹 = Greater Steel Pill (18), 天书残卷 = Heavenly Tome Fragment (22), 天兽令 = Celestial Beast Token (21), 天命道冠 = Fate Taoist Crown (17), 天寒戈杖 = Sky Frost Halberd Staff (23), 天将头盔 = Heavenly General Helm (21), 天山雪莲 = Tianshan Snow Lotus (19), 天斩龙剑 = Sky Dragon-Slaying Sword (24), 天机一线 = Heavenly Secret Thread (22), 天机头盔 = Heavenly Secrets Helm (21), 天机护腕 = Heavenly Secret Bracer (22), 天灵散 = Heaven Spirit Powder (20), 天炎钺杖 = Sky Flame Axe Staff (19), 天煞魔剑 = Sky Sha Demon Sword (19), 天王保命丹 = Heavenly King Life Pill (23), 天雷剑 = Sky Thunder Sword (17), 天音之裙 = Heavenly Sound Skirt (20), 天香玉露丸 = Celestial Jade Dew Pill (23), 天魔戒指 = Heaven Demon Ring (17), 天魔护手 = Heaven Demon Bracer (19), 天鼎冠 = Heaven Tripod Crown (19), 太古灵剑 = Ancient Spirit Sword (20), 夺命护腕 = Life-Reaping Bracer (19), 奉天令牌 = Mandate of Heaven Token (23), 好运发晶 = Fortune Rutilated Quartz (24), 好运当头 = Good Fortune Ahead (18), 如意天翔靴 = Ruyi Sky-Soaring Boots (22), 妖冥杖 = Demon Nether Staff (18), 妖魔蓝王髓 = Demon Blue King Marrow (22), 妙灵砂 = Wondrous Spirit Sand (20), 完整的冰之水晶 = Intact Ice Crystal (18), 完整的火之水晶 = Intact Fire Crystal (19), 完整的雷之水晶 = Intact Thunder Crystal (22), 宠物复活卷轴 = Pet Revive Scroll (17), 宠物忠诚卷轴 = Pet Loyalty Scroll (18), 寒戈杖 = Frost Halberd Staff (19), 寒针护腕 = Frost Needle Bracer (19), 小止血散 = Minor Hemostatic Powder (23), 小破包 = Small Tattered Bag (18), 小还丹 = Minor Restorative Pill (22), 尚儒徙心经 = Shangru Mind Sutra (18), 属性增强卷轴 = Stats Boost Scroll (18), 属性洗点卷轴 = Stats Reset Scroll (18), 屠神战盔 = Godslayer War Helm (18), 帝光手镯 = Sovereign Gleam Bangle (22), 帝女手镯 = Imperial Daughter Bangle (24), 帮派获胜礼包 = Guild Victory Pack (18), 幻冥魔羽杖 = Illusion Nether Demon Plume Staff (33), 幻月兔提升卷轴 = Phantom Moon Rabbit Boost Scroll (32), 幻缈道衣 = Ethereal Tao Robe (17), 幽冥剑 = Netherworld Sword (17), 广寒仙甲 = Guanghan Imm. Mail (18), 庆公测礼包 = Launch Anniv. Box (17), 弑魔灭灵剑 = Demon-Slaying Spirit Sword (26), 强化宝石碎片 = Enhance Gem Shard (17), 强化幸运符 = Enhance Luck Talisman (21), 强化灵符 = Enhance Spirit Talisman (23), 强质铜片 = Tough Copper Shard (18), 强质龟甲 = Tough Turtle Shell (18), 彩金项链 = Polychrome Gold Necklace (24), 彭祖习心经 = Pengzu Mind Sutra (17), 役鬼黄纸 = Ghost-Command Paper (19), 循环任务宝盒 = Repeatable Quest Box (20), 循环任务符纸 = Repeatable Talisman (19), 忘情花 = Forget-Love Flower (18), 忧郁魔戒 = Melancholy Demon Ring (21), 思念汤圆 = Yearning Tangyuan (17), 怪物变身符 = Monster Morph Talisman (22), 恶灵真元 = Evil Spirit True Qi (19), 感恩充值礼包 = Gratitude Top-Up Pack (21), 感恩礼包 = Appreciation Pack (17), 技能洗点卷轴 = Skill Reset Scroll (18), 护身戒指 = Guardian Soul Ring (18), 提高体质卷轴 = Constitution Scroll (19), 揽凤靴 = Cloud-Phoenix Boots (19), 摄取体力卷轴 = Drain Stamina Scroll (20), 斑玉手镯 = Mottled Jade Bangle (19), 斩魔剑 = Demon-Severing Sword (20), 斩龙剑 = Dragon-Slaying Sword (20), 断龙石 = Dragon-Seal Stone (17), 新年大礼包 = New Year Grand Box (18), 无常丹 = Impermanence Pill (17), 无常锁命靴 = Wuchang Life-Lock Boots (23), 无色金字水晶 = Clear Pyramid Crystal (21), 日月冠 = Sun and Moon Crown (18), 明玉剑 = Bright Jade Sword (17), 星光灿烂 = Starlight Splendor (18), 星影手镯 = Star Shadow Bangle (18), 暗龙冠 = Shadow Dragon Crown (19), 曙光镯 = Dawn Light Bangle (17), 月灵法裙 = Moon Spirit Skirt (17), 月饼礼盒 = Mooncake Gift Box (17), 朝霞映日靴 = Dawn-Sun Glow Boots (19), 木方石 = Wood Square Stone (17), 木灵石 = Wood Spirit Stone (17), 朽木笄 = Decayed Wood Hairpin (20), 松子枣泥月饼 = Pine Date Mooncake (18), 枫红刀 = Crimson Maple Saber (19), 染血红纹石 = Bloodstained Rhodochrosite (26), 桂花狗肉 = Osmanthus Dog Meat (18), 桂花蜜露酒 = Osmanthus Dew Wine (18), 桃木符卷 = Peach Wood Talisman Scroll (26), 梦蝶血舞杖 = Dream Butterfly Blood Dance Staff (33), 止血散 = Hemostatic Powder (17), 武圣战甲 = Martial Saint Mail (18), 武圣道袍 = Martial Saint Robe (18), 武曲神甲 = Wuqu Divine Armor (17), 死之凝魄 = Death Soul Condensation (23), 比翼双飞卷轴 = Twin Flight Scroll (18), 比翼双飞符 = Twin Wings Talisman (19), 气通八荒 = Qi Through Eight Wastes (23), 水影手镯 = Water Shadow Bangle (19), 水方石 = Water Square Stone (18), 水晶百果月饼 = Crystal Mixed Fruit Mooncake (28), 水灵石 = Water Spirit Stone (18), 泠瑶归源经 = Lingyao Origin Sutra (20), 泣鬼封魔刀 = Weeping Ghost Demon-Sealing Saber (33), 洛羽仙芝 = Luoyu Immortal Ganoderma (24), 流云映月靴 = Drifting Cloud Moon Boots (25), 济元遁地石 = Jiyuan Escape Stone (19), 浪漫七夕礼包 = Qixi Romance Pack (17), 淑女完美钻戒 = Lady Perfect Diamond Ring (25), 淑女无暇钻戒 = Lady Flawless Diamond Ring (26), 淑女精致钻戒 = Lady Fine Diamond Ring (22), 淑女钻戒 = Lady Diamond Ring (17), 混元道靴 = Primordial Tao Boots (20), 渺世道冠 = World-Detached Tao Crown (24), 火方石 = Fire Square Stone (17), 火灵石 = Fire Spirit Stone (17), 灭世杖 = World-Ending Staff (18), 灰铁软甲 = Grey Iron Soft Armor (20), 灵参酒 = Spirit Ginseng Wine (19), 灵气七星阵 = Qi Seven-Star Array (19), 灵气发晶 = Qi Rutilated Quartz (19), 灵气紫龙晶 = Qi Purple Dragon Crystal (24), 灵气蓝王髓 = Qi Blue King Marrow (19), 灵气金字水晶 = Qi Golden Character Crystal (27), 灵气闪灵钻 = Qi Flash Spirit Diamond (23), 灵犀道冠 = Spirit Insight Tao Crown (24), 灵芝仙酒 = Lingzhi Immortal Wine (21), 灵花酒 = Spirit Flower Wine (18), 灵蛮酒 = Spirit Brute Wine (17), 灵韵发晶 = Aura Rutilated Quartz (21), 灵韵红纹石 = Aura Rhodochrosite (18), 灼热项链 = Scorching Necklace (18), 炉顶冠 = Furnace Top Crown (17), 炎灵宝衣 = Flame Spirit Robe (17), 炎蛇食妖剑 = Flame Serpent Fiend-Devouring Sword (35), 点金杖 = Gold-Dotted Staff (17), 烈焰护手 = Blazing Flame Bracer (20), 特制爆竹 = Special Firecracker (19), 特级充值礼包 = Special Top-Up Pack (19), 狂欢充值礼包 = Carnival Top-Up Box (19), 狂沙破天靴 = Sky-Rending Sand Boots (22), 独钓钗 = Lone Angler Hairpin (19), 玄仙道衣 = Mystic Immortal Robe (20), 玄兵战甲 = Xuanbing War Armor (18), 玄神护腕 = Mysterious God Bracer (21), 玄精石 = Dark Essence Stone (18), 玄铁护腕 = Mysterious Iron Bracer (22), 玄铁矿 = Mysterious Iron Ore (19), 玉华丹 = Jade Blossom Pill (17), 玉莲钗 = Jade Lotus Hairpin (18), 玉蓝珊冠 = Jade Blue Coral Crown (21), 王权碧玺 = Sovereign Tourmaline (20), 珠联璧合 = Pearl & Jade Match (18), 琉光剑 = Glazed Gleam Sword (18), 瑶池仙姬裙 = Yaochi Fairy Skirt (18), 甘草白果酒 = Licorice Ginkgo Nut Wine (24), 生之凝魄 = Life Soul Condensation (22), 生生造化丹 = Creation Renewal Pill (21), 画魂符卷 = Soul Sketch Talisman Scroll (27), 画魂纸 = Soul-Sketch Paper (17), 疯魔杖 = Frenzied Demon Staff (20), 疾电护手 = Swift Lightning Bracer (22), 病之凝魄 = Illness Soul Condensation (25), 白虎之铠 = White Tiger Armor (17), 百炼刀 = Hundred-Refined Saber (21), 百花同名丹 = Hundred-Flower Name Pill (24), 百花妖鸣钗 = Hundred Flowers Demon Cry Hairpin (33), 百花易名丹 = Hundred-Flower Rename Pill (26), 百花玉露丸 = Hundred-Flower Dew Pill (23), 百花项链 = Hundred Flowers Necklace (24), 百问券 = 100-Question Ticket (19), 真武返世经 = Zhenwu Return Sutra (19), 真武道袍 = True Martial Robe (17), 知世酒 = Worldly Wisdom Wine (19), 破空神刃 = Sky-Rending Divine Blade (24), 硬质龟甲 = Hard Tortoise Shell (19), 碧玉笄 = Green Jade Hairpin (18), 祝融宝刀 = Zhurong Treasure Saber (22), 神兽卷轴 = Divine Beast Scroll (19), 神农习心经 = Shennong Mind Sutra (19), 神机护腕 = Divine Craft Bracer (19), 神秘天铁 = Mystic Meteor Iron (18), 神鸢冠 = Divine Vulture Crown (20), 神鸢法袍 = Divine Eagle Robe (17), 神龙酒 = Divine Dragon Wine (18), 福地仙缘 = Blessed Land Immortal Bond (26), 福气东来 = Blessings Donglai (17), 福禄冕 = Fortune and Emolument Crown (27), 秋水碧玉靴 = Autumn Jade Boots (17), 移星追月靴 = Star-Shifting Moon Boots (24), 粉彩蝶衣 = Pink Butterfly Robe (19), 素玉镯 = Plain Jade Bangle (17), 紫云靴 = Purple Cloud Boots (18), 紫微帝袍 = Ziwei Emperor Robe (18), 紫晶项链 = Violet Crystal Necklace (23), 紫气流云靴 = Purple Qi Cloud Boots (21), 紫澜冰晶 = Zilan Ice Crystal (17), 紫玉连珠靴 = Purple Jade Linked Pearl Boots (30), 紫绶仙衣 = Purple Ribbon Robe (18), 紫罗衫 = Purple Silk Tunic (17), 紫蓝钻戒 = Violet-Blue Diamond Ring (24), 紫金散 = Purple Gold Powder (18), 紫霞玄天刀 = Purple Mist Mystic Sky Saber (28), 紫霞逐月靴 = Purple Dawn Moon Boots (22), 紫魔召唤符 = Purple Boss Charm (17), 紫魔法裙 = Demon Magic Skirt (17), 紫龙晶 = Purple Dragon Crystal (21), 红升散 = Red Ascent Powder (17), 红名传送符 = Red Port Talisman (17), 红玉金冠 = Red Jade Gold Crown (19), 红花蜜露酒 = Safflower Dew Wine (18), 组队传送卷轴 = Party Teleport Scroll (21), 绮罗灵冠 = Fine Silk Spirit Crown (22), 绯焰手镯 = Crimson Flame Bangle (20), 缘启金戒 = Bond Dawn Gold Ring (19), 缘启钻戒 = Bond Dawn Diamond Ring (22), 缘启铜戒 = Bond Dawn Copper Ring (21), 缘启银戒 = Bond Dawn Silver Ring (21), 缚灵符 = Spirit Bind Charm (17), 缥灵通神衣 = Piaoling God Robe (17), 罗刹逐梦靴 = Raksha Dream-Chasing Boots (26), 羞月手镯 = Moon-Shying Bangle (18), 羞月靴 = Moon-Shying Boots (17), 翔羽杖 = Soaring Plume Staff (19), 老之凝魄 = Old Age Soul Condensation (25), 聚神魄 = Gather Soul Essence (19), 腾龙杖 = Soaring Dragon Staff (20), 腾龙游天刀 = Soaring Dragon Sky-Roaming Saber (32), 花妖之心 = Flower Demon Heart (18), 花灵玉露酒 = Flower Jade Dew Wine (20), 花雕戒指 = Floral Carved Ring (18), 苍山点翠 = Cangshan Kingfisher Jade (24), 苍龙护腕 = Azure Dragon Bracer (19), 莲玉手镯 = Lotus Jade Bangle (17), 莲芯隐珠靴 = Lotus Core Hidden Pearl Boots (29), 莹星簪 = Glimmer Star Hairpin (20), 菊之柬 = Chrysanthemum Invitation (24), 菩提灵冠 = Bodhi Spirit Crown (18), 蓝缎道袍 = Blue Satin Tao Robe (19), 蓝蛇护腕 = Blue Snake Bracer (17), 蓝钻戒指 = Blue Diamond Ring (17), 藏玉手镯 = Hidden Jade Bangle (18), 藤花项链 = Wisteria Necklace (17), 虎影刀 = Tiger Shadow Saber (18), 虎纹护腕 = Tiger-Stripe Bracer (19), 蚀月月亮石 = Eclipse Moonstone (17), 蚩尤神甲 = Chiyou Divine Armor (19), 蛟筋 = Flood Dragon Sinew (18), 蜜椒田鸡 = Honey Pepper Frog (17), 蜜汁熏肉 = Honey Smoked Meat (17), 蝉雨靴 = Cicada Rain Boots (17), 血舞惑魔道袍 = Blood Dance Demon Tao Robe (26), 行天圣靴 = Skywalk Saint Boots (19), 补体丹 = Stamina Reserve Pill (20), 补天仙石 = Sky-Patching Immortal Stone (27), 观音渡莲靴 = Guanyin Crossing Lotus Boots (28), 解除流放丹 = Exile Release Pill (18), 豹纹靴 = Leopard Print Boots (19), 豹肉烧烤 = Roast Leopard Meat (18), 贞玉镯 = Chaste Jade Bangle (18), 赤壁回春 = Chibi Spring Return (19), 赤血神靴 = Crimson Blood Divine Boots (26), 转职丹 = Class Change Pill (17), 辣子鸡丁 = Spicy Diced Chicken (19), 运和三才 = Fortune Three Talents (21), 连理相依符 = Twin Branch Charm (17), 追星踏影靴 = Star-Chasing Shadow-Step Boots (30), 追风道袍 = Wind-Chasing Tao Robe (21), 追风靴 = Wind-Chasing Boots (18), 逆回城卷轴 = Reverse Town Scroll (19), 逆天道冠 = Heaven-Defying Tao Crown (24), 通冥仙袍 = Nether Immortal Robe (20), 遁地石 = Earth-Escape Stone (18), 遗落宝箱钥匙 = Abandoned Chest Key (19), 避寒护腕 = Chill-Ward Bracer (17), 醉魔神靴 = Drunken Demon Divine Boots (26), 野豹皮 = Wild Leopard Hide (17), 金丝束霞靴 = Gold Thread Dawn Boots (22), 金丝血惑甲 = Gold Silk Blood Armor (21), 金丝龙纹甲 = Gold Silk Dragon Armor (22), 金光冠 = Golden Light Crown (18), 金凤钗 = Golden Phoenix Hairpin (22), 金字水晶 = Golden Character Crystal (24), 金方石 = Metal Square Stone (18), 金灵石 = Gold Spirit Stone (17), 金玉神靴 = Gold Jade Divine Boots (22), 金环三蛇酒 = Gold-Ring Three-Snake Wine (26), 金绣革履 = Gold Stitch Shoes (17), 金莲冠 = Golden Lotus Crown (18), 金莲战甲 = Golden Lotus Armor (18), 金蝶钗 = Golden Butterfly Hairpin (24), 金霞冠 = Golden Glow Crown (17), 金顶杖 = Golden Crown Staff (18), 金风剑 = Golden Wind Sword (17), 金魔护腕 = Gold Demon Bracer (17), 金鳞刀 = Golden Scale Saber (18), 鉴定符 = Identify Talisman (17), 钢织护腕 = Woven Steel Bracer (18), 银光手镯 = Silver Glow Bangle (18), 银星石 = Silver Star Stone (17), 银珊冠 = Silver Coral Crown (18), 银莲冠 = Silver Lotus Crown (18), 销魂羽衣 = Soul-Stirring Feather Robe (26), 锅巴肉片 = Scorched Rice Meat (18), 镇心理气丹 = Mind Calming Pill (17), 长白参王 = Changbai Ginseng King (21), 闪灵钻 = Flash Spirit Diamond (20), 闪电神靴 = Lightning Divine Boots (22), 附加体力卷轴 = Bonus Stamina Scroll (20), 降真香 = Dragon Blood Wood (17), 降魔圣靴 = Demon-Subduing Saint Boots (26), 随机传送卷轴 = Random Teleport Scroll (22), 随机传送符 = Random Port Talisman (20), 隐珠靴 = Hidden Pearl Boots (18), 雁羽刀 = Wild Goose Plume Saber (22), 雪刃虎卷轴 = Snowblade Tiger Scroll (22), 雪影剑 = Snow Shadow Sword (17), 雪豹皮 = Snow Leopard Hide (17), 雷鸣刀 = Thunderclap Saber (17), 雷鸣护手 = Thunderclap Bracer (18), 霜冥刃 = Frost Nether Blade (18), 青冥宝剑 = Cyan Nether Treasure Sword (26), 青埃散 = Green Dust Powder (17), 青芒鳞靴 = Azure Awn Scale Boots (21), 青龙刀 = Azure Dragon Saber (18), 飞升礼包 = 2nd Ascension Pack (18), 飞火流星靴 = Flying Fire Meteor Boots (24), 飞鹿靴 = Flying Deer Boots (17), 食用蛛卵 = Edible Spider Egg (17), 驯兽卷轴 = Tame Beast Scroll (17), 驱云手镯 = Cloud-Drive Bangle (18), 鬼泣魔冠 = Ghost Weep Demon Crown (22), 鬼煞护腕 = Ghost-Bane Bracer (17), 魔舞之靴 = Demon Dance Boots (17), 鸳鸯剑 = Mandarin Duck Twin Swords (25), 鸳鸯福禄 = Mandarin Duck Bliss (19), 黑暗闪灵钻 = Dark Flash Spirit Diamond (25), 黑玉断续膏 = Black Jade Bone Salve (21), 黑豹皮 = Black Leopard Hide (18), 龙凤汤圆 = Dragon-Phoenix Tangyuan (23), 龙头冠 = Dragon Head Crown (17), 龙斩宝刀 = Dragon-Slaying Treasure Saber (29), 龙虎宝酒 = Dragon Tiger Wine (17), 龙鳖跌打酒 = Dragon Softshell Turtle Bruise Wine (35), 龙麟圣铠 = Dragon Scale Holy Armor (23), 70级仙器碎片 = Lv.70 Immortal Shard (20), 70级神器碎片 = Lv.70 Divine Shard (18), 《江湖笑料集》残页 = Jianghu Jests Page (18), 一只女鞋 = Single Woman Shoe (17), 七宝夜光珠 = Seven Treasure Pearl (20), 七宝玲珑塔 = Seven Treasure Pagoda (21), 七彩仙石 = Seven-Color Stone (17), 万灵草 = Myriad Spirit Herb (18), 三凶徒头颅 = Third Ruffian Head (18), 丹凤锦佩 = Phoenix Brocade Pendant (23), 九凤镯 = Nine Phoenix Bangle (19), 二凶徒头颅 = Second Ruffian Head (19), 五味汁液 = Five-Flavor Juice (17), 五色仙石之仙 = 5-Color Stone Xian (18), 五行显形符 = 5E Reveal Talisman (18), 五行灵石 = Five Elements Stone (19), 五雷护身符 = Five-Thunder Ward (17), 五香粉 = Five-Spice Powder (17), 人蛇丹 = Human-Serpent Pill (18), 仙字石 = Immortal Rune Stone (19), 伏魔铃 = Demon-Subduing Bell (19), 伪装符 = Disguise Talisman (17), 侯英的信 = Hou Ying's Letter (17), 元魄珠 = Primal Soul Pearl (17), 兽王的尖牙 = Beast King's Fang (17), 内昭千金方 = Inner Thousand Gold (19), 冥霜石 = Nether Frost Stone (18), 冰蚕丝 = Ice Silkworm Silk (17), 冰雪家书 = Ice Family Letter (17), 净源之水 = Pure Source Water (17), 刀魔隼的长羽 = Blade Demon Falcon Plume (24), 刘彦昌魂魄 = Liu Yanchang Soul (17), 刘恭谨的回信 = Liu Gongjin's Reply (19), 匿脏包裹 = Stolen-Loot Bundle (18), 千年人参 = Millennium Ginseng (18), 千年柳木 = Millennium Willow (17), 千里香 = Thousand-Li Scent (17), 千金元侯散 = Thousand Gold Powder (20), 华东游览符 = East China Tour Talisman (24), 原界珠 = Prime Realm Pearl (17), 双斧猪妖的盾牌 = Twin-Axe Boar Demon's Shield (28), 古棋谱 = Ancient Go Manual (17), 古玉剑 = Ancient Jade Sword (18), 古铜镜 = Ancient Bronze Mirror (21), 吉祥顶戴 = Jixiang Headdress (17), 吕洞宾元神 = Lu Dongbin Spirit (17), 吞云谱 = Swallow-Cloud Book (18), 嘉年华礼包 = Carnival Gift Pack (18), 四凶徒头颅 = Four Ruffian Head (17), 固魂之符 = Soul-Anchoring Talisman (23), 土匪的斗笠 = Bandit's Bamboo Hat (19), 土遁符 = Earth Escape Charm (18), 圣诞变身符 = Santa Disguise Talisman (23), 圣诞节礼盒 = Christmas Gift Box (18), 地书卷辰 = Earth Scroll Chen (17), 地藏珍卷 = Ksitigarbha Secret Scroll (25), 地行符 = Earth-Travel Talisman (21), 外卖酒水钱 = Wine Delivery Fee (17), 外卖饭菜钱 = Meal Delivery Fee (17), 大包药材 = Large Medicinal Pack (20), 天书卷丁 = Heaven Scroll Ding (18), 天书卷丙 = Heaven Scroll Bing (18), 天书卷壬 = Heaven Scroll Ren (17), 天书卷庚 = Heaven Scroll Geng (18), 天书卷甲 = Heaven Scroll Jia (17), 天书卷癸 = Heaven Scroll Gui (17), 天书卷辛 = Heaven Scroll Xin (17), 天台山货物 = Tiantai Mtn Goods (17), 天月血图残片 = Sky Moon Blood Shard (20), 天符纸 = Heaven Talisman Paper (21), 天香豆 = Sky Fragrant Bean (17), 妖魄元魂 = Fiend Primal Soul (17), 字迹模糊的纸片 = Faded Paper Scrap (17), 孙冰雪的书信 = Sun Bingxue's Letter (20), 完整巡逻记录 = Full Patrol Record (18), 定海神珠 = Sea-Calming Pearl (17), 定风珠 = Wind-Calming Pearl (18), 定风罩 = Wind-Calming Bell (17), 宝物通典 = Treasure Compendium (19), 宝莲灯 = Precious Lotus Lantern (22), 密探腰牌 = Secret Agent Token (18), 封魔珠 = Demon-Sealing Pearl (19), 小妖角 = Little Fiend Horn (17), 岳无瑕头钗 = Yue Wuxia's Hairpin (19), 崔护的情诗 = Cui Hu's Love Poem (18), 崭新的铁钉 = Brand-New Iron Nail (19), 巨斧牛魔的斧头 = Greataxe Bull Demon's Axe (25), 巨鹿角 = Giant Stag Antler (17), 幻仙紫叶 = Illusion Purple Leaf (20), 幻清散 = Illusion-Clearing Powder (24), 张果老元神 = Zhang Guolao Spirit (19), 徽宗花鸟扇 = Huizong Bird-and-Flower Fan (27), 心心相印礼盒 = Hearts Aligned Gift Box (23), 忘心菊 = Heart-Forgetting Mum (20), 忘情兰 = Love-Forgetting Orchid (22), 忘魂草 = Soul-Forgetting Grass (21), 恐吓信 = Threatening Letter (18), 慧明方丈的信 = Abbot Huiming's Letter (22), 慧海禅师的书信 = Master Huihai Letter (20), 护心镜 = Heart-Guard Mirror (18), 招魂幡 = Soul-Summoning Banner (21), 拾骨魂魄 = Bone-Gathering Soul (19), 文房四宝 = 4 Study Treasures (17), 斩天断地棍 = Sky-Cleaving Earth-Severing Staff (33), 斩妖伏魔剑 = Fiend-Slaying Sword (19), 明目泉水 = Clear-Eye Spring Water (22), 明目草 = Sight-Clearing Herb (19), 显影草汁 = Revealing Herb Juice (20), 普通毛料 = Common Wool Cloth (17), 普通蚕丝 = Common Silkworm Silk (20), 景德瓷瓶 = Jingde Porcelain Vase (21), 景德镇青花瓶 = Jingdezhen Blue-and-White Vase (30), 曹国舅元神 = Cao Guojiu Spirit (17), 月之宝盒 = Moon Treasure Box (17), 村长的纸条 = Village Chief's Note (20), 极品琥珀石 = Supreme Amber Stone (19), 柳老爷的信 = Lord Liu's Letter (17), 柳鬼的树根 = Willow Ghost's Root (19), 柳魂道长的信 = Taoist Liu Hun's Letter (23), 武功秘籍 = Martial Arts Manual (19), 武梦回玉佩 = Wu Menghui's Jade Pendant (25), 武陵图略 = Wuling Map Sketch (17), 死去的水牛 = Dead Water Buffalo (18), 毒火蝎精的内丹 = Venom Scorpion Core (19), 水草粉 = Water Weed Powder (17), 汉钟离元神 = Zhongli Quan Soul (17), 活肺止痰膏 = Lung Phlegm Paste (17), 流光石 = Flowing Light Stone (19), 海棠兔肉 = Begonia Hare Meat (17), 消毒止疼膏 = Antiseptic Pain Ointment (24), 混沌一气符 = Chaos Qi Talisman (17), 清凉花露 = Cooling Flower Dew (18), 清明果 = Qingming Dumpling (17), 清音手镯 = Clear Tone Bracer (17), 溪山行旅图 = Travelers by Streams and Mountains (34), 灭寂丹 = Annihilation Pill (17), 灵花锄 = Spirit-Flower Hoe (17), 灵鬼丹 = Spirit Ghost Pill (17), 烈阳内丹 = Blazing Core Pill (17), 烧刀子 = Shao Daozi Liquor (17), 熊肉精华 = Bear Meat Essence (17), 特制鞭炮 = Special Firecrackers (20), 特级烤火鸡 = Prime Roast Turkey (18), 狂暴山鸡肉 = Frenzied Pheasant (17), 狼肉精华 = Wolf Meat Essence (17), 猎鹰的尾羽 = Hawk Tail Feather (17), 猪八戒的牙 = Zhu Bajie's Tooth (17), 玄武之匙 = Black Tortoise Key (18), 玉净瓶 = Jade Purity Bottle (18), 璇玑图碎片 = Xuanji Chart Shard (18), 田封的头颅 = Tian Feng's Skull (17), 田螺壳 = Field Snail Shell (17), 疾风符 = Swift Wind Talisman (19), 癸水魔符 = Gui Water Demon Talisman (24), 白山虎皮 = Baishan Tiger Hide (18), 百年人蛇胆 = Century Snake Gall (18), 百花蜜 = Hundred Flower Honey (20), 百花酒 = Hundred Flower Wine (19), 百花香囊 = Hundred-Flower Sachet (21), 百草鉴 = Hundred Herb Codex (18), 皇宇飞魂玉 = Huangyu Soul Jade (17), 石傀儡的头 = Stone Puppet Head (17), 砖瓦订单 = Tile & Brick Order (18), 破碎冰之水晶 = Shattered Ice Gem (17), 破碎火之水晶 = Broken Fire Crystal (19), 破碎雷之水晶 = Shattered Thunder Crystal (25), 神器碎片 = Divine Gear Shard (17), 神符图录 = Divine Talisman Tome (20), 空符纸 = Blank Talisman Paper (20), 竹叶青的胆 = Bamboo Viper Gall (17), 紫檀定魂樽 = Rosewood Soul Urn (17), 紫毫笔 = Purple Hair Brush (17), 紫缨葫芦 = Purple Tassel Gourd (19), 紫钻镏金镯 = Purple Gilt Bangle (18), 缉毒令 = Narcotics Warrant (17), 翠玉的手帕 = Cuiyu's Handkerchief (20), 聚魂塔 = Soul Gather Tower (17), 胡子兴的尸体 = Hu Zixing's Corpse (18), 胡子能的尸体 = Hu Zineng's Corpse (18), 良缘的书信 = Liang Yuan's Letter (19), 芥草须 = Mustard Grass Root (18), 菊花石 = Chrysanthemum Stone (19), 虎肉精华 = Tiger Meat Essence (18), 血灵丹 = Blood Spirit Pill (17), 血红眼珠 = Bloodshot Eyeball (17), 血衣 = Bloodstained Robe (17), 补天神石 = Sky-Mending Stone (17), 订做的元宵 = Custom Sweet Dumpling (21), 谪仙露 = Banished Immortal Dew (21), 连城璧佩剑 = Lian Chengbi Sword (18), 道童的尸体 = Taoist Boy Corpse (17), 邪灵元魄 = Evil Soul Essence (17), 重玄晶 = Heavy Xuan Crystal (18), 野猪毛 = Wild Boar Bristle (17), 野鸡肉 = Wild Chicken Meat (17), 金刚符纸 = Vajra Talisman Paper (20), 金玉良缘订情物 = Jinyu-Liang Yuan Token (22), 金蚕丝 = Gold Silkworm Silk (18), 金蚕蛊 = Golden Silkworm Venom (21), 金银棋具 = Gold & Silver Set (17), 金龙石 = Gold Dragon Stone (17), 铜雀台 = Bronze Sparrow Platform (23), 镇妖灵石 = Demon Subduing Stone (20), 降妖除魔剑 = Demon-Slaying Sword (19), 降魔扇 = Demon-Subduing Fan (18), 降魔杵 = Demon-Subduing Pestle (21), 青蛇皮鞋 = Green Snake Shoes (17), 青雉台 = Azure Pheasant Stand (20), 青龙玉佩 = Azure Dragon Jade (17), 鞭炮用纸 = Firecracker Paper (17), 韩湘子元神 = Han Xiangzi Spirit (18), 顶戴 = Official Hat Button (19), 风归迷叶 = Wind-Back Maze Leaf (19), 食人鳄的皮 = Man-Eating Crocodile Hide (25), 香烛 = Incense and Candle (18), 驱魔珠 = Demon-Banishing Pearl (21), 鬼火魂魄 = Will-o'-the-Wisp Soul (21), 鬼魄元魂 = Ghost Soul Essence (18), 魂鸟之羽 = Soul Bird Feather (17), 魂鸟护符 = Soul Bird Talisman (18), 魏信灵的书信 = Wei Xinling's Letter (20), 魔魄元魂 = Demon Soul Essence (18), 麝香虎骨膏 = Musk Tiger-Bone Plaster (23), 黄符纸 = Yellow Talisman Paper (21), 黑猪妖的獠牙 = Black Boar Demon Tusk (21), 黑鹰羽 = Black Eagle Feather (19), 龙蜒草 = Dragon-Ambergris Herb (21), 龙蜕皮 = Dragon Shedding Hide (20), 龙蜕筋 = Dragon Shedding Sinew (21), 龟蛇酒 = Turtle-Snake Wine (17)
