# System message wording

The server sends stable reason codes in action results (`S2cActionResult.reason`)
and in shop, vending, trade, crafting, guild, assistant-control and
login results. The client presents them in Chinese through
`xlqy_core::action_feedback::rejection_message` (`client/crates/core/src/action_feedback/wording/`).

Rules:

- Where the original game had an equivalent message, the exact source text is used.
  Citations are relative to `~/projects/xlqy/xlqy2/`.
- Otherwise the text is new, short Chinese in the same style ("no original equivalent").
- Reasons the server already writes in Chinese (guild, treasure, marriage,
  character creation) are shown unchanged.
- Unknown English codes (any ASCII word of 4+ letters) show the generic fallback
  `操作未成功`; an empty reason shows `操作未成功，请检查条件后重试`. The raw code stays
  in the action result and the UI trace (`game_render` trace `reason` fields).
- `not-enough-gold`, `missing-pill`, `arena-limit`, `other-player-only`, `invalid-method`
  and `punished` are not added to the system log again: the server already sends their
  Chinese explanation as a separate chat line.
- Gathering skills keep their per-skill source overrides
  (`action_feedback/interaction.rs`, GameClient GameMain.cpp:4268-4342), e.g.
  `life-skill-level-too-low` on 生活/挖矿 -> `采矿需要更高的技能等级`.
- Ambiguous codes shared by several server paths (`mounted`, `expired`, `insufficient-gold`,
  `insufficient-numen`, `bound-item`) use one context-free text; the assistant sell
  projection keeps its sell-specific source texts (认主绑定物品不能卖出, 藏珍阁物品不能卖出).

Inventory: 362 exact codes + 7 formatted families = 369 reasons; 
135 use original wording, 234 use new wording.

## Formatted reasons

| Reason | Chinese | Source |
| --- | --- | --- |
| `Need {n} proficiency` | 熟练度不足，无法加点 | xlqy2/blade2/src/KmSkill.cpp:1593 |
| `Need {n} school points` | 加点需要点数 {n} | xlqy2/GameClient/Src/Skill.cpp:436 |
| `Need {n} numen` | 需要元神 {n} | xlqy2/GameClient/Src/Skill.cpp:447 |
| `Need level {n}` | 加点需要等级 {n} | xlqy2/GameClient/Src/Skill.cpp:425 |
| `Need level {n} {skill}` | 需要{n}级{skill} | xlqy2/GameClient/Src/Skill.cpp:458 |
| `player-level-too-low:{n}` | 在这里采集挖矿需要角色达到{n}级 | xlqy2/GameServer/Src/GameMain.cpp:15880 |
| `Unknown learned skill identity '{id}'` | 未知的技能：{id} | no original equivalent |

## Skill cast, attack and targets

| Reason | Chinese | Source |
| --- | --- | --- |
| `cooldown` | 重复使用该技能需要一定时间间隔 | xlqy2/blade2/src/KmSpc.cpp:284 |
| `transformed` | 该状态不能使用技能 | xlqy2/blade2/src/KmSpc.cpp:211 |
| `teleport-out-of-range` | 距离过远，无法瞬移 | xlqy2/blade2/src/KmSpc.cpp:228 |
| `cast-item-missing` | 物品不足，无法使用该技能 | xlqy2/blade2/src/KmSpc.cpp:240 |
| `cast-item-missing-at-release` | 物品不足，无法使用该技能 | xlqy2/blade2/src/KmSpc.cpp:240 |
| `skill-cast-item-missing` | 物品不足，无法使用该技能 | xlqy2/blade2/src/KmSpc.cpp:240 |
| `target-required` | 需要施法目标 | xlqy2/blade2/src/KmSpc.cpp:317 |
| `out-of-range` | 距离太远 | xlqy2/blade2/src/KmSpc.cpp:327 |
| `passive-skill-not-castable` | 被动技能加点后直接起效，不必拿起使用 | xlqy2/GameClient/Src/Skill.cpp:152 |
| `life-skill-requires-operation` | 此技能无需拿起，在生活技能窗口中可以直接使用 | xlqy2/GameClient/Src/Skill.cpp:142 |
| `mounted` | 坐骑状态不能执行此操作 | no original equivalent |
| `invalid-state` | 当前状态无法执行此操作 | no original equivalent |
| `invalid-target-or-range` | 目标无效或距离太远 | no original equivalent |
| `invalid-target-or-state` | 目标无效或当前状态无法执行此操作 | no original equivalent |
| `invalid-target-state` | 目标当前状态无法使用此技能 | no original equivalent |
| `invalid-target` | 目标无效 | no original equivalent |
| `not-hostile` | 无法攻击该目标 | no original equivalent |
| `blocked-path` | 前方有障碍，无法到达目标 | no original equivalent |
| `attack-windup` | 攻击动作尚未结束 | no original equivalent |
| `attack-recovery` | 攻击动作尚未结束 | no original equivalent |
| `actor-dead` | 死亡状态不能执行此操作 | no original equivalent |
| `dead` | 死亡状态不能执行此操作 | no original equivalent |
| `cast-rate-limited` | 施法过于频繁，请稍后再试 | no original equivalent |
| `already-casting` | 正在施展其他技能 | no original equivalent |
| `preparation-reset` | 技能重新开始准备 | no original equivalent |
| `unknown-or-ambiguous-skill` | 无法识别此技能 | no original equivalent |
| `unknown-skill-definition` | 无法识别此技能 | no original equivalent |
| `unsupported-skill-function` | 此技能暂时无法使用 | no original equivalent |
| `skill-not-in-quick-bar` | 请先把技能放到快捷栏 | no original equivalent |
| `wrong-profession` | 职业不符合要求 | no original equivalent |
| `insufficient-resources` | 法力、体力、生命或怒气不足，无法使用该技能 | no original equivalent |
| `interrupted-by-movement` | 移动已中断当前操作 | no original equivalent |
| `interrupted-by-action` | 当前操作已取消 | no original equivalent |
| `assistant-learning-script-failed` | 仙侣助手学习技能失败 | no original equivalent |
| `invalid-assistant-learning-payload` | 仙侣助手学习技能请求无效 | no original equivalent |
| `invalid-assistant-learning-discipline` | 仙侣助手学习技能请求无效 | no original equivalent |

