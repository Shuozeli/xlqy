#![cfg(test)]
use super::*;
use bevy_egui::egui;
use xlqy_core::v3_ui::V3BagTab;
use xlqy_core::{
    ItemDef, ItemInstance, ItemKind, ItemMenuState, SlotRef, UiModel, WindowId, WindowState,
    WorldSnapshot,
};
use xlqy_testkit::UiRenderTree;

fn world() -> WorldSnapshot {
    WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/bagged".into(),
            name: "玄铁剑".into(),
            kind: ItemKind::Weapon,
            ..Default::default()
        }]
        .into(),
        bag: vec![ItemInstance {
            i: 0,
            definition_id: "item/bagged".into(),
            name: "玄铁剑".into(),
            qty: 1,
            ..Default::default()
        }],
        ..Default::default()
    }
}

fn model(menu_open: bool, world: &WorldSnapshot) -> UiModel {
    let mut model = UiModel::default();
    model.windows.insert(
        WindowId::Inventory,
        WindowState {
            open: true,
            ..Default::default()
        },
    );
    model.z_order.push(WindowId::Inventory);
    if menu_open {
        let item = xlqy_core::slot_occupant(world, SlotRef::Bag(0)).expect("bag item");
        model.item_menu = Some(ItemMenuState {
            slot: SlotRef::Bag(0),
            item,
            anchor_x: 400,
            anchor_y: 300,
        });
    }
    model
}

fn render_inventory(
    world: &WorldSnapshot,
    assets: &ScreenAssets,
    v3: &mut V3HudState,
) -> UiRenderTree {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view = xlqy_core::build_view(&model(false, world), world);
    let inventory = view.inventory.as_ref().expect("inventory view");
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            view::draw(ui, &mut frame, assets, world, inventory, false, v3);
        },
    );
    trace
}

#[test]
fn v3_icon_first_inventory_defaults_to_equipment_tab_with_hover_tooltips() {
    let assets = ScreenAssets::default();
    let mut world = world();
    world.char.gold = 125_300;
    std::sync::Arc::make_mut(&mut world.item_defs)[0].visual_asset_id =
        "ui/items/test-bag-icon.png".into();

    // 1. Default tab MUST be Equipment Bag (装备背包), immediately showing native/v3 equipment!
    let mut v3 = V3HudState::default();
    assert_eq!(v3.active_bag_tab, V3BagTab::Equipment);
    let eq_trace = render_inventory(&world, &assets, &mut v3);

    for id in [
        "window.Inventory",
        "window.Inventory.close",
        "inventory.gold",
        "inventory.vending",
        "inventory.lock",
        "inventory.secret_realm",
        "inventory.tab.equips",
        "inventory.tab.items",
        "inventory.equip.only_enchanted",
        "inventory.equip.filter_toggle",
        "inventory.equip.recycle_all",
        // Native weapon in world.bag[0] is immediately visible right inside Equipment Bag!
        "inventory.bag.0",
        "inventory.bag.0.icon",
    ] {
        assert!(
            eq_trace.nodes.iter().any(|n| n.id == id),
            "missing default equipment tab semantic node {id}"
        );
    }
    assert!(
        !eq_trace.nodes.iter().any(|n| n.id == "inventory.sort"),
        "infinite bag is always auto-sorted and must not render retired 整理 button"
    );

    // Collapsible 寻道大千 filter drawer stays hidden until toggled open (zero clutter by default)
    assert!(!eq_trace.nodes.iter().any(|n| n.id == "inventory.filter.tier"));
    v3.equip_filter_open = true;
    let eq_filter_trace = render_inventory(&world, &assets, &mut v3);
    for id in [
        "inventory.filter.tier",
        "inventory.filter.affix",
        "inventory.filter.gold",
        "inventory.equip.save_filter",
    ] {
        assert!(
            eq_filter_trace.nodes.iter().any(|n| n.id == id),
            "missing expanded 寻道大千 filter node {id}"
        );
    }

    // 2. Switch to Items tab and verify all 8 icon category buttons & native bag icon
    v3.active_bag_tab = V3BagTab::Items;
    let items_trace = render_inventory(&world, &assets, &mut v3);
    for id in [
        "inventory.cat.0",
        "inventory.cat.7",
        "inventory.bag.0",
        "inventory.bag.0.icon",
    ] {
        assert!(
            items_trace.nodes.iter().any(|n| n.id == id),
            "missing items tab semantic node {id}"
        );
    }

    let icon = items_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.bag.0.icon")
        .expect("bag item icon");
    assert!(icon.components.image_present);
    assert!(icon.components.image_path.is_some());

    // 3. Hovering an icon-only action button displays its Chinese hover tooltip card!
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view = xlqy_core::build_view(&model(false, &world), &world);
    let inventory = view.inventory.as_ref().expect("inventory view");
    let stall_center = egui::pos2(
        layout::VENDING.0 + layout::VENDING.2 * 0.5,
        layout::VENDING.1 + layout::VENDING.3 * 0.5,
    );
    let mut hover_trace = UiRenderTree::default();
    let mut hover_events = Vec::new();
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![egui::Event::PointerMoved(stall_center)],
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut hover_events, &mut hover_trace);
            view::draw(ui, &mut frame, &assets, &world, inventory, false, &mut v3);
        },
    );
    let hover_card = hover_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.hover_card")
        .expect("hovering stall icon button must render hover tooltip card");
    assert!(
        hover_card.paint.iter().any(|p| matches!(
            p,
            xlqy_testkit::UiPaintTrace::Text { value, .. } if value.contains("摆摊")
        )),
        "stall hover card must explain 摆摊"
    );

    // Must never overlap left-docked Shop/Storage/Character panels (x = 0..320)
    const LEFT_DOCK_RIGHT: f32 = 320.0;
    assert!(
        layout::WINDOW.0 >= LEFT_DOCK_RIGHT,
        "Inventory left ({}) must stay clear of 320px left-docked panels",
        layout::WINDOW.0
    );
    assert!(
        layout::WINDOW.0 + layout::WINDOW.2 <= 800.0,
        "Inventory right ({}) must fit inside 800px logical viewport",
        layout::WINDOW.0 + layout::WINDOW.2
    );
}

