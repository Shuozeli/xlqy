//! Localized UI catalog descriptors mirroring `data/v3` economy cycle rules
//! (instant 「灵气滤鼎」 purification steps, 6-track player alchemy/talisman/
//! repair-kit recipes, and T1..T5 0-money material repair rules).

#[derive(Clone, Copy)]
pub struct FilterRecipeUi {
    pub id: &'static str,
    pub family: u8, // 0=mining, 1=gathering, 2=peeling, 3=sand_condense
    pub label: &'static str,
    pub input_item: &'static str,
    pub input_count: u64,
    pub catalyst_count: u64,
    pub money_fee: u64,
    pub extra_item: Option<&'static str>,
    pub output_item: &'static str,
    pub byproduct_sand: &'static str,
    pub byproduct_count: u64,
}

#[derive(Clone)]
pub struct AlchemyRecipeUi {
    pub id: &'static str,
    pub track: u8, // 0=recovery, 1=farming, 2=combat, 3=protection, 4=talisman_pet, 5=repair_kit
    pub tier: u8,
    pub output_item: &'static str,
    pub output_count: u64,
    pub effect: &'static str,
    pub ingredients: Vec<(&'static str, u64)>,
    pub money_fee: u64,
    pub npc_price: Option<u64>,
}

#[derive(Clone, Copy)]
pub struct RepairTierUi {
    pub tier: u8,
    pub tier_label: &'static str,
    pub kit_item: &'static str,
    pub raw_summary: &'static str,
}

pub fn filter_recipes() -> [FilterRecipeUi; 16] {
    [
        FilterRecipeUi { id: "ore_1_2", family: 0, label: xlqy_core::tr!("矿石提纯 T1→T2"), input_item: xlqy_core::tr!("铁矿石"), input_count: 5, catalyst_count: 1, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("寒铁矿"), byproduct_sand: xlqy_core::tr!("凡阶灵砂"), byproduct_count: 1 },
        FilterRecipeUi { id: "ore_2_3", family: 0, label: xlqy_core::tr!("矿石提纯 T2→T3"), input_item: xlqy_core::tr!("寒铁矿"), input_count: 5, catalyst_count: 1, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("钨金矿石"), byproduct_sand: xlqy_core::tr!("灵阶灵砂"), byproduct_count: 2 },
        FilterRecipeUi { id: "ore_3_4", family: 0, label: xlqy_core::tr!("矿石提纯 T3→T4"), input_item: xlqy_core::tr!("钨金矿石"), input_count: 5, catalyst_count: 2, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("金沙矿石"), byproduct_sand: xlqy_core::tr!("宝阶灵砂"), byproduct_count: 2 },
        FilterRecipeUi { id: "ore_4_5", family: 0, label: xlqy_core::tr!("矿石提纯 T4→T5"), input_item: xlqy_core::tr!("金沙矿石"), input_count: 5, catalyst_count: 3, money_fee: 0, extra_item: Some(xlqy_core::tr!("五行精华")), output_item: xlqy_core::tr!("琥珀"), byproduct_sand: xlqy_core::tr!("仙阶灵砂"), byproduct_count: 2 },

        FilterRecipeUi { id: "herb_1_2", family: 1, label: xlqy_core::tr!("药草提纯 T1→T2"), input_item: xlqy_core::tr!("红花"), input_count: 5, catalyst_count: 1, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("灵芝"), byproduct_sand: xlqy_core::tr!("凡阶灵砂"), byproduct_count: 1 },
        FilterRecipeUi { id: "herb_2_3", family: 1, label: xlqy_core::tr!("药草提纯 T2→T3"), input_item: xlqy_core::tr!("灵芝"), input_count: 5, catalyst_count: 1, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("洛羽仙芝"), byproduct_sand: xlqy_core::tr!("灵阶灵砂"), byproduct_count: 2 },
        FilterRecipeUi { id: "herb_3_4", family: 1, label: xlqy_core::tr!("药草提纯 T3→T4"), input_item: xlqy_core::tr!("洛羽仙芝"), input_count: 5, catalyst_count: 2, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("乌蔹莓"), byproduct_sand: xlqy_core::tr!("宝阶灵砂"), byproduct_count: 2 },
        FilterRecipeUi { id: "herb_4_5", family: 1, label: xlqy_core::tr!("药草提纯 T4→T5"), input_item: xlqy_core::tr!("乌蔹莓"), input_count: 5, catalyst_count: 3, money_fee: 0, extra_item: Some(xlqy_core::tr!("五行精华")), output_item: xlqy_core::tr!("何首乌"), byproduct_sand: xlqy_core::tr!("仙阶灵砂"), byproduct_count: 2 },

        FilterRecipeUi { id: "peel_1_2", family: 2, label: xlqy_core::tr!("剥取提纯 T1→T2"), input_item: xlqy_core::tr!("兔毛"), input_count: 5, catalyst_count: 1, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("狼皮"), byproduct_sand: xlqy_core::tr!("凡阶灵砂"), byproduct_count: 1 },
        FilterRecipeUi { id: "peel_2_3", family: 2, label: xlqy_core::tr!("剥取提纯 T2→T3"), input_item: xlqy_core::tr!("狼皮"), input_count: 5, catalyst_count: 1, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("蛇胆"), byproduct_sand: xlqy_core::tr!("灵阶灵砂"), byproduct_count: 2 },
        FilterRecipeUi { id: "peel_3_4", family: 2, label: xlqy_core::tr!("剥取提纯 T3→T4"), input_item: xlqy_core::tr!("蛇胆"), input_count: 5, catalyst_count: 2, money_fee: 0, extra_item: None, output_item: xlqy_core::tr!("熊胆"), byproduct_sand: xlqy_core::tr!("宝阶灵砂"), byproduct_count: 2 },
        FilterRecipeUi { id: "peel_4_5", family: 2, label: xlqy_core::tr!("剥取提纯 T4→T5"), input_item: xlqy_core::tr!("熊胆"), input_count: 5, catalyst_count: 3, money_fee: 0, extra_item: Some(xlqy_core::tr!("五行精华")), output_item: xlqy_core::tr!("龙筋"), byproduct_sand: xlqy_core::tr!("神阶灵砂"), byproduct_count: 2 },

        FilterRecipeUi { id: "sand_1_2", family: 3, label: xlqy_core::tr!("灵砂凝炼 凡→灵"), input_item: xlqy_core::tr!("凡阶灵砂"), input_count: 5, catalyst_count: 0, money_fee: 5_000, extra_item: None, output_item: xlqy_core::tr!("灵阶灵砂"), byproduct_sand: "", byproduct_count: 0 },
        FilterRecipeUi { id: "sand_2_3", family: 3, label: xlqy_core::tr!("灵砂凝炼 灵→宝"), input_item: xlqy_core::tr!("灵阶灵砂"), input_count: 5, catalyst_count: 0, money_fee: 10_000, extra_item: None, output_item: xlqy_core::tr!("宝阶灵砂"), byproduct_sand: "", byproduct_count: 0 },
        FilterRecipeUi { id: "sand_3_4", family: 3, label: xlqy_core::tr!("灵砂凝炼 宝→仙"), input_item: xlqy_core::tr!("宝阶灵砂"), input_count: 5, catalyst_count: 0, money_fee: 20_000, extra_item: None, output_item: xlqy_core::tr!("仙阶灵砂"), byproduct_sand: "", byproduct_count: 0 },
        FilterRecipeUi { id: "sand_4_5", family: 3, label: xlqy_core::tr!("灵砂凝炼 仙→神"), input_item: xlqy_core::tr!("仙阶灵砂"), input_count: 5, catalyst_count: 0, money_fee: 40_000, extra_item: None, output_item: xlqy_core::tr!("神阶灵砂"), byproduct_sand: "", byproduct_count: 0 },
    ]
}

pub fn alchemy_recipes() -> Vec<AlchemyRecipeUi> {
    vec![
        // 0: 续航恢复
        AlchemyRecipeUi { id: "heal_t1", track: 0, tier: 1, output_item: xlqy_core::tr!("小还丹"), output_count: 5, effect: xlqy_core::tr!("瞬回 35% 气血，华东续航"), ingredients: vec![(xlqy_core::tr!("红花"), 4), (xlqy_core::tr!("泉水"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "heal_t2", track: 0, tier: 2, output_item: xlqy_core::tr!("保济丸"), output_count: 5, effect: xlqy_core::tr!("瞬回 55% 气血与 30% 法力"), ingredients: vec![(xlqy_core::tr!("灵芝"), 3), (xlqy_core::tr!("山泉水"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "heal_t3", track: 0, tier: 3, output_item: xlqy_core::tr!("回阳正气丹"), output_count: 5, effect: xlqy_core::tr!("瞬回 75% 气血 + 10秒续回"), ingredients: vec![(xlqy_core::tr!("洛羽仙芝"), 3), (xlqy_core::tr!("无根水"), 2), (xlqy_core::tr!("蛇胆"), 1)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "heal_t4", track: 0, tier: 4, output_item: xlqy_core::tr!("天山雪莲"), output_count: 6, effect: xlqy_core::tr!("全血全蓝双满（自合单颗 ~2.4万，立省 40%）"), ingredients: vec![(xlqy_core::tr!("乌蔹莓"), 4), (xlqy_core::tr!("晨露水"), 2), (xlqy_core::tr!("熊胆"), 1)], money_fee: 0, npc_price: Some(40_000) },
        AlchemyRecipeUi { id: "heal_t5", track: 0, tier: 5, output_item: xlqy_core::tr!("生生造化丹"), output_count: 2, effect: xlqy_core::tr!("全满 + 30秒每秒回血 10%"), ingredients: vec![(xlqy_core::tr!("何首乌"), 4), (xlqy_core::tr!("龙筋"), 1), (xlqy_core::tr!("炼丹真火"), 1)], money_fee: 0, npc_price: None },

        // 1: 刷宝效率
        AlchemyRecipeUi { id: "farm_t1", track: 1, tier: 1, output_item: xlqy_core::tr!("坤灵丹"), output_count: 2, effect: xlqy_core::tr!("30m 移速 +8%，跑图采矿提速"), ingredients: vec![(xlqy_core::tr!("硝石"), 4), (xlqy_core::tr!("铁矿石"), 3), (xlqy_core::tr!("红花"), 3)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "farm_t2", track: 1, tier: 2, output_item: xlqy_core::tr!("青埃散"), output_count: 2, effect: xlqy_core::tr!("30m 打怪经验 +25%"), ingredients: vec![(xlqy_core::tr!("寒铁矿"), 3), (xlqy_core::tr!("灵芝"), 3), (xlqy_core::tr!("狼皮"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "farm_t3", track: 1, tier: 3, output_item: xlqy_core::tr!("玉华丹"), output_count: 2, effect: xlqy_core::tr!("30m 击杀金钱 +20%"), ingredients: vec![(xlqy_core::tr!("钨金矿石"), 3), (xlqy_core::tr!("洛羽仙芝"), 3), (xlqy_core::tr!("炼丹真火"), 1)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "farm_t4", track: 1, tier: 4, output_item: xlqy_core::tr!("益元丹"), output_count: 2, effect: xlqy_core::tr!("30m 装备掉率 +12%，潮汐必囤"), ingredients: vec![(xlqy_core::tr!("金沙矿石"), 3), (xlqy_core::tr!("乌蔹莓"), 3), (xlqy_core::tr!("五行精华"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "farm_t5", track: 1, tier: 5, output_item: xlqy_core::tr!("七彩金丹"), output_count: 1, effect: xlqy_core::tr!("30m 金词条权重 +18% + 移速 +15%"), ingredients: vec![(xlqy_core::tr!("琥珀"), 3), (xlqy_core::tr!("何首乌"), 3), (xlqy_core::tr!("龙筋"), 2), (xlqy_core::tr!("五行精华"), 3), (xlqy_core::tr!("炼丹真火"), 2)], money_fee: 0, npc_price: None },

        // 2: 战力爆发
        AlchemyRecipeUi { id: "combat_def", track: 2, tier: 4, output_item: xlqy_core::tr!("钢体丹"), output_count: 1, effect: xlqy_core::tr!("30m 物理防御翻倍"), ingredients: vec![(xlqy_core::tr!("金沙矿石"), 6), (xlqy_core::tr!("熊胆"), 4), (xlqy_core::tr!("厚甲片"), 6), (xlqy_core::tr!("炼丹真火"), 10)], money_fee: 0, npc_price: Some(1_500_000) },
        AlchemyRecipeUi { id: "combat_hp", track: 2, tier: 4, output_item: xlqy_core::tr!("强命丹"), output_count: 1, effect: xlqy_core::tr!("30m 气血上限翻倍"), ingredients: vec![(xlqy_core::tr!("乌蔹莓"), 6), (xlqy_core::tr!("熊胆"), 4), (xlqy_core::tr!("血兽皮"), 6), (xlqy_core::tr!("炼丹真火"), 12)], money_fee: 0, npc_price: Some(2_000_000) },
        AlchemyRecipeUi { id: "combat_atk", track: 2, tier: 4, output_item: xlqy_core::tr!("聚力丹"), output_count: 1, effect: xlqy_core::tr!("30m 物理攻击翻倍，抢Boss必磕"), ingredients: vec![(xlqy_core::tr!("金沙矿石"), 6), (xlqy_core::tr!("熊胆"), 5), (xlqy_core::tr!("妖骨"), 8), (xlqy_core::tr!("炼丹真火"), 15)], money_fee: 0, npc_price: Some(2_500_000) },
        AlchemyRecipeUi { id: "combat_leech", track: 2, tier: 4, output_item: xlqy_core::tr!("嗜血丹"), output_count: 1, effect: xlqy_core::tr!("30m 法攻翻倍 + 攻击吸血"), ingredients: vec![(xlqy_core::tr!("琥珀"), 4), (xlqy_core::tr!("龙筋"), 3), (xlqy_core::tr!("五行精华"), 6), (xlqy_core::tr!("炼丹真火"), 20)], money_fee: 0, npc_price: Some(3_500_000) },
        AlchemyRecipeUi { id: "combat_wuxing_t5", track: 2, tier: 5, output_item: xlqy_core::tr!("五色仙石丹"), output_count: 1, effect: xlqy_core::tr!("15m 全五行攻 +30% + 首领增伤 +15%"), ingredients: vec![(xlqy_core::tr!("琥珀"), 5), (xlqy_core::tr!("何首乌"), 5), (xlqy_core::tr!("龙筋"), 4), (xlqy_core::tr!("五行精华"), 8)], money_fee: 0, npc_price: None },

        // 3: 保命护体
        AlchemyRecipeUi { id: "protect_revive", track: 3, tier: 4, output_item: xlqy_core::tr!("还魂丹"), output_count: 2, effect: xlqy_core::tr!("战败后原地满血无损复活"), ingredients: vec![(xlqy_core::tr!("乌蔹莓"), 4), (xlqy_core::tr!("熊胆"), 2), (xlqy_core::tr!("炼丹真火"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "protect_immortal", track: 3, tier: 5, output_item: xlqy_core::tr!("免死丹"), output_count: 1, effect: xlqy_core::tr!("24h 华东/秘境免死（自合比藏珍阁省一半多）"), ingredients: vec![(xlqy_core::tr!("何首乌"), 8), (xlqy_core::tr!("龙筋"), 5), (xlqy_core::tr!("琥珀"), 5), (xlqy_core::tr!("五行精华"), 8)], money_fee: 1_200_000, npc_price: Some(5_000_000) },

        // 4: 五行与宠骑
        AlchemyRecipeUi { id: "talisman_wx_gold", track: 4, tier: 4, output_item: xlqy_core::tr!("五行金之符"), output_count: 1, effect: xlqy_core::tr!("精准定为金系五行"), ingredients: vec![(xlqy_core::tr!("金沙矿石"), 4), (xlqy_core::tr!("五行精华"), 3), (xlqy_core::tr!("滤鼎催化液"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "talisman_wx_wood", track: 4, tier: 4, output_item: xlqy_core::tr!("五行木之符"), output_count: 1, effect: xlqy_core::tr!("精准定为木系五行"), ingredients: vec![(xlqy_core::tr!("乌蔹莓"), 4), (xlqy_core::tr!("五行精华"), 3), (xlqy_core::tr!("滤鼎催化液"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "talisman_wx_water", track: 4, tier: 4, output_item: xlqy_core::tr!("五行水之符"), output_count: 1, effect: xlqy_core::tr!("精准定为水系五行"), ingredients: vec![(xlqy_core::tr!("钨金矿石"), 4), (xlqy_core::tr!("五行精华"), 3), (xlqy_core::tr!("滤鼎催化液"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "talisman_wx_fire", track: 4, tier: 4, output_item: xlqy_core::tr!("五行火之符"), output_count: 1, effect: xlqy_core::tr!("精准定为火系五行"), ingredients: vec![(xlqy_core::tr!("琥珀"), 3), (xlqy_core::tr!("五行精华"), 3), (xlqy_core::tr!("滤鼎催化液"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "talisman_wx_earth", track: 4, tier: 4, output_item: xlqy_core::tr!("五行土之符"), output_count: 1, effect: xlqy_core::tr!("精准定为土系五行"), ingredients: vec![(xlqy_core::tr!("铁矿石"), 10), (xlqy_core::tr!("五行精华"), 3), (xlqy_core::tr!("滤鼎催化液"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "pet_spring_craft", track: 4, tier: 3, output_item: xlqy_core::tr!("单宠灵泉露"), output_count: 1, effect: xlqy_core::tr!("为单宠注入 24h 绑定灵泉（随交易转移）"), ingredients: vec![(xlqy_core::tr!("洛羽仙芝"), 4), (xlqy_core::tr!("蛇胆"), 2), (xlqy_core::tr!("滤鼎催化液"), 2)], money_fee: 0, npc_price: None },

        // 5: 精工修器包（纯玩家制作，藏珍阁永不卖）
        AlchemyRecipeUi { id: "repair_kit_t1", track: 5, tier: 1, output_item: xlqy_core::tr!("粗石修器包"), output_count: 2, effect: xlqy_core::tr!("0 钱一键修满凡器耐久"), ingredients: vec![(xlqy_core::tr!("铁矿石"), 3), (xlqy_core::tr!("兔毛"), 2), (xlqy_core::tr!("凡阶灵砂"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "repair_kit_t2", track: 5, tier: 2, output_item: xlqy_core::tr!("玄铁修器包"), output_count: 2, effect: xlqy_core::tr!("0 钱一键修满法器耐久"), ingredients: vec![(xlqy_core::tr!("寒铁矿"), 3), (xlqy_core::tr!("狼皮"), 2), (xlqy_core::tr!("灵阶灵砂"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "repair_kit_t3", track: 5, tier: 3, output_item: xlqy_core::tr!("钨金修器包"), output_count: 2, effect: xlqy_core::tr!("0 钱一键修满宝器耐久"), ingredients: vec![(xlqy_core::tr!("钨金矿石"), 3), (xlqy_core::tr!("蛇胆"), 2), (xlqy_core::tr!("宝阶灵砂"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "repair_kit_t4", track: 5, tier: 4, output_item: xlqy_core::tr!("仙玉修器包"), output_count: 2, effect: xlqy_core::tr!("0 钱一键修满仙器耐久"), ingredients: vec![(xlqy_core::tr!("金沙矿石"), 3), (xlqy_core::tr!("熊胆"), 2), (xlqy_core::tr!("仙阶灵砂"), 2)], money_fee: 0, npc_price: None },
        AlchemyRecipeUi { id: "repair_kit_t5", track: 5, tier: 5, output_item: xlqy_core::tr!("补天修器包"), output_count: 2, effect: xlqy_core::tr!("0 钱一键修满神器耐久，华中刚需"), ingredients: vec![(xlqy_core::tr!("琥珀"), 3), (xlqy_core::tr!("龙筋"), 2), (xlqy_core::tr!("神阶灵砂"), 3)], money_fee: 0, npc_price: None },
    ]
}

pub fn repair_tiers() -> [RepairTierUi; 5] {
    [
        RepairTierUi { tier: 0, tier_label: xlqy_core::tr!("凡器 (T1)"), kit_item: xlqy_core::tr!("粗石修器包"), raw_summary: xlqy_core::tr!("铁矿石×2 + 兔毛×1 + 凡阶灵砂×1") },
        RepairTierUi { tier: 1, tier_label: xlqy_core::tr!("法器 (T2)"), kit_item: xlqy_core::tr!("玄铁修器包"), raw_summary: xlqy_core::tr!("寒铁矿×2 + 狼皮×1 + 灵阶灵砂×1") },
        RepairTierUi { tier: 2, tier_label: xlqy_core::tr!("宝器 (T3)"), kit_item: xlqy_core::tr!("钨金修器包"), raw_summary: xlqy_core::tr!("钨金矿石×2 + 蛇胆×1 + 宝阶灵砂×1") },
        RepairTierUi { tier: 3, tier_label: xlqy_core::tr!("仙器 (T4)"), kit_item: xlqy_core::tr!("仙玉修器包"), raw_summary: xlqy_core::tr!("金沙矿石×2 + 熊胆×1 + 仙阶灵砂×1") },
        RepairTierUi { tier: 4, tier_label: xlqy_core::tr!("神器 (T5)"), kit_item: xlqy_core::tr!("补天修器包"), raw_summary: xlqy_core::tr!("琥珀×2 + 龙筋×1 + 神阶灵砂×2") },
    ]
}
