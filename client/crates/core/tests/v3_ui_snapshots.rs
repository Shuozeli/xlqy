//! Deterministic XLQY 3.0 Desktop & Web WASM UI snapshot tests.
//!
//! Compares exact rendered/formatted contract lines against
//! `tests/snapshots/v3_ui_contract.snap`.

use xlqy_core::v3_ui::{
    click_chat_coord, filter_equip_entries, filter_stack_entries, format_money_zh,
    format_remaining_duration_zh, money_tier_rgb, parse_chat_coords, stall_price_input_readout,
    UiAffixLine, UiChatCoordClickResult, UiEquipEntry, UiEquipFilterState, UiStackEntry,
    V3FeatureVisibility, V3ItemCategory,
};

#[test]
fn v3_desktop_and_web_ui_contract_snapshot() {
    let vis = V3FeatureVisibility::default();
    let mut lines = Vec::new();
    lines.push(format!(
        "visibility: cash_shop={} yuanbao={} refine={} shard_forge={} offline_afk={} stall_search={}",
        vis.show_cash_shop,
        vis.show_yuanbao,
        vis.show_permanent_refine_tab,
        vis.show_shard_direct_forge_tab,
        vis.show_offline_afk,
        vis.show_stall_global_search,
    ));
    for amt in [0u64, 850, 3_500, 100_000, 300_000, 150_000_000, 3_250_000_000] {
        lines.push(format!(
            "money[{amt}]: zh={} rgb={:?}",
            format_money_zh(amt),
            money_tier_rgb(amt)
        ));
    }
    lines.push(format!("stall_readout: {}", stall_price_input_readout("150000000")));
    lines.push(format!("countdown_23h: {}", format_remaining_duration_zh(82_800)));
    lines.push(format!("countdown_7d: {}", format_remaining_duration_zh(604_800)));

    let equips = vec![
        UiEquipEntry {
            item_uid: 101,
            name: "青铜神胚剑".into(),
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
            item_uid: 102,
            name: "废铁剑".into(),
            slot_kind: 7,
            tier: 0,
            level: 50,
            enhance_stars: 0,
            affixes: vec![],
            enchant_label: None,
            enchant_remaining_secs: 0,
        },
    ];
    let kept = filter_equip_entries(
        &equips,
        &UiEquipFilterState {
            min_gold_affixes: 1,
            only_enchanted: true,
            ..Default::default()
        },
    );
    lines.push(format!(
        "equip_filter: kept={} first_uid={} first_name={}",
        kept.len(),
        kept[0].item_uid,
        kept[0].name
    ));

    let items = vec![
        UiStackEntry {
            item_uid: 201,
            name: "天兽令".into(),
            category: V3ItemCategory::ScrollsTokens,
            quantity: 12,
            pet_spring_remaining_secs: 0,
            mount_affixes: vec![],
        },
        UiStackEntry {
            item_uid: 202,
            name: "一级矿藏".into(),
            category: V3ItemCategory::Materials,
            quantity: 180,
            pet_spring_remaining_secs: 0,
            mount_affixes: vec![],
        },
    ];
    let tokens = filter_stack_entries(&items, V3ItemCategory::ScrollsTokens, "天兽");
    lines.push(format!(
        "item_search: count={} name={} qty={}",
        tokens.len(),
        tokens[0].name,
        tokens[0].quantity
    ));

    let coords = parse_chat_coords("【世界Boss】「武当魔尊」刷新于 [武当山 (1280, 960)]！");
    let same_map = click_chat_coord("武当山", &coords[0]);
    let other_map = click_chat_coord("杭州城", &coords[0]);
    lines.push(format!(
        "coord_same_map: {:?}",
        same_map
    ));
    assert!(matches!(same_map, UiChatCoordClickResult::WalkTo { x: 1280, y: 960 }));
    lines.push(format!("coord_other_map: {:?}", other_map));

    let actual = lines.join("\n") + "\n";
    let expected = include_str!("snapshots/v3_ui_contract.snap");
    assert_eq!(actual, expected, "v3 UI snapshot drifted");
}