#[test]
fn the_open_item_menu_suppresses_the_bag_hint_without_stopping_the_hover() {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = world();
    let slot = layout::bag(0);
    let center = egui::pos2(slot.0 + slot.2 * 0.5, slot.1 + slot.3 * 0.5);

    let run = |menu_open: bool| {
        let view = xlqy_core::build_view(&model(menu_open, &world), &world);
        let inventory = view.inventory.as_ref().expect("inventory view");
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let mut v3 = V3HudState::default();
        v3.active_bag_tab = V3BagTab::Items;
        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: vec![egui::Event::PointerMoved(center)],
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                view::draw(
                    ui,
                    &mut frame,
                    &ScreenAssets::default(),
                    &world,
                    inventory,
                    menu_open,
                    &mut v3,
                );
            },
        );
        trace
    };

    assert!(
        run(false).nodes.iter().any(|n| n.id == "inventory.tooltip"),
        "hovering a bag item shows its hint when the menu is closed"
    );
    assert!(
        !run(true).nodes.iter().any(|n| n.id == "inventory.tooltip"),
        "the open item menu suppresses the bag hint"
    );
}

#[test]
fn dense_multi_page_bag_filters_and_counts_all_seven_categories_and_keyword() {
    use xlqy_core::v3_ui::V3ItemCategory;

    // Seed 70 items spanning 3 full native bag pages across all 7 categories!
    let mut defs = Vec::new();
    let mut bag = Vec::new();
    let specs: [(&str, ItemKind, usize, V3ItemCategory); 7] = [
        ("一级矿藏", ItemKind::Material, 12, V3ItemCategory::Materials),
        ("强化宝石", ItemKind::Gem, 10, V3ItemCategory::GemsTalismans),
        ("血灵丹", ItemKind::Food, 10, V3ItemCategory::Potions),
        ("土地卷轴", ItemKind::Obj, 10, V3ItemCategory::ScrollsTokens),
        ("特制鞭炮", ItemKind::Obj, 8, V3ItemCategory::CosmeticsMisc),
        ("冬之仙子", ItemKind::Pet, 10, V3ItemCategory::PetsMounts),
        ("良缘的书信", ItemKind::Task, 10, V3ItemCategory::QuestItems),
    ];
    let mut slot_idx = 0i64;
    let mut slots_by_cat: std::collections::HashMap<V3ItemCategory, Vec<i64>> =
        std::collections::HashMap::new();
    for (base_name, kind, count, cat) in specs {
        for n in 0..count {
            let def_id = format!("item/{base_name}/{n}");
            let name = format!("{base_name}{}", n + 1);
            defs.push(ItemDef {
                definition_id: def_id.clone(),
                name: name.clone(),
                kind,
                visual_asset_id: "ui/items/test-bag-icon.png".into(),
                ..Default::default()
            });
            bag.push(ItemInstance {
                i: slot_idx,
                definition_id: def_id,
                name,
                qty: (n as i64) + 1,
                ..Default::default()
            });
            slots_by_cat.entry(cat).or_default().push(slot_idx);
            slot_idx += 1;
        }
    }
    let world = WorldSnapshot {
        item_defs: defs.into(),
        bag,
        ..Default::default()
    };
    let assets = ScreenAssets::default();

    // 1. Switch to Items tab and verify live per-category icon badge counts (`70`, `12`, ..., `10`)
    let mut v3 = V3HudState::default();
    v3.active_bag_tab = V3BagTab::Items;
    let trace_all = render_inventory(&world, &assets, &mut v3);
    let text_of = |trace: &UiRenderTree, id: &str| -> String {
        trace
            .nodes
            .iter()
            .find(|n| n.id == id)
            .and_then(|n| {
                n.paint.iter().find_map(|p| match p {
                    xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.clone()),
                    _ => None,
                })
            })
            .unwrap_or_default()
    };
    assert_eq!(text_of(&trace_all, "inventory.cat.0"), "全部 70");
    assert_eq!(text_of(&trace_all, "inventory.cat.1"), "材料 12");
    assert_eq!(text_of(&trace_all, "inventory.cat.2"), "宝石 10");
    assert_eq!(text_of(&trace_all, "inventory.cat.3"), "丹药 10");
    assert_eq!(text_of(&trace_all, "inventory.cat.4"), "卷轴 10");
    assert_eq!(text_of(&trace_all, "inventory.cat.5"), "外观 8");
    assert_eq!(text_of(&trace_all, "inventory.cat.6"), "宠骑 10");
    assert_eq!(text_of(&trace_all, "inventory.cat.7"), "任务 10");

    // 1b. Verify enlarged 15-slot (5x3, 50x50px) auto-sorted compacted pagination in All mode
    //     shows ALL 70 items across 5 pages (15 + 15 + 15 + 15 + 10) with zero holes and zero duplicates.
    let mut seen_all: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for (page, expected_len) in [(0usize, 15usize), (1, 15), (2, 15), (3, 15), (4, 10)] {
        v3.item_category = V3ItemCategory::All;
        v3.item_keyword.clear();
        v3.item_bag_page = page;
        let tr_p = render_inventory(&world, &assets, &mut v3);
        let page_slots: Vec<i64> = tr_p
            .nodes
            .iter()
            .filter_map(|n| n.id.strip_prefix("inventory.bag."))
            .filter(|suffix| !suffix.contains('.'))
            .filter_map(|s| s.parse::<i64>().ok())
            .collect();
        assert_eq!(
            page_slots.len(),
            expected_len,
            "page {page} must show exact compacted count {expected_len}"
        );
        for slot_idx in page_slots {
            assert!(
                seen_all.insert(slot_idx),
                "duplicate slot {slot_idx} appeared across pages"
            );
        }
    }
    assert_eq!(seen_all.len(), 70, "all 70 items must be reachable across 5 compacted pages");
    // Verify enlarged icon geometry (50x50 item bag slots, 34x34 paper-doll slots)
    assert!((layout::bag(0).2 - 50.0).abs() < 0.01, "item bag icon must be enlarged to 50px");
    assert!((layout::bag(0).3 - 50.0).abs() < 0.01, "item bag icon must be enlarged to 50px");
    assert!((layout::EQUIP_SLOT_SIZE - 34.0).abs() < 0.01, "paper-doll slot must be enlarged to 34px");
    v3.item_bag_page = 0;

    // 2. Switch across EVERY category (including QuestItems located on page 3, slots 60..70!)
    //    and assert matching slots compact directly into the visible 6x4 grid with ZERO leakage.
    for (_, _, expected_count, cat) in specs {
        v3.item_category = cat;
        v3.item_keyword.clear();
        let tr = render_inventory(&world, &assets, &mut v3);
        let visible_bag_slots: Vec<i64> = tr
            .nodes
            .iter()
            .filter_map(|n| n.id.strip_prefix("inventory.bag."))
            .filter(|suffix| !suffix.contains('.'))
            .filter_map(|s| s.parse::<i64>().ok())
            .collect();
        assert_eq!(
            visible_bag_slots.len(),
            expected_count,
            "category {cat:?} should compact exactly {expected_count} matching items"
        );
        let expected_set = &slots_by_cat[&cat];
        for s in &visible_bag_slots {
            assert!(
                expected_set.contains(s),
                "unexpected slot {s} leaked into category {cat:?}"
            );
        }
    }

    // 3. Keyword search across all 3 pages (`冬之仙子10` on page 3 -> compacts to 1 exact slot!)
    v3.item_category = V3ItemCategory::All;
    v3.item_keyword = "冬之仙子10".into();
    let tr_kw = render_inventory(&world, &assets, &mut v3);
    let kw_slots: Vec<&str> = tr_kw
        .nodes
        .iter()
        .filter(|n| n.id.starts_with("inventory.bag.") && !n.id.ends_with(".icon"))
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(kw_slots, vec!["inventory.bag.59"]);
}

