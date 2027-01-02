//! 装备增强, 宝石镶嵌, 宝箱与钥匙 and 宠物与坐骑.
//!
//! - 强化: the `equipment_enhancement` crafting declaration (class limits
//!   法器 3 / 宝器 5 / 仙器 7 / 神器 20 under the 16-star hard cap,
//!   per-star gems and rates), `crafting::enhance_source_equipment` (幸运符
//!   +10, 强化保护, 强化灵符) and `equipment_progression::enhance_pity` (200).
//! - 品阶, 词条 and 附魔: `data/v3/equipment_rules`; there is no tier
//!   upgrade, no 洗练 and no forging in 3.0. 升级: `task_ir::ouyezi_upgrade`.
//! - 宝石镶嵌: the `data/items/equipment_inlay` declaration (19 single-attribute gems,
//!   T1-T5 base costs 1-5, `base_cost * 2^stacks` per stack, uncapped),
//!   `equipment_progression::inlay` (one equipment piece or mount
//!   in the 生活技能栏, 镶嵌 operation), the `equipment_recycle` declaration (batch
//!   recycle and its daily gem cap) and the reward declarations that roll
//!   `random_inlay_gem` (签到, 活跃度宝箱, 每日委托, daily activity tasks,
//!   周活跃宝箱).
//! - 宝箱与钥匙: the 五行/遗落宝箱 placements of the map population declaration,
//!   `treasure::policy` (key in the bag, next to the chest, not mounted) and
//!   the server reward tables (today's 五行 key rotates by day).
//! - 宠物与坐骑: the pet and mount progression declaration and `pet_mount`
//!   (兽魂石 66 in all, 灵泉 7 days up to 14, 神兽 regen 10 life per second
//!   from `pet_mount::divine_regen`, 天兽令 `data/v3/pets_gacha`, 坐骑灵羽 147 in all, mount
//!   upgrade 50 to 90 with 升级宝石 4/5/10/15 and 灵羽 10/20/40/60).

use super::{GuideEntry, GuideSection};