## Skill learning, upgrade and quick bar

| Reason | Chinese | Source |
| --- | --- | --- |
| `Skill not learned` | 此技能没有学会，战斗技能找职业传功长老学习，生活技能找生活技能指导员学习。 | xlqy2/GameClient/Src/Skill.cpp:137 |
| `Quick skill is not learned` | 此技能没有学会，战斗技能找职业传功长老学习，生活技能找生活技能指导员学习。 | xlqy2/GameClient/Src/Skill.cpp:137 |
| `Level-zero skill cannot enter quick bar` | 没有等级的技能不能放到这里 | xlqy2/GameClient/Src/Status.cpp:471 |
| `Skill has no level` | 无法使用没有等级的技能 | xlqy2/blade2/src/KmSpc.cpp:249 |
| `Profession requirement not met` | 职业不符合要求 | no original equivalent |
| `Already max level` | 技能已达到最高等级 | no original equivalent |
| `Already learned` | 已经学会此技能 | no original equivalent |
| `Need a life skill point` | 生活技能点不足 | no original equivalent |
| `Need a combat skill point` | 战斗技能点不足 | no original equivalent |
| `Cannot upgrade while casting` | 施法过程中不能给技能加点 | no original equivalent |
| `Skill is not player-learnable` | 此技能无法学习 | no original equivalent |
| `Skill has invalid source school` | 此技能的门派资料无效 | no original equivalent |
| `Unknown skill identity` | 未知的技能 | no original equivalent |
| `Unknown quick skill identity` | 未知的技能 | no original equivalent |
| `Missing quick skill identity` | 请选择要放入快捷栏的技能 | no original equivalent |
| `Quick skill slot outside F1-F10` | 快捷栏位置无效 | no original equivalent |
| `Unsupported quick skill function` | 此技能不能放入快捷栏 | no original equivalent |
| `Missing current source level` | 技能等级资料缺失 | no original equivalent |
| `Invalid skill command` | 无效的技能操作 | no original equivalent |

## Inventory, equipment and item use