#[test]
fn paper_doll_matches_original_four_column_positions_and_text_controls_have_zero_overlap() {
    use xlqy_core::EquipSlot;

    let pos = |target: EquipSlot| -> (f32, f32, &'static str) {
        layout::EQUIPMENT
            .iter()
            .find(|(_, _, s)| *s == target)
            .map(|(x, y, s)| (*x, *y, layout::equip_slot_label(*s)))
            .expect("missing equip slot")
    };

    let (pet_x, pet_y, pet_lbl) = pos(EquipSlot::Pet);
    let (mount_x, mount_y, mount_lbl) = pos(EquipSlot::Mount);
    let (weapon_x, weapon_y, weapon_lbl) = pos(EquipSlot::Weapon);
    let (robe_x, robe_y, robe_lbl) = pos(EquipSlot::Robe);
    let (foot_x, foot_y, foot_lbl) = pos(EquipSlot::Foot);
    let (head_x, head_y, head_lbl) = pos(EquipSlot::Head);
    let (body_x, body_y, body_lbl) = pos(EquipSlot::Body);
    let (wrist_x, wrist_y, wrist_lbl) = pos(EquipSlot::Wrist);
    let (r1_x, r1_y, _) = pos(EquipSlot::Ring1);
    let (r2_x, r2_y, _) = pos(EquipSlot::Ring2);

    // Exact original panel-inventory_f000.png column order & labels:
    // Col 0: 宠物 above 坐骑
    assert_eq!(pet_lbl, "宠物");
    assert_eq!(mount_lbl, "坐骑");
    assert_eq!(pet_x, mount_x);
    assert!(pet_y < mount_y);
    // Col 1: 武器 above 衣服 above 靴子
    assert_eq!(weapon_lbl, "武器");
    assert_eq!(robe_lbl, "衣服");
    assert_eq!(foot_lbl, "靴子");
    assert_eq!(weapon_x, robe_x);
    assert_eq!(robe_x, foot_x);
    assert!(pet_x < weapon_x);
    assert!(weapon_y < robe_y && robe_y < foot_y);
    // Col 2: 头盔 above 项链 above 护腕
    assert_eq!(head_lbl, "头盔");
    assert_eq!(body_lbl, "项链");
    assert_eq!(wrist_lbl, "护腕");
    assert_eq!(head_x, body_x);
    assert_eq!(body_x, wrist_x);
    assert!(weapon_x < head_x);
    assert_eq!(head_y, weapon_y);
    assert_eq!(body_y, robe_y);
    assert_eq!(wrist_y, foot_y);
    // Col 3: 戒指1 above 戒指2, staggered cleanly like Pet/Mount
    assert_eq!(r1_x, r2_x);
    assert!(head_x < r1_x);
    assert_eq!(r1_y, pet_y);
    assert_eq!(r2_y, mount_y);
    // Zero overlap across all 10 enlarged equipment slots (34x34 each)
    let esz = layout::EQUIP_SLOT_SIZE;
    for i in 0..layout::EQUIPMENT.len() {
        for j in (i + 1)..layout::EQUIPMENT.len() {
            let (ax, ay, _) = layout::EQUIPMENT[i];
            let (bx, by, _) = layout::EQUIPMENT[j];
            let overlap = ax < bx + esz && bx < ax + esz && ay < by + esz && by < ay + esz;
            assert!(!overlap, "equip slots {i} and {j} overlap");
        }
    }

    // Verify all primary text buttons render Chinese text & have zero overlap
    let assets = ScreenAssets::default();
    let world = world();
    let mut v3 = V3HudState::default();
    v3.equip_filter_open = true;
    let eq_trace = render_inventory(&world, &assets, &mut v3);
    let text_of = |trace: &UiRenderTree, id: &str| -> String {
        trace
            .nodes
            .iter()
            .find(|n| n.id == id)
            .and_then(|n| {
                n.paint.iter().find_map(|p| match p {
                    xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.clone()),
                    _ => None,
                })
            })
            .unwrap_or_default()
    };
    assert_eq!(text_of(&eq_trace, "inventory.vending"), "摆摊");
    assert_eq!(text_of(&eq_trace, "inventory.lock"), "加锁");
    assert!(!eq_trace.nodes.iter().any(|n| n.id == "inventory.sort"));
    assert_eq!(text_of(&eq_trace, "inventory.secret_realm"), "秘境卷轴");
    assert!(text_of(&eq_trace, "inventory.tab.equips").contains("装备背包"));
    assert!(text_of(&eq_trace, "inventory.tab.items").contains("物品背包"));
    assert_eq!(text_of(&eq_trace, "inventory.equip.only_enchanted"), "仅附魔");
    assert_eq!(text_of(&eq_trace, "inventory.equip.filter_toggle"), "滤装");
    assert_eq!(text_of(&eq_trace, "inventory.equip.recycle_all"), "一键回收");
    assert_eq!(text_of(&eq_trace, "inventory.equip.save_filter"), "保存规则");
    assert_eq!(text_of(&eq_trace, "inventory.equip.7"), "武器");
    assert_eq!(text_of(&eq_trace, "inventory.equip.9"), "宠物");
    assert_eq!(text_of(&eq_trace, "inventory.equip.8"), "坐骑");

    // Also verify zero button overlap on both Equipment (expanded) and Items tabs!
    let check_no_btn_overlap = |trace: &UiRenderTree, label: &str| {
        let btns: Vec<_> = trace
            .nodes
            .iter()
            .filter(|n| n.kind == xlqy_testkit::UiNodeKind::Button && n.rect.is_some())
            .collect();
        for i in 0..btns.len() {
            for j in (i + 1)..btns.len() {
                let a = btns[i].rect.unwrap();
                let b = btns[j].rect.unwrap();
                let overlap = a.x < b.x + b.width
                    && a.x + a.width > b.x
                    && a.y < b.y + b.height
                    && a.y + a.height > b.y;
                assert!(
                    !overlap,
                    "[{label}] buttons {} and {} overlap: {:?} vs {:?}",
                    btns[i].id,
                    btns[j].id,
                    a,
                    b
                );
            }
        }
    };
    check_no_btn_overlap(&eq_trace, "equips_expanded");
    v3.active_bag_tab = V3BagTab::Items;
    let items_trace = render_inventory(&world, &assets, &mut v3);
    check_no_btn_overlap(&items_trace, "items");

    // Optional software-rendered visual preview PNG export for human/agent inspection
    if let Ok(out_dir) = std::env::var("XLQY_PREVIEW_DIR") {
        use crate::screen_ui::activity_hub::snapshot_tests::EguiSoftwareRenderer;
        use xlqy_core::v3_ui::{UiAffixLine, UiEquipEntry, UiStackEntry, V3ItemCategory, V3LiveState};

        let mut prev_world = world.clone();
        prev_world.char.gold = 538_000_000;
        let sample_state = V3LiveState {
            equips: vec![
                UiEquipEntry {
                    item_uid: 1001,
                    name: "龙渊青锋剑".into(),
                    slot_kind: 7,
                    tier: 4,
                    affixes: vec![
                        UiAffixLine { id: "atk".into(), label: "攻击百分比".into(), value: 12, unit: "%".into(), is_gold: true },
                        UiAffixLine { id: "ls".into(), label: "攻击吸血".into(), value: 6, unit: "%".into(), is_gold: true },
                    ],
                    enchant_label: Some("破军（攻/暴）".into()),
                    enchant_remaining_secs: 82_000,
                },
                UiEquipEntry {
                    item_uid: 1002,
                    name: "赤焰凡铁刃".into(),
                    slot_kind: 7,
                    tier: 0,
                    affixes: vec![
                        UiAffixLine { id: "atk".into(), label: "攻击百分比".into(), value: 11, unit: "%".into(), is_gold: true },
                    ],
                    enchant_label: None,
                    enchant_remaining_secs: 0,
                },
                UiEquipEntry {
                    item_uid: 1003,
                    name: "太虚灵玉佩".into(),
                    slot_kind: 4,
                    tier: 3,
                    affixes: vec![
                        UiAffixLine { id: "hp".into(), label: "每秒回血".into(), value: 120, unit: "".into(), is_gold: true },
                    ],
                    enchant_label: None,
                    enchant_remaining_secs: 0,
                },
            ],
            items: vec![
                UiStackEntry { item_uid: 2001, name: "一级矿藏".into(), category: V3ItemCategory::Materials, quantity: 980, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
                UiStackEntry { item_uid: 2002, name: "神器碎片".into(), category: V3ItemCategory::GemsTalismans, quantity: 48, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
                UiStackEntry { item_uid: 2003, name: "免死丹".into(), category: V3ItemCategory::Potions, quantity: 2, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
                UiStackEntry { item_uid: 2004, name: "天兽令".into(), category: V3ItemCategory::ScrollsTokens, quantity: 28, pet_spring_remaining_secs: 0, mount_affixes: vec![] },
                UiStackEntry { item_uid: 2005, name: "冬之仙子".into(), category: V3ItemCategory::PetsMounts, quantity: 1, pet_spring_remaining_secs: 500_000, mount_affixes: vec![] },
            ],
            ..Default::default()
        };
        crate::runtime::inbox::v3::set_for_test(sample_state);

        let mut renderer = EguiSoftwareRenderer::new();
        let view_model = xlqy_core::build_view(&model(false, &prev_world), &prev_world);
        let inv_view = view_model.inventory.as_ref().expect("inventory view");

        for (tab, filter_open, fname) in [
            (V3BagTab::Equipment, false, "preview_inventory_text_equips.png"),
            (V3BagTab::Items, false, "preview_inventory_text_items.png"),
        ] {
            let mut st = V3HudState::default();
            st.active_bag_tab = tab;
            st.equip_filter_open = filter_open;
            let mut interactive = Vec::new();
            // Frame 1 warm-up for image decoders/fonts, Frame 2 crisp settled output
            let _ = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
                egui::Area::new(egui::Id::new(fname)).fixed_pos(egui::Pos2::ZERO).fade_in(false).show(ctx, |ui| {
                    let mut sf = ScreenFrame::new(plane, &mut interactive, ev, trace);
                    view::draw(ui, &mut sf, &assets, &prev_world, inv_view, false, &mut st);
                });
            });
            interactive.clear();
            let (rgba, _, _) = renderer.render_frame(vec![], None, |ctx, plane, ev, trace| {
                egui::Area::new(egui::Id::new(fname)).fixed_pos(egui::Pos2::ZERO).fade_in(false).show(ctx, |ui| {
                    let mut sf = ScreenFrame::new(plane, &mut interactive, ev, trace);
                    view::draw(ui, &mut sf, &assets, &prev_world, inv_view, false, &mut st);
                });
            });
            let path = std::path::PathBuf::from(&out_dir).join(fname);
            let img = image::RgbaImage::from_raw(800, 600, rgba).expect("800x600 rgba");
            img.save(&path).expect("save inventory preview png");
        }
        crate::runtime::inbox::v3::reset();
    }
}

