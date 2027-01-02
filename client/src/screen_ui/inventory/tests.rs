#![cfg(test)]
use super::*;
use bevy_egui::egui;
use xlqy_core::v3_ui::{
    UiAffixLine, UiEquipEntry, UiStackEntry, V3ActionRequest, V3ItemCategory, V3LiveState,
};
use xlqy_core::{
    EquipSlot, ItemDef, ItemInstance, ItemKind, ItemMenuState, SlotRef, UiEvent, UiModel,
    WindowId, WindowState, WorldSnapshot,
};
use xlqy_testkit::UiRenderTree;

use crate::screen_ui::v3_panels::{V3BagContextMenu, V3BagMenuTarget};

fn lock_v3_inbox() -> std::sync::MutexGuard<'static, ()> {
    crate::runtime::inbox::v3::test_lock()
}

fn world() -> WorldSnapshot {
    WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/bagged".into(),
            name: "玄铁剑".into(),
            kind: ItemKind::Weapon,
            equip_slot: 7,
            visual_asset_id: "ui/items/test-bag-icon.png".into(),
            ..Default::default()
        }]
        .into(),
        bag: vec![ItemInstance {
            i: 0,
            definition_id: "item/bagged".into(),
            name: "玄铁剑".into(),
            qty: 1,
            equippable: true,
            equip_slot: 7,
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
            anchor_x: 520,
            anchor_y: 220,
        });
    }
    model
}

fn render_inventory(
    world: &WorldSnapshot,
    assets: &ScreenAssets,
    v3: &mut V3HudState,
) -> (UiRenderTree, Vec<UiEvent>) {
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
            view::draw(ui, &mut frame, assets, world, inventory, false, false, v3);
        },
    );
    (trace, events)
}

fn all_painted_text(trace: &UiRenderTree) -> Vec<String> {
    trace
        .nodes
        .iter()
        .flat_map(|n| n.paint.iter())
        .filter_map(|p| match p {
            xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.clone()),
            _ => None,
        })
        .collect()
}

fn text_of(trace: &UiRenderTree, id: &str) -> String {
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
}

#[test]
fn classic_scale_unified_bag_layout_clean_empty_state_and_zero_forbidden_copy() {
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::reset();
    let assets = ScreenAssets::default();
    let empty_world = WorldSnapshot::default();
    let mut v3 = V3HudState::default();

    // 1. Classic 309px scale docked right at x=490 (center hero 320..480 and left panels 0..318 completely clear!)
    assert_eq!(layout::PANEL, (490.0, 18.0, 309.0, 376.0));
    assert_eq!(layout::WINDOW.0, 490.0);
    assert_eq!(layout::WINDOW.2, 309.0);
    assert!(layout::WINDOW.0 + layout::WINDOW.2 <= 800.0);
    assert!(layout::WINDOW.1 + layout::WINDOW.3 < 535.0);
    // Paper-doll equip slots & unified bag slots match 1:1 at 36x36!
    assert_eq!(layout::EQUIP_SLOT_SIZE, 36.0);
    assert_eq!(layout::bag(0).2, 36.0);
    assert_eq!(layout::bag(0).3, 36.0);

    let (trace, _) = render_inventory(&empty_world, &assets, &mut v3);

    assert_eq!(text_of(&trace, "inventory.vault"), "正在同步百宝囊");

    // Essential semantic controls exist; retired dual tabs & 整理 do not!
    for id in [
        "window.Inventory",
        "window.Inventory.close",
        "inventory.panel",
        "inventory.gold",
        "inventory.vending",
        "inventory.lock",
        "inventory.cat.0",
        "inventory.cat.1",
        "inventory.cat.7",
        "inventory.repair",
        "inventory.equip.filter_toggle",
        "inventory.equip.recycle_all",
        "inventory.recycle",
        "inventory.sort",
        "inventory.bag.0",
        "inventory.bag.39",
    ] {
        assert!(
            trace.nodes.iter().any(|n| n.id == id),
            "missing unified bag semantic node {id}"
        );
    }
    for retired in [
        "inventory.tab.equips",
        "inventory.tab.items",
        "inventory.secret_realm",
    ] {
        assert!(
            !trace.nodes.iter().any(|n| n.id == retired),
            "retired control {retired} must not render"
        );
    }

    // 8 single-row filter pills: 全部 装备 材料 丹药 宝石 卷轴 宠骑 任务 (NO 外观!)
    let pill_labels: Vec<String> = (0..8)
        .map(|i| text_of(&trace, &format!("inventory.cat.{i}")))
        .collect();
    assert_eq!(
        pill_labels,
        vec!["全部", "装备", "材料", "丹药", "宝石", "卷轴", "宠骑", "任务"]
    );

    // Zero forbidden copy / empty-state nagging text anywhere in the bag!
    let all_text = all_painted_text(&trace).join(" | ");
    for banned in ["外观", "寻道大千", "暂无装备", "没有装备", "背包装备库", "无限背包", "无限仓库"] {
        assert!(
            !all_text.contains(banned),
            "forbidden text `{banned}` found in bag render tree: {all_text}"
        );
    }

    // Zero overlap among all extension buttons
    let ext_btns: Vec<_> = trace
        .nodes
        .iter()
        .filter(|n| {
            n.kind == xlqy_testkit::UiNodeKind::Button
                && n.rect.is_some()
                && !n.id.starts_with("inventory.bag.empty.")
        })
        .collect();
    for i in 0..ext_btns.len() {
        for j in (i + 1)..ext_btns.len() {
            let a = ext_btns[i].rect.unwrap();
            let b = ext_btns[j].rect.unwrap();
            let overlap = a.x < b.x + b.width
                && a.x + a.width > b.x
                && a.y < b.y + b.height
                && a.y + a.height > b.y;
            assert!(
                !overlap,
                "buttons {} and {} overlap: {:?} vs {:?}",
                ext_btns[i].id, ext_btns[j].id, a, b
            );
        }
    }
}

