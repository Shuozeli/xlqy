//! Deterministic XLQY 3.0 Desktop & Web WASM UI snapshot tests.
//!
//! Compares exact rendered/formatted contract lines against
//! `tests/snapshots/v3_ui_contract.snap`.

use xlqy_core::v3_ui::{
    classify_bag_item, click_chat_coord, format_money_zh, format_remaining_duration_zh,
    money_tier_rgb, parse_chat_coords, preview_bag_filter_counts, stall_price_input_readout,
    UiChatCoordClickResult, UiEquipFilterRule, V3FeatureVisibility, V3ItemCategory,
};
use xlqy_core::world::ItemInstance;
use xlqy_core::ItemKind;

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

    let bag = vec![
        ItemInstance {
            i: 0,
            name: "青铜神胚剑".into(),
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
            name: "废铁剑".into(),
            equippable: true,
            equip_slot: 6,
            item_class: 0,
            ..Default::default()
        },
        ItemInstance {
            i: 2,
            name: "天兽令".into(),
            qty: 12,
            ..Default::default()
        },
        ItemInstance {
            i: 3,
            name: "一级矿藏".into(),
            qty: 180,
            ..Default::default()
        },
    ];
    let (kept, recycled) =
        preview_bag_filter_counts(&bag, &[], &UiEquipFilterRule::preset_keep_immortal_plus());
    lines.push(format!("equip_filter: kept={kept} recycled={recycled}"));

    let tokens: Vec<_> = bag
        .iter()
        .filter(|it| {
            classify_bag_item(&it.name, ItemKind::Unknown) == V3ItemCategory::ScrollsTokens
                && it.name.contains("天兽")
        })
        .collect();
    lines.push(format!(
        "item_search: count={} name={} qty={}",
        tokens.len(),
        tokens[0].name,
        tokens[0].qty
    ));

    let coords = parse_chat_coords("【世界Boss】「武当魔尊」刷新于 [武当山 (1280, 960)]！");
    let same_map = click_chat_coord("武当山", &coords[0]);
    let other_map = click_chat_coord("杭州城", &coords[0]);
    lines.push(format!("coord_same_map: {:?}", same_map));
    assert!(matches!(same_map, UiChatCoordClickResult::WalkTo { x: 1280, y: 960 }));
    lines.push(format!("coord_other_map: {:?}", other_map));

    let actual = lines.join("\n") + "\n";
    let expected = include_str!("snapshots/v3_ui_contract.snap");
    assert_eq!(actual, expected, "v3 UI snapshot drifted");
}
