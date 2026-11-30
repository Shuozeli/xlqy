//! 日常活动 and 限时活动.
//!
//! - Sign-in and 活跃度: `rewards::tables` (`SIGN_DAILY`, `SIGN_MILESTONES`,
//!   `CHESTS`) and the point constants of `rewards` (cap 100, 循环 5 x10,
//!   online 5/h up to 10, commission 10 up to 30, tower / trial / event /
//!   boss 10; two characters per account per day).
//! - 周活跃 and season: the `data/goals/weekly_season` declaration.
//! - Commissions and activity tasks: the `data/afk/daily_commissions` and
//!   `data/afk/activity_tasks` declarations, `afk::commissions`,
//!   `afk::activity`; offline AFK `afk::offline` (70% of the 7-day median,
//!   8 h free + 8 h managed time, no exp).
//! - 通天塔: the `data/dungeons/tower` declaration and `dungeon` (30 floors,
//!   600 s, weekly reset, sweep to last week's best minus 5, 10 a day).
//! - 灵兽谷 / 御风台: the `data/dungeons/trials` declaration and
//!   `pet_mount::trials` (2 reward runs a day, 困难 3 / 噩梦 6).
//! - Timed events: `rewards::schedule::EVENTS` and the event calendar.

use super::{GuideEntry, GuideSection};

pub(super) fn daily_guide() -> GuideEntry {
    GuideEntry {
        id: "daily",
        title: crate::tr!("日常活动"),
        summary: crate::tr!("签到 活跃度 委托 副本"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("每日签到"),
                lines: vec![
                    crate::tr!("每天签到1次（不能补签）：仙币5万、元神50、强化宝石1、随机属性宝石1。"),
                    crate::tr!("当月累签7/14/21/28天另得元宝50/80/120/200（不计入元宝周上限），以及强化宝石、幸运符、洗练石、宝石与遗落宝箱钥匙，28天送神器碎片2。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("活跃度（每日上限100）"),
                lines: vec![
                    crate::tr!("循环任务每次5点（杭州城钟步庭、江陵府钟步修，每日10次）；在线每满1小时5点，最多10点。"),
                    crate::tr!("每日委托每项10点；通天塔通关1层、灵兽谷或御风台1次、限时活动怪物、亲手击杀世界首领各10点。"),
                    crate::tr!("20/40/60/80/100点宝箱产出仙币、元神、强化宝石、幸运符、洗练石、随机宝石、钥匙与神器碎片；每个账号每天2个角色可领。"),
                    crate::tr!("周活跃为本周活跃度之和，300/500/700点宝箱另得元宝30/50/80；赛季每100点升1级，最高50级。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("每日委托"),
                lines: vec![
                    crate::tr!("活动大使→每日委托与挂机→接取今日委托，每天3项，杀怪或采药，接取后才开始计数。"),
                    crate::tr!("按飞升阶段分三档，每项奖励元神30/60/100、仙币1万/2万/3万与随机属性宝石1颗。"),
                    crate::tr!("「今日日常」还可接取通天塔、灵兽谷、御风台专项任务，各得元神30、仙币1万、宝石1颗。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("通天塔"),
                lines: vec![
                    crate::tr!("活动大使→进入通天塔，1~5人，共30层，每层限时10分钟；每周一重置，从本周最好成绩继续。"),
                    crate::tr!("每层每周首通得元神100×层数、仙币2万×层数；10/20/30层守关首领送升级宝石与神器碎片。"),
                    crate::tr!("扫荡最多到上周成绩减5层，每天10层，不计活跃度；周宝箱按上周成绩补发。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("灵兽谷与御风台"),
                lines: vec![
                    crate::tr!("每天各2次奖励，限时10分钟；困难需宠物资质或坐骑3阶，噩梦需6，奖励×1.5/×2。"),
                    crate::tr!("灵兽谷带宠物出战，按宠物伤害评级，S级得灵泉露、兽魂石、宠物经验丹、忠诚卷轴与元神300。"),
                    crate::tr!("御风台骑坐骑闯关，按用时评级（240秒内S级），S级得坐骑灵羽4、无瑕升级宝石1、仙币5万。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("挂机"),
                lines: vec![
                    crate::tr!("离线挂机：按最近7天挂机收益的70%结算元神、仙币和物品（不给经验），每天免费8小时，托管时间可再加8小时。"),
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
                    crate::tr!("活动奖励的元宝每周合计上限500（累签奖励不计）；超出部分不发放，并在领取时提示。"),
                ],
            },
        ],
    }
}
