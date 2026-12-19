//! Canonical inventory geometry extracted from the original client, with the
//! approved 32px paging toolbar kept as a separately attributed extension.

use xlqy_testkit::{
    compare_declaration_coverage, ContractProvenance, LogicalRect, UiComponentContract, UiContract,
    UiDeclarationCoverageReport, UiDeclarationDecision, UiDeclarationDisposition, UiImageMode,
    UiNodeContract, UiNodeKind, UiObservationPolicy, UiPaintTrace, UiSourceDeclaration,
};

const ORIGIN_X: f32 = 490.0;
const ORIGIN_Y: f32 = 18.0;

const EQUIPMENT: [(f32, f32); 10] = [
    (107.0, 34.0),
    (107.0, 76.0),
    (148.0, 57.0),
    (148.0, 101.0),
    (107.0, 118.0),
    (67.0, 76.0),
    (67.0, 118.0),
    (67.0, 34.0),
    (26.0, 101.0),
    (26.0, 57.0),
];

const ATTRIBUTES: [(f32, f32); 6] = [
    (245.0, 45.0),
    (245.0, 63.0),
    (245.0, 81.0),
    (245.0, 99.0),
    (245.0, 117.0),
    (245.0, 135.0),
];

fn rect(x: f32, y: f32, width: f32, height: f32) -> LogicalRect {
    LogicalRect::from_f32(ORIGIN_X + x, ORIGIN_Y + y, width, height)
}

fn layout(
    id: impl Into<String>,
    source: ContractProvenance,
    parent: impl Into<String>,
    kind: UiNodeKind,
    value: LogicalRect,
) -> UiNodeContract {
    UiNodeContract::layout(id, source, parent, kind, value)
}