| Reason | Chinese | Source |
| --- | --- | --- |
| `item-lock` | 物品装备已经加锁，无法销毁。 | xlqy2/GameClient/Src/Equip.cpp:377 |
| `item-cannot-be-discarded` | 此物品不可丢弃，可使用生活技能进行销毁。 | xlqy2/GameClient/Src/Equip.cpp:384 |
| `bound-item` | 此物品不可丢弃，可使用生活技能进行销毁。 | xlqy2/GameClient/Src/Equip.cpp:384 |
| `class-item` | 此物品不可丢弃，可使用生活技能进行销毁。 | xlqy2/GameClient/Src/Equip.cpp:384 |
| `inventory-full` | 你的物品栏已经满了 | xlqy2/GameClient/Src/Equip.cpp:295 |
| `expired` | 该物品已经过期无法使用。 | xlqy2/GameClient/Src/Equip.cpp:610 |
| `pk-charm-restriction` | 在PK状态下不能使用该物品 | xlqy2/GameClient/Src/Equip.cpp:601 |
| `vending` | 摆摊状态不能使用该物品 | xlqy2/GameClient/Src/Equip.cpp:643 |
| `item-use-selection-changed` | 使用的物品数量不正确 | xlqy2/GameServer/Src/GameMain.cpp:19813 |
| `punished` | 被流放过程中无法使用此物品 | xlqy2/GameServer/Src/GameMain.cpp:19801 |
| `pet-item-required` | 只有宠物才可以命名。 | xlqy2/GameClient/Src/Equip.cpp:748 |
| `bound-pet-required` | 宠物认主之后才可以命名。 | xlqy2/GameClient/Src/Equip.cpp:753 |
| `already-bound` | 该物品已经认主 | xlqy2/GameServer/Src/GameMain.cpp:14125 |
| `binding-token-missing` | 没有『认主符』无法认住绑定 | xlqy2/GameServer/Src/GameMain.cpp:14138 |
| `invalid-lock-password` | 解锁密码有误 | xlqy2/GameServer/Src/GameMain.cpp:11515 |
| `item-already-locked` | 装备已经加锁 | xlqy2/GameClient/Src/GameMain.cpp:3138 |
| `item-does-not-need-repair` | 您的物品无需修理 | xlqy2/GameClient/Src/Combined.cpp:1079 |
| `item-already-identified` | 您的物品无需鉴定 | xlqy2/GameClient/Src/Combined.cpp:1094 |
| `unidentified` | 物品未鉴定 | xlqy2/blade2/src/KmItem.cpp:565 |
| `item-not-locked` | 装备没有加锁 | no original equivalent |
| `carried-pet-required` | 请先携带宠物 | no original equivalent |
| `invalid-pet-name` | 宠物名称不合法 | no original equivalent |
| `bag-item-required` | 请选择物品栏中的物品 | no original equivalent |
| `identify-requires-bag-item` | 请选择物品栏中的物品 | no original equivalent |
| `sex-requirement` | 性别不符合要求，无法使用此物品 | no original equivalent |
| `profession-requirement` | 职业不符合要求，无法使用此物品 | no original equivalent |
| `level-requirement` | 等级不足，无法使用此物品 | no original equivalent |
| `strength-requirement` | 力量不足，无法装备 | no original equivalent |
| `celerity-requirement` | 敏捷不足，无法装备 | no original equivalent |
| `body-requirement` | 体质不足，无法装备 | no original equivalent |
| `soul-requirement` | 精神不足，无法装备 | no original equivalent |
| `broken` | 装备已经损坏，无法装备 | no original equivalent |
| `dead-pet` | 宠物已经死亡，无法装备 | no original equivalent |
| `item-not-equipment` | 此物品不是装备 | no original equivalent |
| `wrong-equipment-slot` | 装备位置不正确 | no original equivalent |
| `invalid-equipment-slot` | 装备位置不正确 | no original equivalent |
| `equipment-must-be-single` | 一次只能装备一件物品 | no original equivalent |
| `quick-equipment-swap-forbidden` | 快捷栏中的物品不能直接装备 | no original equivalent |
| `craft-equipment-swap-forbidden` | 生活技能或交易栏中的物品不能直接装备 | no original equivalent |
| `equipment-operation-required` | 请使用装备操作 | no original equivalent |
| `trade-operation-required` | 请使用交易操作 | no original equivalent |
| `cursor-slot-operation-required` | 请先放下手中的物品 | no original equivalent |
| `quick-items-only` | 快捷栏只能放入可使用的物品 | no original equivalent |
| `item-cooldown` | 该物品需要一定时间间隔才能再次使用 | no original equivalent |
| `item-not-usable` | 此物品不能使用 | no original equivalent |
| `item-not-client-usable` | 此物品不能使用 | no original equivalent |
| `item-requires-equip-action` | 此物品需要装备后使用 | no original equivalent |
| `item-use-container-forbidden` | 此处的物品不能使用 | no original equivalent |
| `item-use-pending` | 正在使用物品，请稍候 | no original equivalent |
| `item-use-preparing` | 正在使用物品，请稍候 | no original equivalent |
| `item-script-rejected` | 此物品暂时无法使用 | no original equivalent |
| `item-script-missing-path` | 此物品暂时无法使用 | no original equivalent |
| `item-script-retained` | 物品没有被消耗 | no original equivalent |
| `script-running` | 正在执行其他操作，请稍候 | no original equivalent |
| `not-splittable` | 此物品不能拆分 | no original equivalent |
| `whole-stack-required` | 请选择整组物品 | no original equivalent |
| `same-slot` | 目标位置与原位置相同 | no original equivalent |
| `destination-occupied` | 目标位置已有物品 | no original equivalent |
| `empty-source-slot` | 该位置没有物品 | no original equivalent |
| `empty-item-slot` | 该位置没有物品 | no original equivalent |
| `invalid-source-slot` | 物品位置无效 | no original equivalent |
| `invalid-destination-slot` | 物品位置无效 | no original equivalent |
| `invalid-container` | 物品栏无效 | no original equivalent |
| `invalid-item-service-container` | 物品栏无效 | no original equivalent |
| `invalid-inventory-geometry` | 物品栏数据异常 | no original equivalent |
| `invalid-source-item` | 物品数据无效 | no original equivalent |
| `unknown-source-item` | 物品数据无效 | no original equivalent |
| `invalid-item-class` | 物品数据无效 | no original equivalent |
| `source-item-date-overflow` | 物品期限数据异常 | no original equivalent |
| `invalid-item-command` | 无效的物品操作 | no original equivalent |
| `invalid-item-service` | 无效的物品操作 | no original equivalent |