#[test]
fn paper_doll_preserves_exact_original_positions_and_empty_slots_accept_unequip_drop() {
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::reset();
    let pos = |target: EquipSlot| -> (f32, f32) {
        layout::EQUIPMENT
            .iter()
            .find(|(_, _, s)| *s == target)
            .map(|(x, y, _)| (*x, *y))
            .expect("missing equip slot")
    };
    let (pet_x, pet_y) = pos(EquipSlot::Pet);
    let (mount_x, mount_y) = pos(EquipSlot::Mount);
    let (weapon_x, weapon_y) = pos(EquipSlot::Weapon);
    let (robe_x, robe_y) = pos(EquipSlot::Robe);
    let (foot_x, foot_y) = pos(EquipSlot::Foot);
    let (head_x, head_y) = pos(EquipSlot::Head);
    let (_body_x, body_y) = pos(EquipSlot::Body);
    let (_wrist_x, wrist_y) = pos(EquipSlot::Wrist);
    let (r1_x, r1_y) = pos(EquipSlot::Ring1);
    let (r2_x, r2_y) = pos(EquipSlot::Ring2);

    assert_eq!(pet_x, mount_x);
    assert!(pet_y < mount_y);
    assert_eq!(weapon_x, robe_x);
    assert_eq!(robe_x, foot_x);
    assert!(pet_x < weapon_x && weapon_x < head_x && head_x < r1_x);
    assert_eq!(head_y, weapon_y);
    assert_eq!(body_y, robe_y);
    assert_eq!(wrist_y, foot_y);
    assert_eq!(r1_x, r2_x);
    assert_eq!(r1_y, pet_y);
    assert_eq!(r2_y, mount_y);

    // Click an empty bag slot while Equipment filter is active -> MUST emit SlotClicked on Bag(1) (first free)!
    let assets = ScreenAssets::default();
    let w = world(); // slot 0 occupied by 玄铁剑, so first free is slot 1
    let mut v3 = V3HudState::default();
    v3.item_category = V3ItemCategory::Equipment;
    let empty_cell = layout::bag(1);
    let pt = egui::pos2(
        empty_cell.0 + empty_cell.2 * 0.5,
        empty_cell.1 + empty_cell.3 * 0.5,
    );
    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view_state = xlqy_core::build_view(&model(false, &w), &w);
    let inv = view_state.inventory.as_ref().unwrap();
    let mut events = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut trace = UiRenderTree::default();
        let mut evs = vec![egui::Event::PointerMoved(pt)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: pt,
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
                view::draw(ui, &mut frame, &assets, &w, inv, false, true, &mut v3);
            },
        );
    }
    assert!(
        events.iter().any(|e| matches!(
            e,
            UiEvent::SlotClicked {
                slot: SlotRef::Bag(1),
                occupant: None
            }
        )),
        "clicking empty unified bag slot must drop carried equip/quickitem into Bag(1), emitted {} events",
        events.len()
    );
}

