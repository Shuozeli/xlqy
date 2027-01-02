//! 日常活动 and 限时活动.
//!
//! - Sign-in and 活跃度: `rewards::tables` (`SIGN_DAILY`, `SIGN_MILESTONES`,
//!   `CHESTS`) and the point constants of `rewards` (cap 100, 循环 5 x10,
//!   online 5/h up to 10, daily task 35 each, tower / trial / event /
//!   boss 10; two characters per account per day).
//! - 打宝: `data/v3/equipment_rules`, `dynamic_rates`,
//!   `world_bosses`; where AFK is allowed: `map_policy`.
//! - 周活跃 and season: the `data/goals/weekly_season` declaration.
//! - 每日任务, 材料收购 and activity tasks: the `data/afk/daily_commissions` and
//!   `data/afk/activity_tasks` declarations, `afk::daily`,
//!   `afk::activity`. There is no offline AFK in 3.0.
//! - 通天塔: the `data/dungeons/tower` declaration and `dungeon` (30 floors,
//!   600 s, weekly reset, sweep to last week's best minus 5, 10 a day), the
//!   floor prizes and the ranking of `data/v3/dungeons_dailies`, the fees
//!   of `secret_realm_scroll` in `data/v3/economy`.
//! - 灵兽谷 / 御风台: the `data/dungeons/trials` declaration and
//!   `pet_mount::trials` (2 reward runs a day; 御风台 困难 3 / 噩梦 6).
//! - Timed events: `rewards::schedule::EVENTS` and the event calendar.

use super::{GuideEntry, GuideSection};