pub fn reference_contract() -> UiContract {
    let mut nodes = Vec::new();
    let mut window = layout(
        "window.Inventory",
        ContractProvenance::OriginalClient,
        "ui.screen-tree",
        UiNodeKind::Window,
        rect(0.0, 0.0, 309.0, 408.0),
    );
    window.declared_z = Some(100);
    nodes.push(window);

    let mut panel = layout(
        "inventory.panel",
        ContractProvenance::OriginalManifest,
        "window.Inventory",
        UiNodeKind::Image,
        rect(0.0, 0.0, 309.0, 376.0),
    );
    panel.paint = Some(vec![UiPaintTrace::Image {
        asset_id: "panel-inventory".into(),
        mode: UiImageMode::Exact,
    }]);
    panel.components = Some(UiComponentContract {
        image_present: Some(true),
        image_path_suffix: Some("assets/ui/items/panel-inventory_f000.png".into()),
        image_mode: Some(UiImageMode::Exact),
        image_tint: Some("#ffffffff".into()),
        image_asset_state: Some("Loaded".into()),
        image_decoded_size: Some([309, 376]),
        background_present: Some(true),
        background_color: Some("#00000000".into()),
        border_present: Some(true),
        border_colors: Some(std::array::from_fn(|_| "#00000000".into())),
        ..UiComponentContract::default()
    });
    nodes.push(panel);

    let mut close = layout(
        "window.Inventory.close",
        ContractProvenance::OriginalManifest,
        "window.Inventory",
        UiNodeKind::Button,
        rect(289.0, 10.0, 15.0, 15.0),
    );
    close.paint = Some(vec![UiPaintTrace::Image {
        asset_id: "button-close".into(),
        mode: UiImageMode::Exact,
    }]);
    close.interaction = Some("typed_ui_event".into());
    close.components = Some(UiComponentContract {
        image_present: Some(true),
        image_path_suffix: Some("assets/ui/items/button-close_f000.png".into()),
        image_mode: Some(UiImageMode::Exact),
        image_tint: Some("#ffffffff".into()),
        image_asset_state: Some("Loaded".into()),
        image_decoded_size: Some([15, 15]),
        background_present: Some(true),
        background_color: Some("#00000000".into()),
        border_present: Some(true),
        border_colors: Some(std::array::from_fn(|_| "#00000000".into())),
        button_present: Some(true),
        pickable_hoverable: Some(true),
        interaction_disabled: Some(false),
        ..UiComponentContract::default()
    });
    nodes.push(close);

    nodes.push(UiNodeContract {
        id: "inventory.equipment".into(),
        provenance: ContractProvenance::OriginalClient,
        parent_id: Some("window.Inventory".into()),
        kind: Some(UiNodeKind::Container),
        rect: None,
        clip_rect: None,
        declared_z: None,
        computed_order: None,
        require_trace_metadata: true,
        visible: Some(true),
        paint: None,
        interaction: None,
        components: None,
    });
    for (index, (x, y)) in EQUIPMENT.into_iter().enumerate() {
        let mut slot = layout(
            format!("inventory.equip.{index}"),
            ContractProvenance::OriginalClient,
            "inventory.equipment",
            UiNodeKind::Slot,
            rect(x, y, 35.0, 35.0),
        );
        slot.interaction = Some("typed_ui_event".into());
        slot.components = Some(UiComponentContract {
            button_present: Some(true),
            ..UiComponentContract::default()
        });
        nodes.push(slot);
    }

    for (index, (x, y)) in ATTRIBUTES.into_iter().enumerate() {
        nodes.push(layout(
            format!("inventory.attribute.{index}"),
            ContractProvenance::OriginalClient,
            "window.Inventory",
            UiNodeKind::Text,
            rect(x, y, 55.0, 13.0),
        ));
    }
    let mut gold_icon = layout(
        "inventory.gold-icon",
        ContractProvenance::OriginalManifest,
        "window.Inventory",
        UiNodeKind::Image,
        rect(108.0, 350.0, 16.0, 15.0),
    );
    gold_icon.paint = Some(vec![UiPaintTrace::Image {
        asset_id: "icon-gold".into(),
        mode: UiImageMode::Exact,
    }]);
    gold_icon.components = Some(UiComponentContract {
        image_present: Some(true),
        image_path_suffix: Some("assets/ui/items/icon-gold_f000.png".into()),
        image_mode: Some(UiImageMode::Exact),
        image_tint: Some("#ffffffff".into()),
        image_asset_state: Some("Loaded".into()),
        image_decoded_size: Some([16, 15]),
        background_present: Some(true),
        background_color: Some("#00000000".into()),
        border_present: Some(true),
        border_colors: Some(std::array::from_fn(|_| "#00000000".into())),
        ..UiComponentContract::default()
    });
    nodes.push(gold_icon);
    nodes.push(layout(
        "inventory.gold-value",
        ContractProvenance::OriginalClient,
        "window.Inventory",
        UiNodeKind::Text,
        rect(131.0, 352.0, 120.0, 13.0),
    ));

    nodes.push(UiNodeContract {
        id: "inventory.bag".into(),
        provenance: ContractProvenance::OriginalClient,
        parent_id: Some("window.Inventory".into()),
        kind: Some(UiNodeKind::Container),
        rect: None,
        clip_rect: None,
        declared_z: None,
        computed_order: None,
        require_trace_metadata: true,
        visible: Some(true),
        paint: None,
        interaction: None,
        components: None,
    });
    for local in 0..40_u32 {
        let mut slot = layout(
            format!("inventory.bag.{local}"),
            ContractProvenance::OriginalClient,
            "inventory.bag",
            UiNodeKind::Slot,
            rect(
                7.0 + (local % 8) as f32 * 37.0,
                161.0 + (local / 8) as f32 * 37.0,
                36.0,
                36.0,
            ),
        );
        slot.interaction = Some("typed_ui_event".into());
        slot.components = Some(UiComponentContract {
            button_present: Some(true),
            ..UiComponentContract::default()
        });
        nodes.push(slot);
    }

    nodes.push(layout(
        "inventory.actions",
        ContractProvenance::ApprovedExtension,
        "window.Inventory",
        UiNodeKind::Container,
        rect(0.0, 376.0, 309.0, 32.0),
    ));
    for (id, x, width, kind) in [
        ("inventory.previous-page", 7.0, 65.0, UiNodeKind::Button),
        ("inventory.page-label", 78.0, 65.0, UiNodeKind::Text),
        ("inventory.next-page", 149.0, 65.0, UiNodeKind::Button),
        ("inventory.sort", 220.0, 82.0, UiNodeKind::Button),
    ] {
        let mut node = layout(
            id,
            ContractProvenance::ApprovedExtension,
            "inventory.actions",
            kind,
            rect(x, 382.0, width, 20.0),
        );
        if kind == UiNodeKind::Button {
            node.interaction = Some("typed_ui_event".into());
            node.components = Some(UiComponentContract {
                button_present: Some(true),
                ..UiComponentContract::default()
            });
        }
        nodes.push(node);
    }

    UiContract {
        id: "inventory/original-layout".into(),
        logical_size: [800, 600],
        scope_prefixes: vec!["window.Inventory".into(), "inventory.".into()],
        reject_unexpected_nodes: true,
        observation_policy: UiObservationPolicy {
            // Layout-only wrappers are still being classified screen by
            // screen. Paint and interaction must already be fully explained.
            reject_unobserved_layout: false,
            reject_unobserved_paint: true,
            reject_unobserved_interaction: true,
            reject_invalid_ownership: true,
        },
        nodes,
    }
}