#[test]
fn dense_multi_page_unified_bag_filters_equipment_and_all_categories_without_cosmetics() {
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::reset();
    let mut defs = Vec::new();
    let mut bag = Vec::new();
    let specs: [(&str, ItemKind, usize, V3ItemCategory); 7] = [
        ("龙泉剑", ItemKind::Weapon, 8, V3ItemCategory::Equipment),
        ("一级矿藏", ItemKind::Material, 12, V3ItemCategory::Materials),
        ("血灵丹", ItemKind::Food, 10, V3ItemCategory::Potions),
        ("强化宝石", ItemKind::Gem, 10, V3ItemCategory::GemsTalismans),
        ("土地卷轴", ItemKind::Obj, 10, V3ItemCategory::ScrollsTokens),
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
    let mut v3 = V3HudState::default();

    // 70 items span 2 classic 40-slot pages (40 + 30) with zero duplicates!
    let mut seen: std::collections::BTreeSet<i64> = std::collections::BTreeSet::new();
    for (page, expected_len) in [(0usize, 40usize), (1, 30)] {
        v3.item_category = V3ItemCategory::All;
        v3.item_keyword.clear();
        v3.item_bag_page = page;
        let (tr, _) = render_inventory(&world, &assets, &mut v3);
        let page_slots: Vec<i64> = tr
            .nodes
            .iter()
            .filter(|n| n.interaction.as_deref() != Some("empty_bag_drop_target"))
            .filter_map(|n| n.id.strip_prefix("inventory.bag."))
            .filter(|suffix| !suffix.contains('.'))
            .filter_map(|s| s.parse::<i64>().ok())
            .collect();
        assert_eq!(page_slots.len(), expected_len, "page {page} count mismatch");
        for idx in page_slots {
            assert!(seen.insert(idx), "duplicate slot {idx}");
        }
    }
    assert_eq!(seen.len(), 70);

    // Switching across EVERY category filter (including 装备!) shows exact matching items with zero leakage!
    for (_, _, expected_count, cat) in specs {
        v3.item_category = cat;
        v3.item_keyword.clear();
        v3.item_bag_page = 0;
        let (tr, _) = render_inventory(&world, &assets, &mut v3);
        let visible: Vec<i64> = tr
            .nodes
            .iter()
            .filter_map(|n| n.id.strip_prefix("inventory.bag."))
            .filter(|suffix| !suffix.contains('.'))
            .filter_map(|s| s.parse::<i64>().ok())
            .collect();
        assert_eq!(visible.len(), expected_count, "cat {cat:?} count mismatch");
        let expected_set = &slots_by_cat[&cat];
        for s in visible {
            assert!(expected_set.contains(&s), "slot {s} leaked into {cat:?}");
        }
    }

    // Keyword search across all 70 items
    v3.item_category = V3ItemCategory::All;
    v3.item_keyword = "冬之仙子10".into();
    let (tr_kw, _) = render_inventory(&world, &assets, &mut v3);
    let kw_slots: Vec<&str> = tr_kw
        .nodes
        .iter()
        .filter(|n| n.id.starts_with("inventory.bag.") && !n.id.contains("empty") && !n.id.ends_with(".icon"))
        .map(|n| n.id.as_str())
        .collect();
    assert_eq!(kw_slots, vec!["inventory.bag.59"]);
}

/// An ordinary bag with its first `used` places taken.
fn with_used_places(used: i64) -> WorldSnapshot {
    let item = |i| ItemInstance { i, name: "玄铁剑".into(), qty: 1, ..Default::default() };
    WorldSnapshot { bag: (0..used).map(item).collect(), ..Default::default() }
}

/// 3.0's own bag with this many pieces.
fn with_pieces(pieces: u64) -> V3LiveState {
    let piece = |item_uid| UiEquipEntry { item_uid, name: "九霄仙剑".into(), tier: 3, ..Default::default() };
    V3LiveState { equips: (1..=pieces).map(piece).collect(), ..Default::default() }
}

fn interaction_of(trace: &UiRenderTree, id: &str) -> Option<String> {
    let node = trace.nodes.iter().find(|node| node.id == id);
    node.unwrap_or_else(|| panic!("no {id}")).interaction.clone()
}

#[test]
fn mixed_bag_totals_do_not_change_when_search_hides_the_items() {
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::set_for_test(with_pieces(24));
    let (bag, assets) = (with_used_places(179), ScreenAssets::default());
    let mut v3 = V3HudState::default();
    for keyword in ["", "不存在的装备"] {
        v3.item_keyword = keyword.into();
        let (page, _) = render_inventory(&bag, &assets, &mut v3);
        assert_eq!(text_of(&page, "inventory.places.name"), "普通背包");
        assert_eq!(text_of(&page, "inventory.places"), "179/1000");
        assert_eq!(text_of(&page, "inventory.vault"), "百宝囊不占普通背包格 · 装备 24 件");
    }
}

#[test]
fn the_page_after_the_ordinary_bag_does_not_look_like_free_places() {
    // Arrange
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::set_for_test(with_pieces(4));
    let (full, assets) = (with_used_places(1000), ScreenAssets::default());
    let mut v3 = V3HudState {
        item_bag_page: 25,
        ..Default::default()
    };

    // Act
    let (page, _) = render_inventory(&full, &assets, &mut v3);

    // Assert
    assert_eq!(text_of(&page, "inventory.places"), "1000/1000");
    assert_eq!(text_of(&page, "inventory.own-bag"), "这里是百宝囊，不是普通背包的空格");
    assert_eq!(interaction_of(&page, "inventory.bag.empty.4").as_deref(), Some("not_a_place"));
    assert_eq!(interaction_of(&page, "inventory.equip.slot.3").as_deref(), Some("v3_equip_tile"));
}

#[test]
fn the_pages_of_the_ordinary_bag_show_its_free_places() {
    // Arrange: the pieces lie in free cells of the last page.
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::set_for_test(with_pieces(4));
    let (bag, assets) = (with_used_places(970), ScreenAssets::default());
    let mut v3 = V3HudState {
        item_bag_page: 24,
        ..Default::default()
    };

    // Act
    let (page, _) = render_inventory(&bag, &assets, &mut v3);

    // Assert
    assert_eq!(text_of(&page, "inventory.places"), "970/1000");
    assert!(!page.nodes.iter().any(|node| node.id == "inventory.own-bag"));
    assert_eq!(click_cell(&bag, &mut v3, 39, true), ["place 999"]);
    let free = interaction_of(&page, "inventory.bag.999");
    assert_eq!(free.as_deref(), Some("empty_bag_drop_target"));
}

/// What a left click on a cell of the shown page does.
fn click_cell(world: &WorldSnapshot, v3: &mut V3HudState, cell: usize, carrying: bool) -> Vec<String> {
    let (context, assets) = (egui::Context::default(), ScreenAssets::default());
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let built = xlqy_core::build_view(&model(false, world), world);
    let inventory = built.inventory.as_ref().expect("inventory view");
    let (x, y, width, height) = layout::bag(cell);
    let pos = egui::pos2(x + width * 0.5, y + height * 0.5);
    let mut events = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut input = vec![egui::Event::PointerMoved(pos)];
        input.extend(step.map(|pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }));
        let input = egui::RawInput { screen_rect: Some(bounds), events: input, ..Default::default() };
        let _ = context.run_ui(input, |ui| {
            let (mut rects, mut trace) = (Vec::new(), UiRenderTree::default());
            let mut frame = ScreenFrame::new(plane, &mut rects, &mut events, &mut trace);
            view::draw(ui, &mut frame, &assets, world, inventory, false, carrying, v3);
        });
    }
    let shown = |event: &UiEvent| match event {
        UiEvent::SlotClicked { slot: SlotRef::Bag(place), .. } => Some(format!("place {place}")),
        UiEvent::ShowNotice(text) => Some(text.clone()),
        _ => None,
    };
    events.iter().filter_map(shown).collect()
}

#[test]
fn a_cell_after_a_full_ordinary_bag_takes_nothing_and_says_why() {
    // Arrange
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::set_for_test(with_pieces(4));
    let full = with_used_places(1000);
    let mut v3 = V3HudState {
        item_bag_page: 25,
        ..Default::default()
    };

    // Act
    let [empty_hand, on_a_cell, on_a_piece] =
        [(20, false), (20, true), (1, true)].map(|(cell, carrying)| click_cell(&full, &mut v3, cell, carrying));

    // Assert: before, the first place of the bag was clicked instead.
    let full_bag = "普通背包已满（1000/1000），请先腾出一格";
    assert_eq!(empty_hand, [""; 0]);
    assert_eq!(on_a_cell, [full_bag]);
    assert_eq!(on_a_piece, [full_bag]);
}