#[test]
fn infinite_item_bag_auto_sorts_and_compacts_sparse_slots_without_sort_button() {
    let assets = ScreenAssets::default();
    let mut world = world();
    // Place two sparse items at slots 7 (material) and 35 (scroll) out of order.
    world.item_defs = vec![
        ItemDef {
            definition_id: "mat-iron".into(),
            name: "玄铁矿".into(),
            ..Default::default()
        },
        ItemDef {
            definition_id: "scroll-land".into(),
            name: "土地卷轴".into(),
            ..Default::default()
        },
    ]
    .into();
    world.bag = vec![
        xlqy_core::ItemInstance {
            i: 7,
            definition_id: "mat-iron".into(),
            name: "玄铁矿".into(),
            qty: 5,
            ..Default::default()
        },
        xlqy_core::ItemInstance {
            i: 35,
            definition_id: "scroll-land".into(),
            name: "土地卷轴".into(),
            qty: 1,
            ..Default::default()
        },
    ];
    let mut v3 = V3HudState::default();
    v3.active_bag_tab = V3BagTab::Items;
    let trace = render_inventory(&world, &assets, &mut v3);

    assert!(
        !trace.nodes.iter().any(|n| n.id == "inventory.sort"),
        "整理 button must stay removed"
    );
    let scroll_rect = trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.bag.35")
        .and_then(|n| n.rect)
        .expect("slot 35 scroll should be compacted onto page 1");
    let mat_rect = trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.bag.7")
        .and_then(|n| n.rect)
        .expect("slot 7 material should be compacted onto page 1");
    // Scrolls (rank 0) sort BEFORE Materials (rank 3) and sit side-by-side at positions 0 & 1!
    assert!(
        scroll_rect.x < mat_rect.x && scroll_rect.y == mat_rect.y,
        "scroll must auto-sort before material on row 0 without gaps: scroll={scroll_rect:?} mat={mat_rect:?}"
    );
}

