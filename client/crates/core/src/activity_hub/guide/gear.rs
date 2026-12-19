//! 装备增强, 宝石镶嵌, 宝箱与钥匙 and 宠物与坐骑.
//!
//! - 强化: the `equipment_enhancement` crafting declaration (class limits
//!   法器 3 / 宝器 5 / 仙器 7 / 神器 20 under the 16-star hard cap,
//!   per-star gems and rates), the 元神 divisor, the star without setback
//!   and 每日必成 of the `enhancement_changes` declaration, `crafting::enhance_source_equipment` (幸运符
//!   +10, 强化保护, 强化灵符) and `equipment_progression::enhance_pity` (200).
//! - 洗练: the `data/items/equipment_refine` declaration (60/28/10/2, pity
//!   20 / 100) and `equipment_progression::refine`.
//! - 锻造 / 升级: `equipment_progression::forge` (10 fragments, 20,000 gold
//!   and 500 元神 per level) and `task_ir::ouyezi_upgrade`.
//! - 宝石镶嵌: the `data/items/equipment_inlay` declaration (19 single-attribute gems,
//!   T1-T5 base costs 1-5, `base_cost * 2^stacks` per stack, uncapped),
//!   `equipment_progression::inlay` (one identified equipment piece or mount
//!   in the 生活技能栏, 镶嵌 operation), the `equipment_recycle` declaration (batch
//!   recycle and its daily gem cap) and the reward declarations that roll
//!   `random_inlay_gem` (签到, 活跃度宝箱, 每日委托, daily activity tasks,
//!   周活跃宝箱).
//! - 宝箱与钥匙: the 五行/遗落宝箱 placements of the map population declaration,
//!   `treasure::policy` (key in the bag, next to the chest, not mounted) and
//!   the server reward tables (today's 五行 key rotates by day).
//! - 宠物与坐骑: the pet and mount progression declaration and `pet_mount`
//!   (兽魂石 66 in all, 灵泉 7 days up to 14, 神兽 regen 10 life per second
//!   from `pet_mount::divine_regen`, 坐骑灵羽 147 in all, mount
//!   upgrade 60 to 90 with 无瑕升级宝石 5/10/15 and 灵羽 20/40/60).

use super::{GuideEntry, GuideSection};