#[test]
fn a_cell_after_the_ordinary_bag_puts_things_into_its_free_place() {
    // Arrange: one place is free, and the pieces fill it and a page of their own.
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::set_for_test(with_pieces(4));
    let mut bag = with_used_places(1000);
    bag.bag.remove(95);
    let mut v3 = V3HudState {
        item_bag_page: 25,
        ..Default::default()
    };

    // Act
    let events = click_cell(&bag, &mut v3, 20, true);

    // Assert
    assert_eq!(events, ["place 95"]);
}

/// The texts of the right-click menu of an entry of 3.0's own bag.
fn v3_menu_texts(world: &WorldSnapshot, target: V3BagMenuTarget) -> Vec<String> {
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut v3 = V3HudState {
        v3_bag_menu: Some(V3BagContextMenu { x: 520.0, y: 220.0, target }),
        ..Default::default()
    };
    let mut trace = UiRenderTree::default();
    let _ = context.run_ui(
        egui::RawInput { screen_rect: Some(bounds), ..Default::default() },
        |_| {
            let (mut rects, mut events) = (Vec::new(), Vec::new());
            view::draw_v3_bag_menu(&context, world, plane, &mut v3, &mut rects, &mut events, &mut trace);
        },
    );
    all_painted_text(&trace)
}

#[test]
fn v3_menu_unifies_equip_verb_and_omits_duplicate_bag_capacity_line() {
    // Arrange
    let piece = V3BagMenuTarget::V3Equip { item_uid: 7, name: "九霄仙剑".into() };
    let stack = |name: &str, category| V3BagMenuTarget::V3Stack { item_uid: 8, name: name.into(), category };
    let pet = stack("冬之仙子", V3ItemCategory::PetsMounts);
    let ore = stack("铁矿石", V3ItemCategory::Materials);

    // Act
    let texts = [(1000, piece), (13, pet), (13, ore)]
        .map(|(used, target)| v3_menu_texts(&with_used_places(used), target));

    // Assert: unified 「装备」 verb and no duplicate 「普通背包 x/1000」 footer row.
    assert_eq!(
        texts[0],
        vec!["装备", "去工坊附魔", "摆摊", "回收", "展示"],
        "{texts:?}"
    );
    for lines in &texts {
        assert!(
            !lines.iter().any(|text| text.starts_with("普通背包")),
            "duplicate capacity line must not appear in context menu: {lines:?}"
        );
        assert!(
            !lines.iter().any(|text| text == "穿戴"),
            "equipment verb must be unified as 装备: {lines:?}"
        );
    }
}

#[test]
fn native_equip_and_v3_equip_menus_share_width_hide_dead_rows_and_are_mutually_exclusive() {
    let mut world = WorldSnapshot::default();
    world.bag.push(xlqy_core::ItemInstance {
        i: 2,
        name: "紫金神盔".into(),
        qty: 1,
        equippable: true,
        equip_slot: 1,
        ..Default::default()
    });
    let menu = xlqy_core::ItemMenuView {
        slot: SlotRef::Bag(2),
        item_name: "紫金神盔".into(),
        x: 540.0,
        y: 360.0,
        rows: vec![
            xlqy_core::ItemMenuRowView { index: 0, label: "使用" },
            xlqy_core::ItemMenuRowView { index: 1, label: "装备" },
            xlqy_core::ItemMenuRowView { index: 2, label: "命名" },
            xlqy_core::ItemMenuRowView { index: 3, label: "认主" },
            xlqy_core::ItemMenuRowView { index: 4, label: "拆分" },
            xlqy_core::ItemMenuRowView { index: 5, label: "出售" },
            xlqy_core::ItemMenuRowView { index: 6, label: "销毁" },
            xlqy_core::ItemMenuRowView { index: xlqy_core::ITEM_MENU_SHOW, label: "展示" },
        ],
    };
    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut v3 = V3HudState::default();
    let mut native_trace = UiRenderTree::default();
    let mut native_events = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            draw_menu_with_v3(
                &ctx,
                plane,
                &menu,
                Some(&world),
                Some(&mut v3),
                &mut interactive,
                &mut native_events,
                &mut native_trace,
            );
        },
    );
    let native_labels = all_painted_text(&native_trace);
    assert_eq!(
        native_labels,
        vec!["装备", "去工坊强化", "摆摊", "回收", "认主", "出售", "销毁", "展示"]
    );
    let native_panel_w = native_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.item-menu")
        .and_then(|n| n.rect)
        .expect("native panel rect")
        .width;

    // V3Equip menu matches the exact same 98px width.
    v3.v3_bag_menu = Some(crate::screen_ui::v3_panels::V3BagContextMenu {
        x: 540.0,
        y: 360.0,
        target: V3BagMenuTarget::V3Equip {
            item_uid: 99,
            name: "九霄仙剑".into(),
        },
    });
    let mut v3_trace = UiRenderTree::default();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            view::draw_v3_bag_menu(
                &ctx,
                &world,
                plane,
                &mut v3,
                &mut interactive,
                &mut native_events,
                &mut v3_trace,
            );
        },
    );
    let v3_panel_w = v3_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.v3-menu")
        .and_then(|n| n.rect)
        .expect("v3 panel rect")
        .width;
    assert_eq!(native_panel_w, v3_panel_w);
    assert_eq!(native_panel_w, 9800);
    // Opaque backing (alpha = 255) prevents bleed-through over bright gold text.
    assert_eq!(view::MENU_BG.a(), 255);

    // Clicking 「摆摊」 and 「回收」 on native equip emits VendingSeller / EquipmentRecycle(Open) + CloseItemMenu.
    let click_native_row = |row_id: &str| -> Vec<UiEvent> {
        let mut v3_local = V3HudState::default();
        let rect = native_trace
            .nodes
            .iter()
            .find(|n| n.id == row_id)
            .and_then(|n| n.rect)
            .unwrap_or_else(|| panic!("missing {row_id}"));
        let p = egui::pos2(
            (rect.x as f32 + rect.width as f32 * 0.5) / 100.0,
            (rect.y as f32 + rect.height as f32 * 0.5) / 100.0,
        );
        let mut out = Vec::new();
        for step in [None, Some(true), Some(false)] {
            let mut tr = UiRenderTree::default();
            let mut evs = vec![egui::Event::PointerMoved(p)];
            if let Some(pressed) = step {
                evs.push(egui::Event::PointerButton {
                    pos: p,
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
                |_| {
                    let mut interactive = Vec::new();
                    draw_menu_with_v3(
                        &ctx,
                        plane,
                        &menu,
                        Some(&world),
                        Some(&mut v3_local),
                        &mut interactive,
                        &mut out,
                        &mut tr,
                    );
                },
            );
        }
        out
    };
    let stall_evs = click_native_row("inventory.item-menu.stall");
    assert!(stall_evs
        .iter()
        .any(|e| matches!(e, UiEvent::OpenWindow(WindowId::VendingSeller))));
    assert!(stall_evs.iter().any(|e| matches!(e, UiEvent::CloseItemMenu)));
    let recycle_evs = click_native_row("inventory.item-menu.recycle");
    assert!(recycle_evs.iter().any(|e| matches!(
        e,
        UiEvent::EquipmentRecycle(xlqy_core::equipment_recycle::EquipmentRecycleUiEvent::Open)
    )));
    assert!(recycle_evs.iter().any(|e| matches!(e, UiEvent::CloseItemMenu)));

    // Strict mutual exclusion: while v3_bag_menu is Some, draw_menu_with_v3 renders nothing.
    let mut suppressed_trace = UiRenderTree::default();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            draw_menu_with_v3(
                &ctx,
                plane,
                &menu,
                Some(&world),
                Some(&mut v3),
                &mut interactive,
                &mut native_events,
                &mut suppressed_trace,
            );
        },
    );
    assert!(suppressed_trace.nodes.is_empty());
}

