//! 新手入门, 升级与飞升 and 组队与PK. The shop's goods and prices are
//! `utility_shop` of `data/v3/economy`.
//!
//! - Starter state: `starter_pack` of the economy rules in `data/v3` (100,000 钱, a
//!   level 50 set, the base mount, 仙灵兽, 飞升丹, 3 经验丹, the two
//!   permanent scrolls) and `starter_pack::skills` (rank-1 skills); more
//!   经验丹 left 藏珍阁 on 2026-12-14 (the `shop_changes` declaration).
//! - Levels: shared `formulas::SOURCE_TOP_LEVELS` (60/70/80/90/120/150),
//!   capped exp to 元神 at 100,000:1, `task_ir::exp_pill` (2e9 per pill),
//!   `combat` kill exp (20-level gap gives 1 exp), `ascension` (60 + 10 per
//!   class; 四飞 to 90, 五飞 to 120).
//! - Party and PK: `party` (6 members, +5% exclusive / +10% shared),
//!   `guild`, `vending`, `direct_trade`, `world_chat`, `social::can_pk`,
//!   `death` (PvP loss by PK value) and `docs/design/pvp-duel-vendetta.md`.

use super::{GuideEntry, GuideSection};

pub(super) fn start_guide() -> GuideEntry {
    GuideEntry {
        id: "start",
        title: crate::tr!("新手入门"),
        summary: crate::tr!("一页看懂核心玩法"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("开局"),
                lines: vec![
                    crate::tr!("新角色出生于杭州城，自带10万钱，门派技能与生活技能均已学会，挖矿、采集、剥取直接5级，其余1级。"),
                    crate::tr!("打开新手大礼包：本门派50级装备一套、50级宝器坐骑、宠物仙灵兽、一次飞升丹1颗、经验丹3颗，以及永久的土地卷轴、秘境卷轴、回城卷轴和随机传送卷轴。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("核心玩法"),
                lines: vec![
                    crate::tr!("一、升级：经验丹每颗20亿经验（仅限三飞以下使用），用到当前等级上限后飞升，进入下一阶段。"),
                    crate::tr!("二、变强：打怪和打首领得到更好的装备，再强化星级、镶嵌宝石、附魔24小时、同系列升级。"),
                    crate::tr!("三、日常活动：签到、活跃度宝箱、每日任务、通天塔、灵兽谷、御风台，产出全部强化材料。"),
                    crate::tr!("四、组队与PK：组队打怪有经验加成；帮会、好友、摆摊交易；切磋无惩罚，仇杀30级起（飞升后不限）。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("常用入口"),
                lines: vec![
                    crate::tr!("活动大使（杭州城）：今日日常、每日任务、周常、通天塔、灵兽谷与御风台、灵兽使者、活动日历。"),
                    crate::tr!("小地图旁有四个按钮：活动（签到、每日任务、周常、副本、日历）、打宝（推荐地图和掉率）、工坊（装备、宠物坐骑、炼丹、修理）、仙坛（用天兽令抽宠物）。"),
                    crate::tr!("欧冶子（杭州城）：点击直接打开「神兵工坊」，强化、镶嵌、附魔、升级、养宠物坐骑、炼丹和修理都在这里。"),
                    crate::tr!("仙侣使者用声望兑换强化宝石；藏珍阁用钱购买丹药、符纸和卷轴。"),
                ],
            },
        ],
    }
}

pub(super) fn level_guide() -> GuideEntry {
    GuideEntry {
        id: "level",
        title: crate::tr!("升级与飞升"),
        summary: crate::tr!("等级上限与五次飞升"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("等级上限"),
                lines: vec![
                    crate::tr!("白名60级，一飞70、二飞80、三飞90、四飞120、五飞150，到上限后不再升级。"),
                    crate::tr!("升到上限时多出的经验和已在上限时获得的经验，都自动按10万经验换1元神。"),
                    crate::tr!("每升1级得潜能5点（每飞升一次多1点）、战斗点1、生活点1，并回满生命、体力、法力。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("经验来源"),
                lines: vec![
                    crate::tr!("经验丹：每颗20亿经验，仅限三飞以下使用，到上限时无法使用且不消耗；新手大礼包送3颗，藏珍阁已不再出售。"),
                    crate::tr!("主线、支线任务奖励大量经验；循环任务每日10次。"),
                    crate::tr!("打怪：比怪物高20级以上只得1点经验且没有元神；打高等级怪物没有惩罚，每次击杀另得1点元神。"),
                    crate::tr!("凝心丹双倍、大凝心丹三倍经验1小时；每晚20:00-22:00全服经验。没有离线挂机。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("飞升"),
                lines: vec![
                    crate::tr!("第一至五次飞升分别需要60、70、80、90、100级，共可飞升5次。"),
                    crate::tr!("一至三飞回到1级重新升级，属性点与技能重置；四飞直接成为90级，五飞直接成为120级，保留技能。"),
                    crate::tr!("一次飞升丹（60级白名）选择仙魔，送二次飞升丹；二次（70级）送三次；三次（80级）送四次并补经验到60级；四次（90级）送强化宝石100颗。"),
                    crate::tr!("飞升后全部技能自动学会1级。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("门派、属性与技能"),
                lines: vec![
                    crate::tr!("建角时选定门派：释家武道、密宗、禅宗；儒家火、电、冰；道家剑术、咒术、符术。"),
                    crate::tr!("属性点加在力量、敏捷、体质、精神；杭州城上灵仙子可洗点，需四世开源卷轴（藏珍阁50万钱）。"),
                    crate::tr!("技能每升1级耗1战斗点，不收钱，受等级与本系点数限制；启世轮回卷轴可重置技能。"),
                    crate::tr!("打坐每秒回复各项上限的2%，修炼心法回复更快。"),
                ],
            },
        ],
    }
}

pub(super) fn team_pk_guide() -> GuideEntry {
    GuideEntry {
        id: "team_pk",
        title: crate::tr!("组队与PK"),
        summary: crate::tr!("组队加成与切磋仇杀"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("组队"),
                lines: vec![
                    crate::tr!("队伍最多6人；默认击杀者每多1名队员经验+5%，同地图其他队员各分得5%。"),
                    crate::tr!("共享模式：同地图队员平分经验，每多1人总经验+10%。"),
                    crate::tr!("情侣、夫妻同队还能分得经验并增加好感；通天塔、灵兽谷、御风台可1~5人组队。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("社交"),
                lines: vec![
                    crate::tr!("帮会免费创建，容量为帮会等级×10人；好友上限60人。"),
                    crate::tr!("摆摊需20级、和平模式、不骑坐骑，每分钟2钱，没有交易税。"),
                    crate::tr!("面对面交易需20级、同一地图，绑定与任务物品不能交易，没有手续费。"),
                    crate::tr!("世界频道20级起，每句100钱，持公聊令牌免费。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("切磋与仇杀"),
                lines: vec![
                    crate::tr!("模式分和平、切磋、仇杀，180秒内只能切换一次，上线时恢复和平。"),
                    crate::tr!("双方都选切磋可在任意地图对战，没有任何惩罚。"),
                    crate::tr!("仇杀需30级（飞升过的角色不受此限），城镇内不能仇杀；不能攻击队友、同帮会成员与伴侣。"),
                    crate::tr!("主动击杀白名PK值+30立即红名（无通缉与桃花岛牢狱）；红名在安全区亦可被白名追杀，禁交易摆摊，可做每日任务消除PK值；护身符保护和平模式的白名玩家。"),
                    crate::tr!("PK值越高被杀损失越大：PK值20以上损失3%经验与50%的钱（各最多50万）并掉落10件物品。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("死亡"),
                lines: vec![
                    crate::tr!("被怪物击杀只损失全身20%耐久，不掉经验和钱；原地复活要花钱。"),
                    crate::tr!("免死丹（藏珍阁500万钱）24小时内抵御怪物的致命伤害，在华中地图无效。"),
                ],
            },
        ],
    }
}