/// Adds state-dependent equipment composition to the fixed source geometry.
/// Empty slots deliberately carry no placeholder label. Occupied slots require
/// the typed item identity on the slot and an exact 35x35 icon paint node.
pub fn reference_contract_for(view: &crate::ui::InventoryView) -> UiContract {
    let mut contract = reference_contract();
    let page_start = view.bag_page.max(0) * i64::from(crate::ui::BAG_PAGE_SLOTS);
    for cell in &view.bag {
        let local = cell.index - page_start;
        if !(0..i64::from(crate::ui::BAG_PAGE_SLOTS)).contains(&local) {
            continue;
        }
        let slot = contract
            .nodes
            .iter_mut()
            .find(|node| node.id == format!("inventory.bag.{local}"))
            .expect("all forty bag slots are in the base contract");
        slot.paint = Some(vec![UiPaintTrace::ItemSlot {
            container: "bag".into(),
            index: cell.index.max(0) as u32,
            item_id: cell.item.as_ref().map(|item| item.name.clone()),
            icon_id: cell
                .item
                .as_ref()
                .filter(|item| !item.icon.is_empty())
                .map(|item| item.icon.clone()),
            quantity: cell.item.as_ref().map_or(0, |item| item.qty.max(0) as u32),
            enchant: cell
                .item
                .as_ref()
                .map_or(0, |item| item.enchant.max(0) as u32),
        }]);
    }
    for (id, disabled) in [
        ("inventory.previous-page", view.bag_page <= 0),
        ("inventory.next-page", view.bag_page + 1 >= view.bag_pages),
        ("inventory.sort", false),
    ] {
        let node = contract
            .nodes
            .iter_mut()
            .find(|node| node.id == id)
            .expect("toolbar controls are in the base contract");
        let components = node
            .components
            .get_or_insert_with(UiComponentContract::default);
        components.interaction_disabled = Some(disabled);
        components.pickable_hoverable = Some(!disabled);
    }
    for (index, cell) in view.equip.iter().enumerate().take(EQUIPMENT.len()) {
        let slot_id = format!("inventory.equip.{index}");
        let slot = contract
            .nodes
            .iter_mut()
            .find(|node| node.id == slot_id)
            .expect("all ten equipment slots are in the base contract");
        slot.paint = Some(vec![UiPaintTrace::ItemSlot {
            container: "equipment".into(),
            index: index as u32,
            item_id: cell.item.as_ref().map(|item| item.name.clone()),
            icon_id: cell
                .item
                .as_ref()
                .filter(|item| !item.icon.is_empty())
                .map(|item| item.icon.clone()),
            quantity: cell.item.as_ref().map_or(0, |item| item.qty.max(0) as u32),
            enchant: cell
                .item
                .as_ref()
                .map_or(0, |item| item.enchant.max(0) as u32),
        }]);
        if let Some(item) = cell.item.as_ref().filter(|item| !item.icon.is_empty()) {
            let (x, y) = EQUIPMENT[index];
            let mut icon = layout(
                format!("{slot_id}.icon"),
                ContractProvenance::OriginalClient,
                slot_id.clone(),
                UiNodeKind::Image,
                rect(x, y, 35.0, 35.0),
            );
            icon.paint = Some(vec![UiPaintTrace::Image {
                asset_id: item.icon.clone(),
                mode: UiImageMode::Exact,
            }]);
            icon.components = Some(UiComponentContract {
                image_present: Some(true),
                image_path_suffix: Some(format!("/asset/{}", item.icon)),
                image_mode: Some(UiImageMode::Exact),
                image_tint: Some("#ffffffff".into()),
                background_present: Some(true),
                background_color: Some("#00000000".into()),
                border_present: Some(true),
                border_colors: Some(std::array::from_fn(|_| "#00000000".into())),
                ..UiComponentContract::default()
            });
            contract.nodes.push(icon);
        }
        if let Some(item) = cell.item.as_ref().filter(|item| item.enchant > 0) {
            let (x, y) = EQUIPMENT[index];
            let value = format!("+{}", item.enchant);
            let mut badge = layout(
                format!("{slot_id}.enchant"),
                ContractProvenance::OriginalClient,
                slot_id.clone(),
                UiNodeKind::Text,
                rect(x, y, 34.0, 13.0),
            );
            badge.paint = Some(vec![UiPaintTrace::Text {
                value,
                role: "item.enchant".into(),
                font_size_centi: 1200,
                color: "item.enchant".into(),
            }]);
            contract.nodes.push(badge);
        }
        if let Some(item) = cell.item.as_ref().filter(|item| item.qty > 1) {
            let (x, y) = EQUIPMENT[index];
            let value = item.qty.to_string();
            let width = value.chars().count() as f32 * 6.0 + 2.0;
            let mut badge = layout(
                format!("{slot_id}.quantity"),
                ContractProvenance::OriginalClient,
                slot_id.clone(),
                UiNodeKind::Text,
                rect(x + 35.0 - width, y + 22.0, width, 13.0),
            );
            badge.paint = Some(vec![UiPaintTrace::Text {
                value,
                role: "item.quantity".into(),
                font_size_centi: 1200,
                color: "item.quantity".into(),
            }]);
            contract.nodes.push(badge);
        }
    }
    contract
}