#[test]
fn v3_equip_right_click_menu_and_secret_realm_scroll_click_work_in_unified_bag() {
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::reset();
    let assets = ScreenAssets::default();
    let empty_world = WorldSnapshot::default();
    crate::runtime::inbox::v3::set_for_test(V3LiveState {
        equips: vec![UiEquipEntry {
            item_uid: 777,
            name: "九霄仙剑".into(),
            slot_kind: 7,
            tier: 3,
            level: 70,
            enhance_stars: 0,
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
                item_uid: 801,
                name: "秘境卷轴".into(),
                category: V3ItemCategory::ScrollsTokens,
                quantity: 1,
                mount_affixes: vec![],
            },
            UiStackEntry {
                item_uid: 802,
                name: "天兽令".into(),
                category: V3ItemCategory::ScrollsTokens,
                quantity: 5,
                mount_affixes: vec![],
            },
        ],
        ..Default::default()
    });

    let mut v3 = V3HudState::default();
    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view_state = xlqy_core::build_view(&model(false, &empty_world), &empty_world);
    let inv = view_state.inventory.as_ref().unwrap();

    // Right-click slot 0 (九霄仙剑) -> opens V3BagContextMenu!
    let c0 = layout::bag(0);
    let p0 = egui::pos2(c0.0 + c0.2 * 0.5, c0.1 + c0.3 * 0.5);
    let mut events = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut trace = UiRenderTree::default();
        let mut evs = vec![egui::Event::PointerMoved(p0)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: p0,
                button: egui::PointerButton::Secondary,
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
                view::draw(ui, &mut frame, &assets, &empty_world, inv, false, false, &mut v3);
            },
        );
    }
    assert!(
        v3.v3_bag_menu.is_some(),
        "right-clicking V3 equipment must open V3BagContextMenu"
    );

    let full_bag = with_used_places(1000);
    // Render the context menu (穿戴/附魔/摆摊/回收; 升品 removed in 3.0) and click row 3 (回收) -> emits RecycleSingleEquip(777)!
    let mut menu_trace = UiRenderTree::default();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |_| {
            let mut interactive = Vec::new();
            view::draw_v3_bag_menu(&ctx, &full_bag, plane, &mut v3, &mut interactive, &mut events, &mut menu_trace);
        },
    );
    assert!(
        !all_painted_text(&menu_trace).iter().any(|t| t == "升品"),
        "XLQY 3.0 bag context menu must not offer retired 升品 action"
    );
    let recycle_rect = menu_trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.v3-menu.action.3")
        .and_then(|n| n.rect)
        .expect("missing 回收 menu action");
    let rp = egui::pos2(
        (recycle_rect.x as f32 + recycle_rect.width as f32 * 0.5) / 100.0,
        (recycle_rect.y as f32 + recycle_rect.height as f32 * 0.5) / 100.0,
    );
    for step in [None, Some(true), Some(false)] {
        let mut tr = UiRenderTree::default();
        let mut evs = vec![egui::Event::PointerMoved(rp)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: rp,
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
            |_| {
                let mut interactive = Vec::new();
                view::draw_v3_bag_menu(&ctx, &full_bag, plane, &mut v3, &mut interactive, &mut events, &mut tr);
            },
        );
    }
    assert!(
        events
            .iter()
            .any(|e| matches!(e, UiEvent::V3Action(V3ActionRequest::RecycleSingleEquip(777)))),
        "clicking 回收 in right-click menu must emit RecycleSingleEquip(777)"
    );
    assert!(v3.v3_bag_menu.is_none());

    // Left-clicking 秘境卷轴 (slot 2, after 九霄仙剑 & 天兽令 or slot 1) opens Secret Realm sheet!
    let (tr_items, _) = render_inventory(&empty_world, &assets, &mut v3);
    let scroll_rect = tr_items
        .nodes
        .iter()
        .find(|n| {
            n.id.starts_with("inventory.v3_stack.")
                && n.paint.iter().any(|p| matches!(p, xlqy_testkit::UiPaintTrace::Text { value, .. } if value == "秘境卷轴"))
        })
        .and_then(|n| n.rect)
        .expect("秘境卷轴 tile must render in unified bag");
    let sp = egui::pos2(
        (scroll_rect.x as f32 + scroll_rect.width as f32 * 0.5) / 100.0,
        (scroll_rect.y as f32 + scroll_rect.height as f32 * 0.5) / 100.0,
    );
    for step in [None, Some(true), Some(false)] {
        let mut tr = UiRenderTree::default();
        let mut evs = vec![egui::Event::PointerMoved(sp)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: sp,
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
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut tr);
                view::draw(ui, &mut frame, &assets, &empty_world, inv, false, false, &mut v3);
            },
        );
    }
    assert!(
        v3.secret_realm_open,
        "clicking 秘境卷轴 in bag must open secret realm sheet"
    );
    crate::runtime::inbox::v3::reset();
}