pub(super) fn enhance_guide() -> GuideEntry {
    GuideEntry {
        id: "enhance",
        title: crate::tr!("装备增强"),
        summary: crate::tr!("强化 洗练 镶嵌 锻造"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("推荐顺序"),
                lines: vec![
                    crate::tr!("强化星级 → 洗练附加属性 → 镶嵌宝石 → 锻造神器、升级装备；升级与锻造都保留星级、洗练与宝石。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("强化"),
                lines: vec![
                    crate::tr!("点击杭州城欧冶子直接打开「神兵工坊」，在左侧点选身上或背包装备即可强化、升级、锻造、洗练、镶嵌，关闭自动穿回。"),
                    crate::tr!("凡器和0级装备不能强化；星级上限：法器3、宝器5、仙器7、神器16，仙器满7星后前往「锻造神器」突破至16星。"),
                    crate::tr!("每次消耗强化宝石（0星1颗、9星10颗、15星40颗）及仙币、元神，失败也会扣除。"),
                    crate::tr!("星级越高成功率越低。低星失败不掉星，高星失败才掉星；「强化」页写明这一次的价格、成功率和风险。"),
                    crate::tr!("强化幸运符成功率+10%，携带即自动使用；强化保护失败不掉星；强化灵符失败少掉1星（不掉星时不消耗）。"),
                    crate::tr!("每日必成：每天第一次强化低星装备必定成功，不消耗幸运符，0点刷新；「强化」页写明今天还有没有。"),
                    crate::tr!("保底：每次失败累积该星成功率点数，满200点下次必定成功。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("洗练"),
                lines: vec![
                    crate::tr!("仅仙器（2条）和神器（3条）装备、坐骑可洗练，先与欧冶子对话。"),
                    crate::tr!("每次1颗洗练石，每锁定1条再加1颗；结果可保留或放弃。"),
                    crate::tr!("品阶白60%、蓝28%、紫10%、金2%；连续20次必出紫，100次必出金，金色百分比属性8~12%。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("锻造与升级"),
                lines: vec![
                    crate::tr!("锻造神器：仙器装备或坐骑加10个神器碎片（70级以上用70级神器碎片），另需仙币2万×等级、元神500×等级。"),
                    crate::tr!("装备升级：欧冶子→我要升级装备，同系列+10级至90级，仙器用无瑕升级宝石，神器用完美升级宝石。"),
                    crate::tr!("生活技能炼化可提升品类与品质（最高仙器极品），需等级≥评分×3，消耗仙币与元神。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("材料来源"),
                lines: vec![
                    crate::tr!("强化宝石：每日任务、声望兑换、签到、活跃度宝箱、周活跃、通天塔，10个碎片合成1个。"),
                    crate::tr!("洗练石：累签、活跃度60/100点宝箱、周活跃、通天塔、回收，商店不出售。"),
                    crate::tr!("神器碎片：活跃度宝箱每天1个（每3天有1天放在40点，其余在100点）、累签28天、周活跃500点、通天塔10/20层、回收神器。"),
                    crate::tr!("升级宝石：通天塔10/20/30层、御风台、赛季奖励。"),
                    crate::tr!("背包「回收」法器以上装备换仙币元神，仙器、神器有几率得强化宝石、洗练石与碎片；背包放不下所得时整批不回收。"),
                ],
            },
        ],
    }
}

pub(super) fn inlay_guide() -> GuideEntry {
    GuideEntry {
        id: "inlay",
        title: crate::tr!("宝石镶嵌"),
        summary: crate::tr!("单属性宝石无限叠加"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("宝石来源"),
                lines: vec![
                    crate::tr!("每日签到得随机属性宝石1颗，累签7/14/21/28天再得2/3/3/5颗。"),
                    crate::tr!("活跃度40、80点宝箱各1颗，100点宝箱2颗；周活跃宝箱200/350/500点得2/3/5颗。"),
                    crate::tr!("每日任务每个1颗，通天塔、灵兽谷、御风台每日活动各1颗；回收仙器、神器也有几率获得。"),
                    crate::tr!("随机属性宝石即19种单属性宝石之一，阶数越高越稀有。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("镶嵌步骤"),
                lines: vec![
                    crate::tr!("一、在欧冶子「神兵工坊」切至「镶嵌」页签直接点选已穿戴或背包装备（也可在生活技能栏放1件装备后点「镶嵌」）。"),
                    crate::tr!("二、勾选「仅看我有宝石的」快速筛选，点击对应属性行「镶嵌」即可永久叠加。"),
                    crate::tr!("三、面板列出各属性的层数、下次加成与所需宝石，宝石足够时点「镶嵌」。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("消耗与加成"),
                lines: vec![
                    crate::tr!("已叠n层时，下一层消耗「基础颗数×2的n次方」颗对应宝石，加成按固定值累加。"),
                    crate::tr!("T1 生命+100 / 体力+50 / 法力+50，基础1颗；T2 力量/敏捷/体质/精神+3，基础2颗。"),
                    crate::tr!("T3 火防/电防/冰防+8，基础3颗；T4 回复生命/体力/法力+3，基础4颗。"),
                    crate::tr!("T5 摄取生命/体力/法力+1、火攻/电攻/冰攻+8，基础5颗。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("须知"),
                lines: vec![
                    crate::tr!("同一属性层数不设上限，各属性可同时叠加；加成不受强化星级影响。"),
                    crate::tr!("宝石镶入后不能取出；装备升级、锻造神器会保留全部镶嵌。"),
                    crate::tr!("背包「回收」可批量回收法器以上装备换仙币元神，已镶嵌、强化、认主或穿戴中的自动跳过。"),
                ],
            },
        ],
    }
}

pub(super) fn treasure_guide() -> GuideEntry {
    GuideEntry {
        id: "treasure",
        title: crate::tr!("宝箱与钥匙"),
        summary: crate::tr!("钥匙改由日常获得"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("宝箱在哪"),
                lines: vec![
                    crate::tr!("金、木、水、火、土五行宝箱散落在仙霞岭、天目山、天台山、七星洞等地；遗落宝箱见于花雨洞二层与试炼幻境。"),
                    crate::tr!("下马走到宝箱旁，背包里有对应钥匙即可开启，开出经验、元神、仙币等奖励。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("钥匙来源"),
                lines: vec![
                    crate::tr!("活跃度20点、60点宝箱各送今日五行钥匙1把，按金、木、水、火、土逐日轮换，宝箱说明写明当日钥匙。"),
                    crate::tr!("活跃度80点、100点宝箱各送遗落宝箱钥匙1把；累签7/14/21/28天送1/2/2/3把。"),
                    crate::tr!("宝洞、五行与试炼活动的怪物仍有几率掉落钥匙。藏珍阁已不再出售宝箱钥匙。"),
                ],
            },
        ],
    }
}

pub(super) fn pet_mount_guide() -> GuideEntry {
    GuideEntry {
        id: "pet_mount",
        title: crate::tr!("宠物与坐骑"),
        summary: crate::tr!("资质 灵泉 升阶 升级"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("宠物"),
                lines: vec![
                    crate::tr!("宠物等级低于主人时才获得经验，炼兽丹双倍；宠物也可强化，最高11星。"),
                    crate::tr!("宠物资质1~10：活动大使→灵兽使者，用兽魂石提升，必定成功，共需66颗；资质10全属性+35%。"),
                    crate::tr!("灵泉：灵泉露1个、元神2万或仙侣结5个换7天，最多存14天，期间出战宠物每5秒回复500生命。"),
                    crate::tr!("神兽每秒自动恢复10点生命，战斗中也有效，宠物死亡不会复活。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("坐骑"),
                lines: vec![
                    crate::tr!("坐骑升阶1~10：灵兽使者处用坐骑灵羽，共需147根；10阶生命+1000、攻击+100、防御+120，并显示特效。"),
                    crate::tr!("坐骑升级60→70→80→90：欧冶子处，仙器用无瑕/神器用完美升级宝石5/10/15与坐骑灵羽20/40/60，另补差价。"),
                    crate::tr!("释 灵风→锦簇→烨火→天灵焰；儒 金华→青黛→风火→云晶雀；道 耀仙→御天→逐仙→化神剑。"),
                    crate::tr!("坐骑与装备一样可以洗练、镶嵌宝石和锻造神器。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("材料"),
                lines: vec![
                    crate::tr!("灵兽谷产兽魂石与灵泉露，御风台产坐骑灵羽与升级宝石；坐骑达到3、6阶开启御风台困难、噩梦。"),
                ],
            },
        ],
    }
}
