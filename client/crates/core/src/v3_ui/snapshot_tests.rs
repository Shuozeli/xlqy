use super::*;

#[test]
fn snapshot_v3_feature_visibility_and_money_formatting() {
    let vis = V3FeatureVisibility::default();
    assert!(vis.show_cash_shop);
    assert!(!vis.show_yuanbao);
    assert!(!vis.show_permanent_refine_tab);
    assert!(!vis.show_shard_direct_forge_tab);
    assert!(!vis.show_offline_afk);
    assert!(!vis.show_stall_global_search);

    assert_eq!(stall_price_input_readout("150000000"), "1亿5000万 钱（0% 交易税）");
    assert_eq!(stall_price_input_readout("300000"), "30万 钱（0% 交易税）");
    assert_eq!(money_tier_rgb(150_000_000), [255, 143, 61]);
    assert_eq!(format_remaining_duration_zh(82_800), "剩余 23小时0分");
}

#[test]
fn snapshot_infinite_bag_filtering_and_chat_walk_only() {
    let equips = vec![
        UiEquipEntry {
            item_uid: 1,
            name: "青铜剑".into(),
            slot_kind: 7,
            tier: 0,
            level: 50,
            enhance_stars: 0,
            affixes: vec![UiAffixLine {
                id: "lifesteal".into(),
                label: "攻击吸血".into(),
                value: 6,
                unit: "%".into(),
                is_gold: true,
            }],
            enchant_label: Some("破军 +4%".into()),
            enchant_remaining_secs: 43_200,
        },
        UiEquipEntry {
            item_uid: 2,
            name: "普通铁剑".into(),
            slot_kind: 7,
            tier: 0,
            level: 50,
            enhance_stars: 0,
            affixes: vec![],
            enchant_label: None,
            enchant_remaining_secs: 0,
        },
    ];
    let filter = UiEquipFilterState {
        min_gold_affixes: 1,
        only_enchanted: true,
        ..Default::default()
    };
    let filtered = filter_equip_entries(&equips, &filter);
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].item_uid, 1);

    let coords = parse_chat_coords("【世界Boss】「武当魔尊」刷新于 [武当山 (1280, 960)]！");
    assert_eq!(coords.len(), 1);
    assert_eq!(click_chat_coord("武当山", &coords[0]), UiChatCoordClickResult::WalkTo { x: 1280, y: 960 });
    assert!(matches!(click_chat_coord("杭州城", &coords[0]), UiChatCoordClickResult::UseLandScrollHint(_)));
}

#[test]
fn classify_bag_item_covers_equipment_and_all_item_categories_without_cosmetics() {
    use crate::ItemKind;
    assert_eq!(classify_bag_item("幽冥剑", ItemKind::Weapon), V3ItemCategory::Equipment);
    assert_eq!(classify_bag_item("龙麟圣铠", ItemKind::Cloth), V3ItemCategory::Equipment);
    assert_eq!(classify_bag_item("启缘银戒", ItemKind::Ring), V3ItemCategory::Equipment);
    assert_eq!(classify_bag_item("一级矿藏", ItemKind::Material), V3ItemCategory::Materials);
    assert_eq!(classify_bag_item("妖骨", ItemKind::Obj), V3ItemCategory::Materials);
    assert_eq!(classify_bag_item("强化宝石", ItemKind::Gem), V3ItemCategory::GemsTalismans);
    assert_eq!(classify_bag_item("神器碎片", ItemKind::Obj), V3ItemCategory::GemsTalismans);
    assert_eq!(classify_bag_item("血灵丹", ItemKind::Food), V3ItemCategory::Potions);
    assert_eq!(classify_bag_item("经验丹", ItemKind::Obj), V3ItemCategory::Potions);
    assert_eq!(classify_bag_item("土地卷轴", ItemKind::Obj), V3ItemCategory::ScrollsTokens);
    assert_eq!(classify_bag_item("天兽令", ItemKind::Obj), V3ItemCategory::ScrollsTokens);
    assert_eq!(classify_bag_item("仙灵兽", ItemKind::Pet), V3ItemCategory::PetsMounts);
    assert_eq!(classify_bag_item("化神剑", ItemKind::Mount), V3ItemCategory::PetsMounts);
    assert_eq!(classify_bag_item("良缘的书信", ItemKind::Task), V3ItemCategory::QuestItems);
    assert_eq!(classify_bag_item("特制鞭炮", ItemKind::Obj), V3ItemCategory::Misc);
    for tab in V3ItemCategory::ALL_TABS {
        assert!(!tab.label().contains("外观"), "no cosmetics tab allowed");
        assert!(!tab.short_label().contains("外观"), "no cosmetics short label allowed");
    }
}