## Shop, vending and direct trade

| Reason | Chinese | Source |
| --- | --- | --- |
| `cash-shop-item` | 此物品只能用元宝购买 | xlqy2/GameServer/Src/GameMain.cpp:2871 |
| `item-not-in-shop` | 商店不存在此物品 | xlqy2/GameServer/Src/GameMain.cpp:2878 |
| `item-unavailable` | 商店不出售此物品 | xlqy2/GameServer/Src/GameMain.cpp:2884 |
| `item-not-for-sale` | 商店不出售此物品 | xlqy2/GameServer/Src/GameMain.cpp:2884 |
| `item-has-no-price` | 此物品没有价格 | xlqy2/GameServer/Src/GameMain.cpp:2890 |
| `invalid-quantity` | 数量不足 | xlqy2/GameServer/Src/GameMain.cpp:2896 |
| `insufficient-gold` | 金钱不足 | xlqy2/GameServer/Src/GameMain.cpp:2912 |
| `cash-item-not-for-sale` | 物品没有出售 | xlqy2/GameServer/Src/GameMain.cpp:18648 |
| `insufficient-item-gold` | 元宝数量不足 | xlqy2/GameServer/Src/GameMain.cpp:18662 |
| `normal-shop-disabled-outside-city` | 回城后才能出售！ | xlqy2/GameClient/Src/Shop.cpp:225 |
| `price-below-source-minimum` | 摆摊标价不能低于卖出价格 | xlqy2/GameClient/Src/SaleItem.cpp:21 |
| `too-close-to-npc` | 摆摊位置距离NPC太近 | xlqy2/GameClient/Src/SaleItem.cpp:57 |
| `too-close-to-player` | 摆摊位置距离其他玩家太近 | xlqy2/GameClient/Src/SaleItem.cpp:69 |
| `level-too-low` | 20级以下不能摆摊 | xlqy2/GameClient/Src/SaleItem.cpp:78 |
| `pk-mode` | 当前PK模式不能摆摊 | xlqy2/GameClient/Src/SaleItem.cpp:84 |
| `red-name` | 红名角色不能摆摊 | xlqy2/GameClient/Src/SaleItem.cpp:90 |
| `insufficient-stall-fee` | 你的仙币不足，无法进行摆摊 | xlqy2/GameServer/Src/GameMain.cpp:12216 |
| `buyer-level-too-low` | 自己不到20级无法摆摊交易 | xlqy2/GameServer/Src/GameMain.cpp:11042 (`自己不到%d级无法摆摊交易`, m_TradeLevel = 20) |
| `seller-level-too-low` | 对方不到20级无法摆摊交易 | xlqy2/GameServer/Src/GameMain.cpp:11070 (`对方不到%d级无法摆摊交易`, m_TradeLevel = 20) |
| `buyer-honor-too-high` | 你PK值超过20无法摆摊交易 | xlqy2/GameServer/Src/GameMain.cpp:11064 |
| `seller-not-vending` | 对方已经停止摆摊 | xlqy2/GameServer/Src/GameMain.cpp:11077 |
| `price-changed` | 物品价格已经改变 | xlqy2/GameServer/Src/GameMain.cpp:11085 |
| `task-item` | 任务物品不能交易 | xlqy2/GameServer/Src/GameMain.cpp:11095 |
| `expired-item` | 过期物品不能交易 | xlqy2/GameServer/Src/GameMain.cpp:11105 |
| `quantity-too-small` | 购买数量太少 | xlqy2/GameServer/Src/GameMain.cpp:11117 |
| `quantity-too-large` | 购买数量太多 | xlqy2/GameServer/Src/GameMain.cpp:11122 |
| `trade-level-too-low` | 20级以下不能交易 | xlqy2/GameClient/Src/Trade.cpp:35 |
| `item-locked` | 物品已经加锁 | xlqy2/GameClient/Src/Trade.cpp:41 |
| `trade-side-locked` | 交易栏已经锁定 | xlqy2/GameClient/Src/Trade.cpp:174 |
| `item-cannot-be-traded` | 此物品不可交易 | xlqy2/GameClient/Src/Trade.cpp:183 |
| `trade-not-locked` | 双方锁定之后才能交易 | xlqy2/GameClient/Src/Trade.cpp:289 |
| `trade-player-busy` | 对方正在交易中 | xlqy2/GameServer/Src/GameMain.cpp:3988 |
| `trade-honor-too-high` | 你的PK值超过20无法交易 | xlqy2/GameServer/Src/GameMain.cpp:4052 |
| `partner-honor-too-high` | 对方PK值超过20无法交易 | xlqy2/GameServer/Src/GameMain.cpp:4057 |
| `item-lock-active` | 自己的装备已经加锁 | xlqy2/GameServer/Src/GameMain.cpp:4087 |
| `trade-not-confirmed` | 双方确认之后才能交易 | no original equivalent |
| `trade-partner-moved` | 对方距离太远，无法交易 | no original equivalent |
| `trade-target-too-far` | 对方距离太远，无法交易 | no original equivalent |
| `trade-map-different` | 地图不同无法交易 | xlqy2/GameServer/Src/GameMain.cpp:4097 |
| `trade-target-unavailable` | 对方不在线或无法交易 | no original equivalent |
| `partner-unavailable` | 对方不在线或无法交易 | no original equivalent |
| `partner-disconnected` | 对方已经离线，交易取消 | no original equivalent |
| `cannot-trade-with-self` | 不能和自己交易 | no original equivalent |
| `vending-player-cannot-trade` | 摆摊时不能交易 | no original equivalent |
| `buyer-is-vending` | 摆摊时不能交易 | no original equivalent |
| `trade-request-pending` | 已经发出交易请求，请等待对方回应 | no original equivalent |
| `trade-invitation-missing` | 交易邀请已经失效 | no original equivalent |
| `trade-invitation-mismatch` | 交易邀请已经失效 | no original equivalent |
| `trade-active` | 你正在交易中 | no original equivalent |
| `trade-commit-in-progress` | 交易正在进行，请稍候 | no original equivalent |
| `concurrent-trade-update` | 交易内容已经改变，请重新确认 | no original equivalent |
| `duplicate-offer-item` | 此物品已经放入交易栏 | no original equivalent |
| `offered-item-changed` | 交易物品已经改变 | no original equivalent |
| `trade-offer-slot-out-of-range` | 交易栏位置无效 | no original equivalent |
| `trade-offer-slot-occupied` | 交易栏位置无效 | no original equivalent |
| `trade-offer-slot-empty` | 该位置没有物品 | no original equivalent |
| `trade-bag-slot-empty` | 该位置没有物品 | no original equivalent |
| `trade-list-full` | 交易栏已满 | no original equivalent |
| `trade-gold-too-large` | 交易金钱不足 | no original equivalent |
| `insufficient-trade-gold` | 交易金钱不足 | no original equivalent |
| `partner-inventory-full` | 对方的物品栏已满 | no original equivalent |
| `trade-identity-mismatch` | 交易已经失效 | no original equivalent |
| `trade-session-missing` | 交易已经失效 | no original equivalent |
| `trade-session-mismatch` | 交易已经失效 | no original equivalent |
| `trade-session-not-ready` | 交易已经失效 | no original equivalent |
| `trade-partner-mismatch` | 交易已经失效 | no original equivalent |
| `invalid-trade-command` | 交易已经失效 | no original equivalent |
| `unknown-shop` | 商店不存在 | no original equivalent |
| `invalid-shop-kind` | 商店不存在 | no original equivalent |
| `invalid-shop-npc` | 商店不存在 | no original equivalent |
| `shop-npc-required` | 请在商店NPC处进行买卖 | no original equivalent |
| `shop-not-bound-to-npc` | 请在商店NPC处进行买卖 | no original equivalent |
| `normal-shop-required` | 请在商店NPC处进行买卖 | no original equivalent |
| `not-assistant-shop` | 此商店不能由仙侣助手使用 | no original equivalent |
| `invalid-cash-menu-request` | 藏珍阁请求无效 | no original equivalent |
| `shop-cooldown` | 买卖过于频繁，请稍后再试 | no original equivalent |
| `price-overflow` | 物品价格异常 | no original equivalent |
| `invalid-total-price` | 物品价格异常 | no original equivalent |
| `invalid-amount` | 金额无效 | no original equivalent |
| `cannot-buy-own-item` | 不能购买自己的物品 | no original equivalent |
| `seller-out-of-range` | 距离摊位太远 | no original equivalent |
| `seller-unavailable` | 摊主不在线 | no original equivalent |
| `listing-not-found` | 该物品已经售出 | no original equivalent |
| `empty-sale-slot` | 该位置没有可摆摊的物品 | no original equivalent |
| `invalid-sale-slot` | 该位置没有可摆摊的物品 | no original equivalent |
| `price-too-high` | 物品标价太高 | no original equivalent |
| `concurrent-vending-update` | 摊位内容已经改变，请重新选择 | no original equivalent |
| `empty-advertisement` | 摆摊广告不能为空 | no original equivalent |
| `advertisement-too-long` | 摆摊广告太长 | no original equivalent |
| `invalid-advertisement` | 摆摊广告不合法 | no original equivalent |
| `empty-vending-word` | 留言不能为空 | no original equivalent |
| `vending-word-too-long` | 留言太长 | no original equivalent |
| `invalid-vending-word` | 留言不合法 | no original equivalent |
| `vending-word-not-found` | 留言不存在 | no original equivalent |
| `vending-word-owner-only` | 只有摊主才能管理留言 | no original equivalent |
| `missing-vending-word-author` | 留言缺少作者 | no original equivalent |
| `invalid-vending-command` | 无效的摆摊操作 | no original equivalent |
| `invalid-vending-word-command` | 无效的摆摊操作 | no original equivalent |

