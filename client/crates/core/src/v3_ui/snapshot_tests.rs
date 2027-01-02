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

    assert_eq!(stall_price_input_readout("150000000"), "1亿5000万 钱");
    assert_eq!(stall_price_input_readout("300000"), "30万 钱");
    assert_eq!(money_tier_rgb(150_000_000), [255, 143, 61]);
    assert_eq!(format_remaining_duration_zh(82_800), "剩余 23小时0分");
}

#[test]
fn snapshot_bag_filtering_and_chat_walk_only() {
    use crate::world::ItemInstance;
    let bag = vec![
        ItemInstance {
            i: 0,
            name: "青铜剑".into(),
            equippable: true,
            equip_slot: 6,
            item_class: 0,
            v3_innate_affixes: vec!["★ 天生：攻击吸血 +6%".into()],
            v3_enchant_label: "破军 +4%".into(),
            v3_enchant_remaining_secs: 43_200,
            ..Default::default()
        },
        ItemInstance {
            i: 1,
            name: "普通铁剑".into(),
            equippable: true,
            equip_slot: 6,
            item_class: 0,
            ..Default::default()
        },
    ];
    let rule = UiEquipFilterRule::preset_keep_immortal_plus();
    assert_eq!(preview_bag_filter_counts(&bag, &[], &rule), (1, 1));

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
