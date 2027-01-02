use super::*;

fn empty_view() -> crate::ui::InventoryView {
    crate::ui::InventoryView {
        equip: (0..10)
            .map(|index| crate::ui::EquipCell {
                slot: index.to_string(),
                item: None,
            })
            .collect(),
        bag_page: 0,
        bag_pages: i64::from(xlqy_core::BAG_PAGE_COUNT),
        bag: Vec::new(),
        gold: 0,
        attributes: [0; 6],
        shop_service: None,
    }
}

#[test]
fn reference_keeps_original_panel_and_all_40_visible_bag_slots() {
    let contract = reference_contract();
    assert_eq!(contract.logical_size, [800, 600]);
    assert_eq!(
        contract
            .nodes
            .iter()
            .find(|node| node.id == "window.Inventory")
            .unwrap()
            .rect,
        Some(LogicalRect::from_f32(490.0, 18.0, 309.0, 408.0))
    );
    assert_eq!(
        contract
            .nodes
            .iter()
            .filter(|node| node.id.starts_with("inventory.bag.") && node.id != "inventory.bag")
            .count(),
        40
    );
}

#[test]
fn empty_equipment_slots_never_expect_placeholder_text() {
    let view = empty_view();
    let contract = reference_contract_for(&view);
    let head = contract
        .nodes
        .iter()
        .find(|node| node.id == "inventory.equip.0")
        .unwrap();
    assert_eq!(
        head.paint,
        Some(vec![UiPaintTrace::ItemSlot {
            container: "equipment".into(),
            index: 0,
            item_id: None,
            icon_id: None,
            quantity: 0,
            enchant: 0,
        }])
    );
    assert!(!contract
        .nodes
        .iter()
        .any(|node| node.id == "inventory.equip.0.icon"));
}

#[test]
fn occupied_equipment_contract_includes_exact_icon_and_badges() {
    let mut view = empty_view();
    view.equip[0].item = Some(crate::ui::ItemView {
        name: "测试神兵".into(),
        icon: "item-visual/test".into(),
        qty: 12,
        enchant: 9,
        item_class: 4,
        gold_affix_count: 0,
        has_v3_enchant: false,
        equip_kind: Some(0),
        equippable: true,
        usable: false,
    });
    let contract = reference_contract_for(&view);
    for id in [
        "inventory.equip.0.icon",
        "inventory.equip.0.enchant",
        "inventory.equip.0.quantity",
    ] {
        assert!(contract.nodes.iter().any(|node| node.id == id), "{id}");
    }
    assert!(declaration_coverage_for(&view).passed);
}

#[test]
fn empty_inventory_declaration_ledger_is_complete() {
    let report = declaration_coverage_for(&empty_view());
    assert!(report.passed, "{:?}", report.diffs);
    assert_eq!(report.declaration_count, 5);
    assert_eq!(report.decision_count, 5);
}