#[test]
fn the_open_item_menu_suppresses_the_bag_hint_without_stopping_the_hover() {
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::reset();
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let world = world();
    let slot = layout::bag(0);
    let center = egui::pos2(slot.0 + slot.2 * 0.5, slot.1 + slot.3 * 0.5);

    let run = |menu_open: bool| {
        let view_state = xlqy_core::build_view(&model(menu_open, &world), &world);
        let inventory = view_state.inventory.as_ref().expect("inventory view");
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let mut v3 = V3HudState::default();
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
                    false,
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
fn inventory_money_bar_never_overflows_across_all_magnitudes_and_clears_buttons() {
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::reset();

    // 1. Geometry contract: footer elements sit strictly inside panel borders,
    //    clear of the bottom pink corner gems (x<=503, x>=786) and with zero overlap.
    let (fb_x, fb_y, fb_w, fb_h) = layout::FOOTER_BACKING;
    assert!(fb_x >= 504.0 && fb_x + fb_w <= 785.0);
    assert!(fb_y >= 365.0 && fb_y + fb_h <= 388.0);
    let (gb_x, gb_y, gb_w, gb_h) = layout::GOLD_BOX;
    let (gi_x, gi_y, gi_w, gi_h) = layout::GOLD_ICON;
    let (gt_x, gt_y, gt_w, gt_h) = layout::GOLD_TEXT;
    assert!(gi_x >= gb_x && gi_x + gi_w < gt_x, "coin icon sits left of gold text inside box");
    assert!(gt_x + gt_w <= gb_x + gb_w, "gold text stays strictly inside GOLD_BOX");
    assert!(gi_y >= gb_y && gi_y + gi_h <= gb_y + gb_h);
    assert!(gt_y >= gb_y && gt_y + gt_h <= gb_y + gb_h);
    assert!(gb_x + gb_w < layout::VENDING.0, "GOLD_BOX clears VENDING button");
    assert!(
        layout::VENDING.0 + layout::VENDING.2 < layout::LOCK.0,
        "VENDING clears LOCK button"
    );
    assert!(
        layout::LOCK.0 + layout::LOCK.2 <= 785.0,
        "LOCK clears bottom-right corner gem"
    );

    // 2. Real font-galley width check across every order of magnitude up to i64::MAX
    let cases: &[(i64, &str)] = &[
        (0, "0"),
        (99_960, "99,960"),
        (9_999_999, "9,999,999"),
        (10_000_000, "1000万"),
        (12_345_678, "1234.56万"),
        (100_000_000, "1亿"),
        (123_456_789, "1亿2345万"),
        (999_999_999_999, "9999亿9999万"),
        (1_234_567_890_000, "1.23万亿"),
        (i64::MAX, "9223372.03万亿"),
    ];
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let assets = ScreenAssets::default();

    for &(gold_val, expected_label) in cases {
        let mut w = WorldSnapshot::default();
        w.char.gold = gold_val;
        let view_state = xlqy_core::build_view(&model(false, &w), &w);
        let inventory = view_state.inventory.as_ref().expect("inventory view");
        let mut trace = UiRenderTree::default();
        let mut events = Vec::new();
        let mut v3 = V3HudState::default();
        let mut measured_galley_w = 0.0_f32;
        let mut box_inner_w = 0.0_f32;

        let _ = context.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
                view::draw(ui, &mut frame, &assets, &w, inventory, false, false, &mut v3);
                box_inner_w = frame
                    .rect(layout::GOLD_TEXT.0, layout::GOLD_TEXT.1, layout::GOLD_TEXT.2, layout::GOLD_TEXT.3)
                    .width();
                let scale = frame.plane.scale;
                drop(frame);

                let gold_node = trace
                    .nodes
                    .iter()
                    .find(|n| n.id == "inventory.gold")
                    .expect("inventory.gold node");
                let (txt, pt) = match gold_node.paint.first().expect("gold text paint") {
                    xlqy_testkit::UiPaintTrace::Text {
                        value,
                        font_size_centi,
                        ..
                    } => (value.clone(), *font_size_centi as f32 / 100.0),
                    other => panic!("expected text paint, got {other:?}"),
                };
                assert_eq!(txt, expected_label, "compact formatting mismatch for {gold_val}");
                measured_galley_w = ui.fonts_mut(|f| {
                    f.layout_no_wrap(txt, egui::FontId::proportional(pt * scale), egui::Color32::WHITE)
                        .size()
                        .x
                });
            },
        );
        assert!(
            measured_galley_w <= box_inner_w + 0.5,
            "gold `{expected_label}` ({gold_val}) overflowed GOLD_TEXT: galley={measured_galley_w:.1}px > box={box_inner_w:.1}px"
        );
    }

    // 3. Hovering GOLD_BOX displays the exact full comma-grouped amount
    let mut w = WorldSnapshot::default();
    w.char.gold = 123_456_789;
    let view_state = xlqy_core::build_view(&model(false, &w), &w);
    let inventory = view_state.inventory.as_ref().expect("inventory view");
    let mut trace = UiRenderTree::default();
    let mut events = Vec::new();
    let mut v3 = V3HudState::default();
    let hover_pt = egui::pos2(gb_x + gb_w * 0.5, gb_y + gb_h * 0.5);
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![egui::Event::PointerMoved(hover_pt)],
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            view::draw(ui, &mut frame, &assets, &w, inventory, false, false, &mut v3);
        },
    );
    let all_text = all_painted_text(&trace).join(" | ");
    assert!(
        all_text.contains("123,456,789 钱"),
        "hovering gold box must show exact comma-grouped gold: {all_text}"
    );
}