#[test]
fn v3_selected_equip_recycle_button_and_pet_summon_click_have_zero_overlap() {
    use xlqy_core::v3_ui::{
        UiAffixLine, UiEquipEntry, UiStackEntry, V3ActionRequest, V3ItemCategory, V3LiveState,
    };
    use xlqy_core::UiEvent;

    let assets = ScreenAssets::default();
    let world = world();

    // Seed 1 selected equipment + 2 Mythic Pets in live V3 state
    crate::runtime::inbox::v3::set_for_test(V3LiveState {
        equips: vec![UiEquipEntry {
            item_uid: 777,
            name: "九霄仙剑".into(),
            slot_kind: 0,
            tier: 3,
            affixes: vec![UiAffixLine {
                id: "crit".into(),
                label: "暴击率".into(),
                value: 8,
                unit: "%".into(),
                is_gold: true,
            }],
            enchant_label: None,
            enchant_remaining_secs: 0,
        }],
        items: vec![
            UiStackEntry {
                item_uid: 901,
                name: "红斗篷".into(),
                category: V3ItemCategory::PetsMounts,
                quantity: 1,
                pet_spring_remaining_secs: 0,
                mount_affixes: vec![],
            },
            UiStackEntry {
                item_uid: 902,
                name: "齐天大圣".into(),
                category: V3ItemCategory::PetsMounts,
                quantity: 1,
                pet_spring_remaining_secs: 0,
                mount_affixes: vec![],
            },
        ],
        ..Default::default()
    });
    let mut v3 = V3HudState::default();
    v3.selected_equip_uid = Some(777);
    v3.active_bag_tab = V3BagTab::Equipment;

    let eq_trace = render_inventory(&world, &assets, &mut v3);
    let ids = [
        "inventory.equip.upgrade_selected",
        "inventory.equip.enchant_selected",
        "inventory.equip.recycle_selected",
        "inventory.equip.list_stall",
    ];
    let rects: Vec<_> = ids
        .iter()
        .map(|id| {
            eq_trace
                .nodes
                .iter()
                .find(|n| n.id == *id)
                .and_then(|n| n.rect)
                .unwrap_or_else(|| panic!("missing selected equip footer button {id}"))
        })
        .collect();
    for pair in rects.windows(2) {
        assert!(
            pair[0].x + pair[0].width <= pair[1].x + 10,
            "selected equip buttons must not overlap: left={:?} right={:?}",
            pair[0],
            pair[1]
        );
    }

    // Clicking the single-equip 回收 button emits RecycleSingleEquip(777)
    let recycle_r = rects[2];
    let click_pt = egui::pos2(
        (recycle_r.x as f32 + recycle_r.width as f32 * 0.5) / 100.0,
        (recycle_r.y as f32 + recycle_r.height as f32 * 0.5) / 100.0,
    );
    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view = xlqy_core::build_view(&model(false, &world), &world);
    let inventory = view.inventory.as_ref().expect("inventory view");
    let mut events = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut trace = UiRenderTree::default();
        let mut evs = vec![egui::Event::PointerMoved(click_pt)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: click_pt,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: evs,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                view::draw(ui, &mut frame, &assets, &world, inventory, false, &mut v3);
            },
        );
    }
    assert!(
        events
            .iter()
            .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::RecycleSingleEquip(777)))),
        "clicking 回收 must emit RecycleSingleEquip(777), emitted {} events",
        events.len()
    );

    // Switch to Items -> PetsMounts: ∞ 无限仓库 expands upward and clicking tile 0 emits SummonV3Pet
    v3.active_bag_tab = V3BagTab::Items;
    v3.item_category = V3ItemCategory::PetsMounts;
    let pet_trace = render_inventory(&world, &assets, &mut v3);
    let tile0 = pet_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.infinite.tile.0")
        .and_then(|n| n.rect)
        .expect("pet tile 0 rendered in expanded ∞ 无限仓库");
    assert!(
        (tile0.y as f32) / 100.0 < layout::WINDOW.1 + 240.0,
        "PetsMounts ∞ 无限仓库 must expand upward when native bag has no pets: tile0={tile0:?}"
    );
    let pet_pt = egui::pos2(
        (tile0.x as f32 + tile0.width as f32 * 0.5) / 100.0,
        (tile0.y as f32 + tile0.height as f32 * 0.5) / 100.0,
    );
    let mut pet_events = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut trace = UiRenderTree::default();
        let mut evs = vec![egui::Event::PointerMoved(pet_pt)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: pet_pt,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: evs,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame =
                    ScreenFrame::new(plane, &mut interactive, &mut pet_events, &mut trace);
                view::draw(ui, &mut frame, &assets, &world, inventory, false, &mut v3);
            },
        );
    }
    crate::runtime::inbox::v3::reset();
    assert!(
        pet_events
            .iter()
            .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::SummonV3Pet(901 | 902)))),
        "clicking pet tile in 宠骑 must emit SummonV3Pet, emitted {} events",
        pet_events.len()
    );
}

