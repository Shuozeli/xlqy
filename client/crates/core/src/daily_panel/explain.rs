//! 说明 pages of the 每日日常 panel, written from the server rules
//! (checked 2026-12-11):
//!
//! - 强化 (equipment and pets alike): `crafting::enhance_source_equipment`
//!   and the `data/items/crafting` declaration (强化宝石 + 钱 + 元神 per try, a
//!   failure drops stars but never breaks the item, 16-star hard cap, class
//!   caps 法器3/宝器5/仙器7/神器16, 强化幸运符 +10%, 强化保护, 强化灵符,
//!   `equipment_progression::enhance_pity`); every star multiplies the stats
//!   by 1.15 (`equipment::EffectiveItemStats::from_source`).
//! - 宠物资质: `pet_aptitude` of the `data/items/pet_mount_progression` declaration
//!   (兽魂石 1..15 per level, +3..+35%), `pet_mount::progression` (equipped
//!   pet, always succeeds, 活动大使 灵兽使者), `pet_mount::apply_item_bonus`
//!   (life, accuracy, dodge, attack and defence, after the stars).
//! - 灵兽谷: the `data/dungeons/trials` declaration (first floor by 资质, daily
//!   and first-clear rewards per floor, 2 reward runs a day).
//! - 仙灵兽: `starter_pack.pet` of `data/v3/economy` (level 60, 忠诚 220,
//!   +5 stars).
//!
//! Players call 宠物资质 「宠物属性强化」 (灵兽谷 stones raise the pet's stats)
//! and mix it up with 强化宝石, which adds 「+N」 stars; the second page puts
//! the two side by side.

/// One 说明 page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplainTopic {
    pub id: &'static str,
    pub title: &'static str,
    /// One-line answer shown in bold at the top of the page.
    pub lead: &'static str,
    pub lines: Vec<&'static str>,
}

/// Every page, in display order.
pub fn topics() -> Vec<ExplainTopic> {
    vec![
        ExplainTopic {
            id: "claim",
            title: crate::tr!("日常怎么领"),
            lead: crate::tr!("「今日」页就是每天要做的全部日常，能领的直接点。"),
            lines: vec![
                crate::tr!("签到和活跃宝箱：亮起「领取」就点，奖励直接进背包。"),
                crate::tr!("每日任务：5个选项选3个做。杀怪打满自动完成，材料放进背包点「交付」；每个再自选1样奖励，没选的一直留着。"),
                crate::tr!("通天塔、灵兽谷、御风台、循环任务、在线时长、定时活动都不用接取，做了就算；「前往」带你去对应的人或页面。"),
                crate::tr!("活跃度每天最多100点，20/40/60/80/100点各开一个宝箱；每个账号每天2个角色可领宝箱。"),
                crate::tr!("日常每天0点刷新，周常每周一0点刷新。任务窗口只放剧情和普通任务。"),
            ],
        },
        ExplainTopic {
            id: "enhance",
            title: crate::tr!("宠物强化与强化宝石"),
            lead: crate::tr!("灵兽谷的兽魂石加宠物资质，必定成功；强化宝石加「+N」星级，可能失败。"),
            lines: vec![
                crate::tr!("宠物属性强化就是提升宠物资质：只用兽魂石，只对宠物有效，在活动大使→灵兽使者办理，不会失败也不会倒退。"),
                crate::tr!("强化宝石：装备、坐骑、宠物都能用，每次还要钱和元神，在「神兵工坊」办理。"),
                crate::tr!("每升1星，生命、攻击、防御、命中、闪避都乘1.15（逐星叠乘）。上限：法器+3、宝器+5、仙器+7、神器+16；宠物最高+11。"),
                crate::tr!("强化失败可能掉星，但不会碎。强化幸运符成功率+10%，强化保护失败不掉星，强化灵符少掉1星；连续失败会积累保底，满了下一次必成。"),
                crate::tr!("两者可以叠加：先按星级算属性，再乘资质加成。"),
                crate::tr!("灵兽谷的单宠灵泉露也不是强化材料：它给一只宠物加1天灵泉，出战时每5秒回500点生命。"),
            ],
        },
        ExplainTopic {
            id: "aptitude",
            title: crate::tr!("宠物资质"),
            lead: crate::tr!("资质是宠物的百分比加成，1~10级，满级全部属性+35%。"),
            lines: vec![
                crate::tr!("加成作用于宠物的生命、攻击、防御、命中、闪避，在强化星级之后再乘。"),
                crate::tr!("各级累计加成：+3%、6%、9%、12%、15%、18%、22%、26%、30%、35%。"),
                crate::tr!("每升1级消耗兽魂石1、2、3、4、5、6、8、10、12、15个，升满共66个，百分之百成功。"),
                crate::tr!("在活动大使→灵兽使者里提升，只对当前出战（装备在宠物栏）的宠物生效。"),
                crate::tr!("兽魂石来自灵兽谷：每天前2次通关，每次3~6个，层数越高越多；第一次通过新的一层再得1个，每5层得3个。"),
                crate::tr!("灵兽谷每天从历史最高层附近开始，往上没有顶层；第一次去时，资质3级从第9层开始，6级从第17层开始。"),
            ],
        },
        ExplainTopic {
            id: "starter-pet",
            title: crate::tr!("新手仙灵兽+5"),
            lead: crate::tr!("新手大礼包送的仙灵兽已经强化到+5。"),
            lines: vec![
                crate::tr!("仙灵兽：60级、忠诚220（已满），强化+5，属性约为未强化时的2倍。"),
                crate::tr!("可以在「神兵工坊」的宠骑养成里继续强化，那里写着它最高能到几星。"),
                crate::tr!("还想更强就提升宠物资质：带它打灵兽谷，或在每日任务的自选奖励里选兽魂石，最多再加35%。"),
                crate::tr!("更好的宠物来自野外捕捉和天兽令，传世神兽出战时有专属效果。"),
            ],
        },
    ]
}