#[test]
fn scheme_a_preserves_spatial_slots_sorts_on_click_and_deep_links_native_pet_to_workshop() {
    use crate::screen_ui::v3_panels::WorkshopTarget;
    use xlqy_core::activity_hub::ActivityHubEvent;

    let mut w = WorldSnapshot::default();
    w.bag.push(ItemInstance {
        i: 17,
        name: "仙玄剑".into(),
        qty: 1,
        equippable: true,
        equip_slot: 0,
        item_class: 3,
        ..Default::default()
    });
    w.bag.push(ItemInstance {
        i: 5,
        name: "雪刃虎".into(),
        pet_name: "背包小虎".into(),
        pet_level: 35,
        qty: 1,
        equippable: true,
        equip_slot: 9,
        item_class: 3,
        ..Default::default()
    });
    let assets = ScreenAssets::default();
    let mut v3 = V3HudState::default();
    let (trace, _) = render_inventory(&w, &assets, &mut v3);

    // 1. Native bag[17] MUST stay at exact spatial coordinate layout::bag(17) in `全部` view!
    let slot17 = trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.bag.17")
        .and_then(|n| n.rect)
        .expect("native bag[17] rendered");
    let (exp_x, exp_y, _, _) = layout::bag(17);
    assert!(
        ((slot17.x as f32 / 100.0) - exp_x).abs() < 1.5
            && ((slot17.y as f32 / 100.0) - exp_y).abs() < 1.5,
        "bag[17] must preserve exact spatial cell ({exp_x}, {exp_y}), got ({}, {})",
        slot17.x as f32 / 100.0,
        slot17.y as f32 / 100.0
    );

    // 2. Clicking empty cell 23 dispatches exact SlotRef::Bag(23) (NOT slot 0)!
    let empty23 = trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.bag.23")
        .and_then(|n| n.rect)
        .expect("empty cell 23");
    let p23 = egui::pos2(
        (empty23.x as f32 + empty23.width as f32 * 0.5) / 100.0,
        (empty23.y as f32 + empty23.height as f32 * 0.5) / 100.0,
    );
    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view_state = xlqy_core::build_view(&model(false, &w), &w);
    let inv = view_state.inventory.as_ref().expect("inv");
    let mut click_evs = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut evs = vec![egui::Event::PointerMoved(p23)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: p23,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let mut tr = UiRenderTree::default();
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: evs,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut click_evs, &mut tr);
                view::draw(ui, &mut frame, &assets, &w, inv, false, true, &mut v3);
            },
        );
    }
    assert!(
        click_evs.iter().any(|e| matches!(e, UiEvent::SlotClicked { slot: SlotRef::Bag(23), .. })),
        "clicking empty cell 23 in spatial All view must target Bag(23)"
    );

    // 3. Clicking toolbar 「排序」 button dispatches workshop:sort_bag!
    let sort_rect = trace
        .nodes
        .iter()
        .find(|n| n.id == "inventory.sort")
        .and_then(|n| n.rect)
        .expect("inventory.sort button");
    let ps = egui::pos2(
        (sort_rect.x as f32 + sort_rect.width as f32 * 0.5) / 100.0,
        (sort_rect.y as f32 + sort_rect.height as f32 * 0.5) / 100.0,
    );
    let mut sort_evs = Vec::new();
    for step in [None, Some(true), Some(false)] {
        let mut evs = vec![egui::Event::PointerMoved(ps)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: ps,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let mut tr = UiRenderTree::default();
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: evs,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut sort_evs, &mut tr);
                view::draw(ui, &mut frame, &assets, &w, inv, false, false, &mut v3);
            },
        );
    }
    assert!(
        sort_evs.iter().any(|e| matches!(
            e,
            UiEvent::ActivityHub(ActivityHubEvent::OpenAmbassadorPage(k)) if k == "workshop:sort_bag"
        )),
        "clicking 排序 must dispatch workshop:sort_bag"
    );

    // 4. Native right-click menu on bagged pet bag[5] renders 「去工坊养成」 and deep-links!
    let menu = xlqy_core::ItemMenuView {
        slot: SlotRef::Bag(5),
        item_name: "雪刃虎".into(),
        x: 540.0,
        y: 220.0,
        rows: vec![xlqy_core::ItemMenuRowView { index: 0, label: "装备" }],
    };
    let mut menu_tr = UiRenderTree::default();
    let mut menu_evs = Vec::new();
    let _ = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            ..Default::default()
        },
        |ui| {
            let mut interactive = Vec::new();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut menu_evs, &mut menu_tr);
            view::draw_item_menu_with_v3(ui, &mut frame, &menu, Some(&w), Some(&mut v3));
        },
    );
    let ws_rect = menu_tr
        .nodes
        .iter()
        .find(|n| n.id == "inventory.item-menu.workshop")
        .and_then(|n| n.rect)
        .expect("workshop deep-link row on bagged pet");
    let pw = egui::pos2(
        (ws_rect.x as f32 + ws_rect.width as f32 * 0.5) / 100.0,
        (ws_rect.y as f32 + ws_rect.height as f32 * 0.5) / 100.0,
    );
    for step in [None, Some(true), Some(false)] {
        let mut evs = vec![egui::Event::PointerMoved(pw)];
        if let Some(pressed) = step {
            evs.push(egui::Event::PointerButton {
                pos: pw,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        let mut tr = UiRenderTree::default();
        let _ = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(bounds),
                events: evs,
                ..Default::default()
            },
            |ui| {
                let mut interactive = Vec::new();
                let mut frame = ScreenFrame::new(plane, &mut interactive, &mut menu_evs, &mut tr);
                view::draw_item_menu_with_v3(ui, &mut frame, &menu, Some(&w), Some(&mut v3));
            },
        );
    }
    assert!(v3.alchemy_open && v3.alchemy_tab == 4);
    assert_eq!(v3.workshop_selected_pet_mount, Some(WorkshopTarget::Bag(5)));
}