## Crafting and NPC item services

| Reason | Chinese | Source |
| --- | --- | --- |
| `craft-container-full` | 生活技能物品栏已满 | xlqy2/GameServer/Src/GameMain.cpp:14783 |
| `artifact-material` | 不能使用神器材料 | xlqy2/GameServer/Src/GameMain.cpp:14815 |
| `missing-materials` | 材料数量不足 | xlqy2/GameServer/Src/GameMain.cpp:15185 |
| `equipment-only` | 只有装备才能被分解 | xlqy2/GameServer/Src/GameMain.cpp:14994 |
| `dated-equipment` | 藏真阁装备不能被分解 | xlqy2/GameServer/Src/GameMain.cpp:15004 |
| `artifact-equipment` | 神器不能被分解 | xlqy2/GameServer/Src/GameMain.cpp:15009 |
| `source-decomposition-rule-missing` | 这件装备不能被分解 | xlqy2/GameServer/Src/GameMain.cpp:15020 |
| `source-decomposition-rule-unavailable` | 这件装备不能被分解 | xlqy2/GameServer/Src/GameMain.cpp:15020 |
| `no-output-roll` | 这件装备不能被分解 | xlqy2/GameServer/Src/GameMain.cpp:15020 |
| `epuration-failed` | 精炼失败 | xlqy2/GameServer/Src/GameMain.cpp:15230 |
| `refine-failed` | 无法炼化 | xlqy2/GameServer/Src/GameMain.cpp:15465 |
| `pet-level-too-low` | 宠物等级不够，无法升华 | xlqy2/GameServer/Src/GameMain.cpp:15534 |
| `insufficient-numen` | 元神不足，无法炼化 | xlqy2/GameServer/Src/GameMain.cpp:15460 |
| `made-equipment` | 合成成功 | xlqy2/GameServer/Src/GameMain.cpp:14863 |
| `made-consumable` | 合成成功 | xlqy2/GameServer/Src/GameMain.cpp:14863 |
| `cash-shop-item-not-expired` | 藏珍阁物品未过期无法销毁 | xlqy2/GameServer/Src/GameMain.cpp:14157 |
| `pet-revive-complete` | 宠物已经复活 | xlqy2/GameServer/Src/GameMain.cpp:13220 |
| `enhancement-failed` | 对不起，强化失败！ | xlqy2/GameServer/Src/GameMain.cpp:20661 |
| `life-skill-not-learned` | 你还没有学这项生活技能 | xlqy2/GameClient/Src/Combined.cpp:552 |
| `unidentified-material` | 不能使用未鉴定的材料 | xlqy2/GameClient/Src/Combined.cpp:575 |
| `item-cannot-be-epurated` | 此物品无法被精炼 | xlqy2/GameClient/Src/Combined.cpp:755 |
| `source-epuration-cost-missing` | 此物品无法被精炼 | xlqy2/GameClient/Src/Combined.cpp:755 |
| `maximum-quality` | 您的材料无需精炼 | xlqy2/GameClient/Src/Combined.cpp:762 |
| `material-quantity-too-low` | 精炼物品数量不足 | xlqy2/GameClient/Src/Combined.cpp:771 |
| `equipment-required` | 请放入装备 | xlqy2/GameClient/Src/Combined.cpp:837 |
| `equipment-has-no-gem-slots` | 装备无法镶嵌宝石 | xlqy2/GameClient/Src/Combined.cpp:811 |
| `unidentified-equipment` | 未鉴定的物品无法镶嵌宝石 | xlqy2/GameClient/Src/Combined.cpp:816 |
| `ordinary-equipment` | 凡器无法镶嵌宝石 | xlqy2/GameClient/Src/Combined.cpp:821 |
| `gem-slots-full` | 能镶嵌的宝石数量已满 | xlqy2/GameClient/Src/Combined.cpp:826 |
| `attribute-already-present` | 您的装备已有此属性 | xlqy2/GameClient/Src/Combined.cpp:831 |
| `unidentified-gem` | 不能使用未鉴定的宝石 | xlqy2/GameClient/Src/Combined.cpp:857 |
| `gem-quality-mismatch` | 宝石的品与装备的品不同 | xlqy2/GameClient/Src/Combined.cpp:862 |
| `gem-class-mismatch` | 宝石的类与装备的类不同 | xlqy2/GameClient/Src/Combined.cpp:867 |
| `insufficient-gem-slots` | 装备剩余可镶嵌位不足 | xlqy2/GameClient/Src/Combined.cpp:881 |
| `item-cannot-be-refined` | 此物品无法炼化 | xlqy2/GameClient/Src/Combined.cpp:1221 |
| `source-refinement-cost-missing` | 此物品无法炼化 | xlqy2/GameClient/Src/Combined.cpp:1221 |
| `sublime-failed` | 无法升华 | xlqy2/GameClient/Src/Combined.cpp:1026 |
| `source-sublimation-cost-missing` | 无法升华 | xlqy2/GameClient/Src/Combined.cpp:1026 |
| `pet-required` | 只有宠物才能升华 | xlqy2/GameClient/Src/Combined.cpp:1269 |
| `life-skill-level-too-low` | 生活技能等级不足，无法采集此目标 | no original equivalent |
| `player-level-too-low` | 人物等级不足 | no original equivalent |
| `unidentified-item` | 未鉴定的物品无法进行此操作 | no original equivalent |
| `maximum-class-quality` | 物品品质已经达到上限 | no original equivalent |
| `single-item-required` | 一次只能放入一个物品 | no original equivalent |
| `missing-gem` | 请放入宝石 | no original equivalent |
| `unknown-enchantment` | 无法进行这类镶嵌 | no original equivalent |
| `source-enchantment-unavailable` | 无法进行这类镶嵌 | no original equivalent |
| `enchase-failed` | 镶嵌失败 | no original equivalent |
| `empty-craft-container` | 请放入物品 | no original equivalent |
| `unknown-recipe` | 没有这种配方 | no original equivalent |
| `source-recipe-unavailable` | 没有这种配方 | no original equivalent |
| `invalid-output-item` | 合成结果无效 | no original equivalent |
| `invalid-craft-operation` | 无效的生活技能操作 | no original equivalent |
| `invalid-craft-quantity` | 无效的生活技能操作 | no original equivalent |
| `craft-recipe-name-too-long` | 配方名称太长 | no original equivalent |
| `craft-busy` | 正在使用生活技能，请稍候 | no original equivalent |
| `craft-pending` | 正在使用生活技能，请稍候 | no original equivalent |
| `decomposed` | 分解成功 | xlqy2/GameServer/Src/GameMain.cpp:15041 |
| `epurated` | 精炼成功 | xlqy2/GameServer/Src/GameMain.cpp:15221 |
| `enchased` | 镶嵌成功 | xlqy2/GameServer/Src/GameMain.cpp:15347 |
| `refined` | 炼化成功 | xlqy2/GameServer/Src/GameMain.cpp:15473 |
| `sublimed` | 升华成功 | xlqy2/GameServer/Src/GameMain.cpp:15573 |
| `pet-tame-complete` | 宠物驯化成功 | no original equivalent |
| `repair-complete` | 修理完成 | no original equivalent |
| `identify-complete` | 鉴定完成 | no original equivalent |
| `no-item` | 没有物品 | xlqy2/GameServer/Src/GameMain.cpp:5762 |