pub(super) fn daily_guide() -> GuideEntry {
    GuideEntry {
        id: "daily",
        title: crate::tr!("日常活动"),
        summary: crate::tr!("签到 活跃度 任务 副本"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("每日签到"),
                lines: vec![
                    crate::tr!("每天签到1次（不能补签）：5万钱、元神50、强化宝石1、随机属性宝石1。"),
                    crate::tr!("当月累签7/14/21/28天另得一笔钱、随机属性宝石与遗落宝箱钥匙，还有强化宝石、兽魂石、坐骑灵羽或强化保护，28天有天兽令3个。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("活跃度（每日上限100）"),
                lines: vec![
                    crate::tr!("循环任务每次5点（杭州城钟步庭、江陵府钟步修，每日10次）；在线每满1小时5点，最多10点。"),
                    crate::tr!("每日任务每个35点，做满3个就够100点；通天塔通关1层、灵兽谷或御风台1次、限时活动怪物、亲手击杀世界首领各10点。"),
                    crate::tr!("20/40/60/80/100点宝箱产出钱、元神、强化宝石、幸运符、随机宝石与钥匙，100点有天兽令1个；每个账号每天2个角色可领。"),
                    crate::tr!("周活跃为本周活跃度之和，200/350/500点宝箱另得钱、强化宝石、幸运符与随机宝石；赛季每100点升1级，最高50级。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("每日任务"),
                lines: vec![
                    crate::tr!("「每日日常→每日任务」每天出5个选项，选3个做：2个杀怪，挖矿、采集、剥取各1个交材料10个。没完成的可以退掉换别的，完成的不能换。"),
                    crate::tr!("材料自己挖、找人买、从仓库取都行，放进背包点「交付」；认主的和加锁的不收，先收品质低的。杀怪选定后才计数，打满自动完成。"),
                    crate::tr!("固定奖励按飞升分三档：元神80/160/270、1.5万/3万/4万钱与随机属性宝石1颗，另加自选1样：强化宝石、兽魂石或精致升级宝石，没选的一直留着。"),
                    crate::tr!("「收购」每天0点换6种材料，每人每天交5份、每份10个，换钱、强化宝石和精致升级宝石；剥取材料可以改换宠物材料。"),
                    crate::tr!("通天塔、灵兽谷、御风台的每日目标不用接取，完成1次各得元神30、1万钱、宝石1颗。"),
                    crate::tr!("还有3个每日目标和2个每周目标不用接取：交一级矿藏20个、打华中精英10只、完成2次副本；每周交血灵食80个、参与打世界首领3个。奖励有钱、天兽令和精致升级宝石。交材料在每日日常里点「交付」。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("通天塔"),
                lines: vec![
                    crate::tr!("活动大使→进入通天塔，1~5人，共30层，每层限时10分钟；每周一重置，从本周最好成绩继续。开启一次5万钱，由开启的人付。"),
                    crate::tr!("每层每周首通得元神100×层数、钱和强化宝石；每5层另有精致升级宝石，10层起还有天兽令，10/20/30层的守关首领再送无瑕或完美升级宝石。"),
                    crate::tr!("扫荡最多到上周成绩减5层，每天10层，不计活跃度；周宝箱按上周成绩补发。"),
                    crate::tr!("周榜每周日24点结算，前50名按名次由邮件得钱、天兽令和强化宝石，前10名另有7天称号。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("灵兽谷与御风台"),
                lines: vec![
                    crate::tr!("每天各2次奖励，限时10分钟，开启一次4万钱，由开启的人付；御风台困难需坐骑3阶，噩梦需6阶，奖励×1.5/×2。"),
                    crate::tr!("灵兽谷带宠物出战，一层一层往上打，没有顶层；每天前2次通关得单宠灵泉露、兽魂石、宠物经验丹、6万钱等，10层起25%几率得天兽令；首次通过新的一层另有兽魂石。"),
                    crate::tr!("御风台带坐骑闯关，按用时评级（240秒内S级），S级得坐骑灵羽4、无瑕升级宝石2、6万钱。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("打宝"),
                lines: vec![
                    crate::tr!("装备的品阶和词条在掉落时随机决定；华中比华东掉得多、品阶高，还掉强化宝石和稀有丹符。"),
                    crate::tr!("掉率在每晚20:00-22:00、周末和节假日更高；「灵气潮汐」每90分钟换2张华中地图。「打宝指南」里能看当前倍率和每张地图的推荐战力。"),
                    crate::tr!("首领的掉落归伤害最高的一个人，不按队伍算。武当山、衡山、洞庭湖的首领60至90分钟刷新，必掉神器。"),
                    crate::tr!("仙霞岭、武夷山、雁荡山、巫山、桐柏山的稀有首领每4小时刷新，有几率掉带特殊属性的坐骑。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("在哪里能挂机"),
                lines: vec![
                    crate::tr!("华东地图和秘境（七星洞二层、花雨洞二层、试炼幻境、四飞及以上的五行山山洞三）可以开仙侣助手在线挂机；华中地图只能手打。下线后不会继续挂机。"),
                ],
            },
        ],
    }
}

pub(super) fn timed_guide() -> GuideEntry {
    GuideEntry {
        id: "timed",
        title: crate::tr!("限时活动"),
        summary: crate::tr!("每日定时与周日活动"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("每日"),
                lines: vec![
                    crate::tr!("08:00-12:00 小金猪·灵鼠（杭州城外，整点金猪、半点灵鼠）。"),
                    crate::tr!("11:00、19:00 五毒虫王（仙霞岭、天目山、天台山）。"),
                    crate::tr!("12:00-13:00、20:00-21:00 五行妖王（五行山山洞三）与试炼幻境（远古神兽），击杀经验双倍。"),
                    crate::tr!("14:00赶走放火人、15:00杭州城怪人、16:00锄草与驱赶年兽、17:00居民送礼与农田保卫战，均在杭州城。"),
                    crate::tr!("20:00-22:00 万邪岭除邪、神魔大考验（杭州城青牛）与全服经验。"),
                    crate::tr!("七星洞二层、花雨洞二层全天开放。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("每周日"),
                lines: vec![
                    crate::tr!("09:00-11:00 怪物攻城：先破城门，再击杀幽冥鬼王分身，可得成就「斩鬼英雄」。"),
                    crate::tr!("10:00-16:00 黄鹤楼地宫：杭州城詹天师处进入，10、12、14点刷新。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("须知"),
                lines: vec![
                    crate::tr!("活动怪物每天首次击杀+10活跃度；世界首领需亲手击杀，挂机不计。"),
                    crate::tr!("时间以服务器时间为准，「活动日历」页显示进行中和即将开始的活动。"),
                ],
            },
        ],
    }
}