/// Open the menu of an item in the ordinary bag and click its link.
fn click_item_menu_link(name: &str) -> V3HudState {
    let mut world = WorldSnapshot::default();
    world.bag.push(xlqy_core::ItemInstance {
        i: 5,
        name: name.into(),
        qty: 1,
        ..Default::default()
    });
    let menu = xlqy_core::ItemMenuView {
        slot: SlotRef::Bag(5),
        item_name: name.into(),
        x: 540.0,
        y: 220.0,
        rows: vec![],
    };
    let ctx = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let mut v3 = V3HudState::default();
    let at = egui::pos2(570.0, 235.0);
    for pressed in [None, Some(true), Some(false)] {
        let mut events = vec![egui::Event::PointerMoved(at)];
        events.extend(pressed.map(|pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }));
        let input = egui::RawInput {
            screen_rect: Some(bounds),
            events,
            ..Default::default()
        };
        let _ = ctx.run_ui(input, |ui| {
            let (mut rects, mut out, mut trace) = (vec![], vec![], UiRenderTree::default());
            let mut frame = ScreenFrame::new(plane, &mut rects, &mut out, &mut trace);
            view::draw_item_menu_with_v3(ui, &mut frame, &menu, Some(&world), Some(&mut v3));
        });
    }
    v3
}

#[test]
fn the_token_and_the_scroll_open_their_windows_from_the_ordinary_bag() {
    // Act
    let token = click_item_menu_link("天兽令");
    let scroll = click_item_menu_link("秘境卷轴");

    // Assert
    assert!(token.gacha_open && !token.secret_realm_open);
    assert!(scroll.secret_realm_open && !scroll.gacha_open);
}

/// The live report 「装备看不到属性」: what drops in 3.0 lies in 3.0's own bag,
/// and its card named only the random attributes.
#[test]
fn hovering_a_dropped_piece_shows_its_base_attributes() {
    // Arrange
    let _guard = lock_v3_inbox();
    crate::runtime::inbox::v3::reset();
    let world = WorldSnapshot {
        item_defs: vec![ItemDef {
            definition_id: "item/staff".into(),
            name: "寒戈杖".into(),
            kind: ItemKind::Weapon,
            equip_slot: 6,
            req: xlqy_core::ItemReq { level: 60, ..Default::default() },
            stats: xlqy_core::ItemStats {
                attack: [100, 40, 0, 0, 0, 0],
                durability_max: 100,
                ..Default::default()
            },
            ..Default::default()
        }]
        .into(),
        ..Default::default()
    };
    crate::runtime::inbox::v3::set_for_test(V3LiveState {
        equips: vec![UiEquipEntry {
            item_uid: 7,
            name: "寒戈杖".into(),
            level: 60,
            affixes: vec![UiAffixLine {
                id: "lifesteal".into(),
                label: "攻击吸血 +6%".into(),
                value: 6,
                unit: String::new(),
                is_gold: false,
            }],
            ..Default::default()
        }],
        ..Default::default()
    });
    let context = egui::Context::default();
    let bounds = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(800.0, 600.0));
    let plane = SourcePlane::from_viewport(bounds);
    let view_state = xlqy_core::build_view(&model(false, &world), &world);
    let inventory = view_state.inventory.as_ref().expect("inventory view");
    let cell = layout::bag(0);
    let mut trace = UiRenderTree::default();

    // Act
    let _ = context.run_ui(
        egui::RawInput {
            screen_rect: Some(bounds),
            events: vec![egui::Event::PointerMoved(egui::pos2(cell.0 + 18.0, cell.1 + 18.0))],
            ..Default::default()
        },
        |ui| {
            let (mut interactive, mut events) = (Vec::new(), Vec::new());
            let mut v3 = V3HudState::default();
            let mut frame = ScreenFrame::new(plane, &mut interactive, &mut events, &mut trace);
            let assets = ScreenAssets::default();
            view::draw(ui, &mut frame, &assets, &world, inventory, false, false, &mut v3);
        },
    );
    crate::runtime::inbox::v3::reset();

    // Assert
    let card = trace.nodes.iter().find(|node| node.id == "inventory.hover_card");
    let shown: Vec<&str> = card
        .expect("a hovered piece has a card")
        .paint
        .iter()
        .filter_map(|paint| match paint {
            xlqy_testkit::UiPaintTrace::Text { value, .. } => Some(value.as_str()),
            _ => None,
        })
        .collect();
    println!("the card: {shown:#?}");
    for line in ["需要等级 60", "增加物攻 140", "增加法攻 56"] {
        assert!(shown.contains(&line), "no {line} in {shown:?}");
    }
    assert!(shown.iter().any(|line| line.contains("攻击吸血 +6%")), "{shown:?}");
}