## Gathering, revive, teleport, assistant, companions, login

The knowledge-quiz reasons (`timed-out`, `round-already-started`,
`round-not-started`, `question-unanswered`, `question-limit`, `start-rejected`,
`no-questions`, `invalid-choice`, `no-question`, `stale-question`,
`invalid-command`, `invalid-invitation`, `invalid-player-state`) were removed
with the quiz on 2026-11-19.

| Reason | Chinese | Source |
| --- | --- | --- |
| `nothing-found` | 您什么也没有找到 | xlqy2/GameServer/Src/GameMain.cpp:15956 |
| `appearance-action-mounted` | 在坐骑上不能做表情 | xlqy2/GameClient/Src/PartnerMenu.cpp:67 |
| `appearance-action-transformed` | 变身状态不能做表情 | xlqy2/GameClient/Src/ActionMenu.cpp:78 |
| `appearance-action-dead` | 死亡状态不能做表情 | xlqy2/GameClient/Src/ActionMenu.cpp:83 |
| `not-enough-gold` | 金钱不足 | xlqy2/GameServer/Src/GameMain.cpp:2912 |
| `arena-limit` | 比武时最多原地复活3次 | xlqy2/GameServer/Src/GameMain.cpp:20540 |
| `map-not-loaded` | 地图不存在 | xlqy2/GameClient/Src/GameMain.cpp:380 |
| `unknown-map` | 地图不存在 | xlqy2/GameClient/Src/GameMain.cpp:380 |
| `already-running` | 仙侣助手已经启动了！ | xlqy2/GameClient/Src/Assistant.cpp:64 |
| `not-running` | 仙侣助手已经停止了！ | xlqy2/GameClient/Src/Assistant.cpp:72 |
| `scripted-region` | 该传送点暂时无法使用 | no original equivalent |
| `account-invalid` | 你要登录的帐号不合法 | xlqy2/LoginServer/Src/LoginMain.cpp:307 |
| `password-invalid` | 你要登录的帐号密码有误 | xlqy2/LoginServer/Src/LoginMain.cpp:320 |
| `Invalid password` | 你要登录的帐号密码有误 | xlqy2/LoginServer/Src/LoginMain.cpp:320 (legacy client alias, not sent by the current server) |
| `account-exists` | 你要登录的帐号密码有误 | xlqy2/LoginServer/Src/LoginMain.cpp:320 (nearest source text; no in-client registration) |
| `resource-too-far` | 距离太远，请靠近目标 | no original equivalent |
| `resource-depleted` | 该资源已被采集 | no original equivalent |
| `resource-changed-or-depleted` | 该资源已被采集 | no original equivalent |
| `resource-contract-changed` | 该资源暂时无法采集 | no original equivalent |
| `unknown-resource-table` | 该资源暂时无法采集 | no original equivalent |
| `invalid-resource-interaction` | 无法采集此目标 | no original equivalent |
| `peeling-target-not-dead` | 目标尚未死亡，不能剥取 | no original equivalent |
| `appearance-action-throttled` | 表情操作过于频繁 | no original equivalent |
| `appearance-action-unknown` | 未知表情动作 | no original equivalent |
| `not-dead` | 当前状态不能复活 | no original equivalent |
| `missing-pill` | 身上好像没有带还魂丹 | no original equivalent |
| `other-player-only` | 只能由其他玩家施放复活 | no original equivalent |
| `invalid-method` | 无效的复活方式 | no original equivalent |
| `pickup-not-owner` | 不能拾取别人的物品 | GameServer GameMain.cpp:3062, 3070 |
| `pickup-not-found`, `pickup-out-of-range` | (no message) | GameServer GameMain.cpp:3047-3052 return silently |
| `unknown-portal` | 传送点不可用 | no original equivalent |
| `provider-unavailable` | 传送点不可用 | no original equivalent |
| `wrong-map` | 传送点不在当前地图 | no original equivalent |
| `outside-region` | 请走近传送点 | no original equivalent |
| `requirement-not-met` | 不满足传送条件 | no original equivalent |
| `unsupported-config-version` | 仙侣助手设置无效 | no original equivalent |
| `invalid-config` | 仙侣助手设置无效 | no original equivalent |
| `legacy-target-filter-requires-review` | 旧的打怪设置需要重新确认 | no original equivalent |
| `invalid-source-name-filter` | 怪物名称设置无效 | no original equivalent |
| `stale-revision` | 仙侣助手设置已经改变，请重新载入 | no original equivalent |
| `stale-run` | 仙侣助手状态已经改变，请重试 | no original equivalent |
| `stale-runtime-revision` | 仙侣助手状态已经改变，请重试 | no original equivalent |
| `stale-statistics-sequence` | 仙侣助手统计数据已经过期 | no original equivalent |
| `statistics-sequence-exhausted` | 仙侣助手统计数据已经过期 | no original equivalent |
| `invalid-statistics` | 仙侣助手统计数据已经过期 | no original equivalent |
| `navigation-unreachable` | 无法到达目标位置 | no original equivalent |
| `movement-disabled` | 当前状态不能移动 | no original equivalent |
| `target-lost` | 目标已经消失 | no original equivalent |
| `not-navigation-intent` | 仙侣助手移动请求无效 | no original equivalent |
| `not-roam-intent` | 仙侣助手移动请求无效 | no original equivalent |
| `assistant-runtime-missing` | 仙侣助手没有运行 | no original equivalent |
| `stale-assistant-roam` | 仙侣助手没有运行 | no original equivalent |
| `roam-destination-unavailable` | 没有可以前往的挂机地点 | no original equivalent |
| `roam-destination-city` | 城市中不能挂机 | no original equivalent |
| `combat-preparation-rejected` | 仙侣助手操作未成功 | no original equivalent |
| `action-rejected` | 仙侣助手操作未成功 | no original equivalent |
| `invalid-owner-or-map` | 召唤物不在当前地图 | no original equivalent |
| `dialogue-active` | 对话时不能指挥召唤物 | no original equivalent |
| `invalid-companion-target` | 召唤物目标无效 | no original equivalent |
| `invalid-companion-destination` | 召唤物无法移动到该位置 | no original equivalent |