pub(super) fn enhance_guide() -> GuideEntry {
    GuideEntry {
        id: "enhance",
        title: crate::tr!("装备增强"),
        summary: crate::tr!("强化 镶嵌 附魔 升级"),
        sections: vec![
            GuideSection {
                heading: crate::tr!("推荐顺序"),
                lines: vec![
                    crate::tr!("先靠打怪和首领换上高品阶、好词条的装备，再强化星级、镶嵌宝石；打首领和通天塔前附魔24小时。同系列升级保留星级与宝石。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("强化"),
                lines: vec![
                    crate::tr!("打开「工坊」或在杭州城找欧冶子，点选身上或背包里的装备、宠物，可以强化一次，也可以自动强化到目标星级；穿着的装备用完自动穿回。"),
                    crate::tr!("凡器和0级装备不能强化；星级上限：法器3、宝器5、仙器7、神器16。"),
                    crate::tr!("每次消耗强化宝石（0星1颗、9星2颗、15星7颗）及钱、元神，失败也会扣除。"),
                    crate::tr!("成功率0星90%，逐级降到9星40%，之后都是40%；失败按星级掉0~3星，8星起最多掉1星。"),
                    crate::tr!("强化幸运符成功率+10%，携带即自动使用；强化保护失败不掉星；强化灵符失败少掉1星（不掉星时不消耗）。"),
                    crate::tr!("保底：每次失败累积该星成功率点数，满200点下次必定成功。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("品阶、词条与附魔"),
                lines: vec![
                    crate::tr!("品阶只来自掉落：野外打怪、秘境和世界首领。掉下来是什么品阶就是什么品阶，天生词条也不能重洗。"),
                    crate::tr!("24小时附魔：在工坊用怪物材料、采集材料和钱给一件装备附魔，有破军、吸血、固元、五行、疾风5种；品阶越高加成越大，花费也越多。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("装备升级"),
                lines: vec![
                    crate::tr!("同系列装备每次+10级，最高90级，仙器用无瑕升级宝石，神器用完美升级宝石；星级与宝石全部保留。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("材料来源"),
                lines: vec![
                    crate::tr!("强化宝石：每日任务、签到、活跃度宝箱、周活跃、通天塔、华中怪物掉落、回收高阶装备。"),
                    crate::tr!("强化保护、幸运符：累签、活跃度60/100点宝箱、周活跃、赛季与通天塔。"),
                    crate::tr!("精致升级宝石：每日任务、活动目标、通天塔；无瑕、完美升级宝石：通天塔10/20/30层、御风台、赛季奖励。"),
                    crate::tr!("附魔材料：华东怪物25%几率掉妖骨、血兽皮、厚甲片、五行精华或灵羽，其余靠采集和挖矿。"),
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
                    crate::tr!("宝石镶入后不能取出；同系列装备升级会保留全部宝石。"),
                    crate::tr!("背包「回收」把法器以上装备换成钱和元神，仙器、神器有几率另得强化宝石与属性宝石；已镶嵌、强化、认主或穿戴中的自动跳过，背包放不下时整批不回收。"),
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
                    crate::tr!("金、木、水、火、土五行宝箱散落在仙霞岭、天目山、天台山、七星洞等地；遗落宝箱见于灵材秘境（四象限外围共16个，每20分钟刷新）、花雨洞二层与试炼幻境。"),
                    crate::tr!("下了坐骑走到宝箱旁，背包里有对应钥匙即可开启；也可在仙侣助手中勾选「自动开宝箱」，靠近持有钥匙的野外宝箱会自动下马开启。"),
                    crate::tr!("五行宝箱开出经验、元神、钱等奖励；遗落宝箱必出5~7级高阶材料、8级太古灵材或稀有成长资源与属性宝石，更有几率开出天兽令、神兵灵匣、顶级丹药与T5宝石等天材地宝。"),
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
                    crate::tr!("宠物等级低于主人时才获得经验，炼兽丹双倍；宠物也可强化，最高星级看类别，神兵工坊里写着。"),
                    crate::tr!("宠物资质1~10：活动大使→灵兽使者，用兽魂石提升，必定成功，共需66颗；资质10全属性+35%。"),
                    crate::tr!("灵泉：灵泉露1个、元神2万或仙侣结5个换7天，单宠灵泉露1个换1天，最多存14天，期间出战宠物每5秒回复500生命。"),
                    crate::tr!("天兽令：在万兽仙坛抽宠物，25抽内必出珍稀灵兽，120抽内必出传世神兽；传世神兽出战时有专属效果。天兽令可以交易。"),
                    crate::tr!("神兽每秒自动恢复10点生命，战斗中也有效，宠物死亡不会复活。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("坐骑"),
                lines: vec![
                    crate::tr!("坐骑升阶1~10：灵兽使者处用坐骑灵羽，共需147根；10阶生命+1000、攻击+100、防御+120，并显示特效。"),
                    crate::tr!("坐骑升级50→60→70→80→90：欧冶子处，升级宝石4/5/10/15（宝器精致、仙器无瑕、神器完美）与坐骑灵羽10/20/40/60，另补差价。"),
                    crate::tr!("释 雷霆→灵风→锦簇→烨火→天灵焰；儒 乱羽→金华→青黛→风火→云晶雀；道 幻象→耀仙→御天→逐仙→化神剑。"),
                    crate::tr!("坐骑与装备一样可以强化和镶嵌宝石；稀有首领掉的坐骑带特殊属性，升级后也保留。"),
                ],
            },
            GuideSection {
                heading: crate::tr!("材料"),
                lines: vec![
                    crate::tr!("灵兽谷产兽魂石与单宠灵泉露，御风台产坐骑灵羽与无瑕升级宝石；坐骑达到3、6阶开启御风台困难、噩梦。"),
                ],
            },
        ],
    }
}