pub fn declaration_coverage_for(view: &crate::ui::InventoryView) -> UiDeclarationCoverageReport {
    let contract = reference_contract_for(view);
    let source = "assets/ui/items/manifest.json";
    let mut declarations = vec![
        UiSourceDeclaration {
            id: "items.panel-inventory".into(),
            source: source.into(),
        },
        UiSourceDeclaration {
            id: "items.button-close".into(),
            source: source.into(),
        },
        UiSourceDeclaration {
            id: "items.icon-gold".into(),
            source: source.into(),
        },
        UiSourceDeclaration {
            id: "original-client.inventory-layout".into(),
            source: "original client inventory geometry and hit regions".into(),
        },
        UiSourceDeclaration {
            id: "approved.inventory-toolbar".into(),
            source: "approved paging and sorting extension".into(),
        },
    ];
    let original_client_nodes = contract
        .nodes
        .iter()
        .filter(|node| node.provenance == ContractProvenance::OriginalClient)
        .map(|node| node.id.clone())
        .collect();
    let approved_nodes = contract
        .nodes
        .iter()
        .filter(|node| node.provenance == ContractProvenance::ApprovedExtension)
        .map(|node| node.id.clone())
        .collect();
    let mut decisions = vec![
        UiDeclarationDecision {
            declaration_id: "items.panel-inventory".into(),
            disposition: UiDeclarationDisposition::ContractNodes {
                node_ids: vec!["inventory.panel".into()],
            },
        },
        UiDeclarationDecision {
            declaration_id: "items.button-close".into(),
            disposition: UiDeclarationDisposition::ContractNodes {
                node_ids: vec!["window.Inventory.close".into()],
            },
        },
        UiDeclarationDecision {
            declaration_id: "items.icon-gold".into(),
            disposition: UiDeclarationDisposition::ContractNodes {
                node_ids: vec!["inventory.gold-icon".into()],
            },
        },
        UiDeclarationDecision {
            declaration_id: "original-client.inventory-layout".into(),
            disposition: UiDeclarationDisposition::ContractNodes {
                node_ids: original_client_nodes,
            },
        },
        UiDeclarationDecision {
            declaration_id: "approved.inventory-toolbar".into(),
            disposition: UiDeclarationDisposition::ApprovedReplacement {
                node_ids: approved_nodes,
                rationale: xlqy_core::tr!("用户批准在原物品栏下方新增分页、页码和整理工具栏").into(),
            },
        },
    ];
    for (index, cell) in view.equip.iter().enumerate().take(EQUIPMENT.len()) {
        let Some(item) = cell.item.as_ref().filter(|item| !item.icon.is_empty()) else {
            continue;
        };
        let declaration_id = format!("item-catalogue.equip.{index}.{}", item.icon);
        declarations.push(UiSourceDeclaration {
            id: declaration_id.clone(),
            source: "typed item catalogue icon identity".into(),
        });
        decisions.push(UiDeclarationDecision {
            declaration_id,
            disposition: UiDeclarationDisposition::ContractNodes {
                node_ids: vec![format!("inventory.equip.{index}.icon")],
            },
        });
    }
    compare_declaration_coverage(&declarations, &decisions, &contract)
}

#[cfg(test)]
mod tests {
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
            bag_pages: 5,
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
}