#[test]
fn p0_12_and_p0_13_equip_pagination_filter_tier_sync_and_v3_vault_non_hiding() {
    use xlqy_core::v3_ui::{
        UiEquipEntry, UiStackEntry, V3ItemCategory, V3LiveState,
    };

    let equips: Vec<UiEquipEntry> = (1..=30_u64)
        .map(|uid| UiEquipEntry {
            item_uid: uid,
            name: format!("仙剑{uid}"),
            slot_kind: 0,
            tier: 3,
            affixes: vec![],
            enchant_label: None,
            enchant_remaining_secs: 0,
        })
        .collect();
    // Real V3 vault stack (`item_uid = 500`) sharing a name with `world.bag` + synthetic mirror (`900_001`).
    let v3_items = vec![
        UiStackEntry {
            item_uid: 500,
            name: "强化宝石".into(),
            category: V3ItemCategory::Materials,
            quantity: 201,
            pet_spring_remaining_secs: 0,
            mount_affixes: vec![],
        },
        UiStackEntry {
            item_uid: 900_001,
            name: "强化宝石".into(),
            category: V3ItemCategory::Materials,
            quantity: 1,
            pet_spring_remaining_secs: 0,
            mount_affixes: vec![],
        },
    ];
    crate::runtime::inbox::v3::set_for_test(V3LiveState {
        ok: true,
        filter_min_tier: 3,
        filter_min_affixes: 2,
        filter_min_gold_affixes: 1,
        equips,
        items: v3_items,
        ..Default::default()
    });

    let mut world = world();
    world.bag.push(xlqy_core::ItemInstance {
        i: 0,
        definition_id: "item/gem".into(),
        name: "强化宝石".into(),
        qty: 1,
        ..Default::default()
    });
    let assets = ScreenAssets::default();
    let mut v3 = V3HudState::default();
    v3.filter_min_tier = 1; // intentionally stale before sync!
    v3.filter_synced = false;
    v3.active_bag_tab = V3BagTab::Equipment;

    let eq_trace = render_inventory(&world, &assets, &mut v3);

    // P0-12: First sync aligns `filter_min_tier` with server `3` (仙器), NOT shifted off-by-one.
    assert!(v3.filter_synced);
    assert_eq!(v3.filter_min_tier, 3);
    // P0-13: Even with equip #1 auto-selected, page navigation (`inventory.equip.next`) MUST exist!
    assert!(v3.selected_equip_uid.is_some());
    let next_rect = eq_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.equip.next")
        .and_then(|n| n.rect)
        .expect("equip pagination must stay reachable when an equip is selected");
    let upg_rect = eq_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.equip.upgrade_selected")
        .and_then(|n| n.rect)
        .expect("selected equip action bar must also be rendered");
    assert!(
        next_rect.y + next_rect.height <= upg_rect.y,
        "equip pagination must sit cleanly above selected equip bar without overlap: next={next_rect:?} upg={upg_rect:?}"
    );

    // P0-13: Switch to Items tab — real V3 vault stack (`item_uid = 500`) stays visible
    // alongside `world.bag` even though both share the name `强化宝石`!
    v3.active_bag_tab = V3BagTab::Items;
    v3.item_category = V3ItemCategory::Materials;
    let items_trace = render_inventory(&world, &assets, &mut v3);
    assert!(
        items_trace
            .nodes
            .iter()
            .any(|n| n.id == "inventory.infinite.tile.0"),
        "real V3 vault stack must not be hidden when same item exists in native bag"
    );
    crate::runtime::inbox::v3::reset();
}
