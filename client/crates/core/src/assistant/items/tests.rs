use super::*;
use crate::{ItemDef, ItemInstance, ItemKind, ServerAction, WorldSnapshot};

fn world() -> WorldSnapshot {
    WorldSnapshot {
        bag: vec![ItemInstance {
            i: 43,
            definition_id: "item/source".into(),
            name: "物品显示名称".into(),
            qty: 3,
            wear: 41,
            item_class: 3,
            wu_xing: 4,
            sale_price: 99999,
            ..Default::default()
        }],
        item_defs: vec![ItemDef {
            definition_id: "item/source".into(),
            name: "物品原名".into(),
            kind: ItemKind::Food,
            req: crate::ItemReq {
                level: 20,
                ..Default::default()
            },
            source_cost: Some(101),
            description: "原始说明".into(),
            ..Default::default()
        }].into(),
        ..Default::default()
    }
}

fn selected(world: &WorldSnapshot) -> ItemListModel {
    ItemListModel {
        container: ItemContainer::Bag,
        selected: Some(ItemSelection {
            container: ItemContainer::Bag,
            item: world.bag[0].clone(),
        }),
        ..Default::default()
    }
}

#[test]
fn nine_columns_use_source_identity_and_half_cost_not_stall_price() {
    // Arrange
    let world = world();
    // Act
    let view = project_items(&selected(&world), &world);
    // Assert
    assert_eq!(
        view.rows[0].columns,
        [
            "物品显示名称",
            "食物",
            "3",
            "20",
            "50",
            "仙器",
            "火",
            "41",
            "原始说明"
        ]
    );
    assert!(view.rows[0].selected);
    assert_eq!(view.selected.unwrap().item.i, 43);
}

#[test]
fn six_containers_project_their_own_items_and_never_the_trade_partner() {
    for container in ItemContainer::ALL {
        // Arrange
        let mut world = world();
        let item = world.bag.remove(0);
        match container {
            ItemContainer::Equipment => world.equip.push(item),
            ItemContainer::Bag => world.bag.push(item),
            ItemContainer::Storage => world.store.push(item),
            ItemContainer::Sale => world.sale.push(item),
            ItemContainer::Craft => world.craft.push(item),
            ItemContainer::Trade => world.trade.mine.items.push(item),
        }
        world.trade.theirs.items.push(ItemInstance {
            name: "对方物品".into(),
            ..Default::default()
        });
        let model = ItemListModel {
            container,
            ..Default::default()
        };
        // Act
        let view = project_items(&model, &world);
        // Assert
        assert_eq!(view.rows.len(), 1);
        assert_eq!(view.rows[0].columns[0], "物品显示名称");
        assert!(view.selected.is_none());
    }
}

#[test]
fn unknown_or_duplicate_definition_never_matches_by_name() {
    for duplicate in [false, true] {
        // Arrange
        let mut world = world();
        if duplicate {
            let first = world.item_defs[0].clone();
            std::sync::Arc::make_mut(&mut world.item_defs).push(first);
        } else {
            world.bag[0].definition_id = "item/missing".into();
            world.bag[0].name = world.item_defs[0].name.clone();
        }
        let model = selected(&world);
        // Act
        let view = project_items(&model, &world);
        // Assert
        assert_eq!(view.rows[0].columns[1], "未知");
        assert_eq!(view.rows[0].columns[4], "—");
    }
}

#[test]
fn missing_frontend_definition_still_submits_the_selected_bag_item() {
    for operation in [ItemOperation::Use, ItemOperation::Sell] {
        // Arrange: the source callback receives the selected KmItem itself.
        // Missing local catalogue metadata must not replace the server's item
        // authorization and gameplay result.
        let mut world = world();
        std::sync::Arc::make_mut(&mut world.item_defs).clear();
        let mut model = selected(&world);
        let event = ItemListEvent::Activate {
            operation,
            expected: model.selected.clone().unwrap(),
        };

        // Act
        let actions = update_items(&mut model, &world, event);

        // Assert
        assert!(
            matches!(actions.as_slice(), [ServerAction::InventoryItem { operation: actual, bag_slot: 43, quantity: 3 }] if *actual == operation)
        );
        assert!(model.selected.is_none());
        assert!(model.feedback.is_empty());
    }
}

#[test]
fn older_catalogue_has_unknown_price_and_invalid_enums_do_not_panic() {
    // Arrange
    let mut world = world();
    std::sync::Arc::make_mut(&mut world.item_defs)[0].source_cost = None;
    world.bag[0].item_class = -1;
    world.bag[0].wu_xing = 255;
    // Act
    let view = project_items(&selected(&world), &world);
    // Assert
    assert_eq!(view.rows[0].columns[4], "—");
    assert_eq!(view.rows[0].columns[5], "未知");
    assert_eq!(view.rows[0].columns[6], "未知");
}

#[test]
fn actual_bag_slot_and_whole_stack_are_used_once_without_local_inventory_mutation() {
    for operation in [ItemOperation::Use, ItemOperation::Sell] {
        // Arrange
        let world = world();
        let before = world.clone();
        let mut model = selected(&world);
        let event = ItemListEvent::Activate {
            operation,
            expected: model.selected.clone().unwrap(),
        };
        // Act
        let actions = update_items(&mut model, &world, event);
        // Assert
        assert!(
            matches!(actions.as_slice(), [ServerAction::InventoryItem { operation: actual, bag_slot: 43, quantity: 3 }] if *actual == operation)
        );
        assert!(model.selected.is_none());
        assert_eq!(world, before);
    }
}

#[test]
fn stale_removed_moved_changed_or_ambiguous_slot_never_operates_on_replacement() {
    for case in 0..6 {
        // Arrange
        let mut world = world();
        let mut model = selected(&world);
        let event = ItemListEvent::Activate {
            operation: ItemOperation::Sell,
            expected: model.selected.clone().unwrap(),
        };
        match case {
            0 => world.bag.clear(),
            1 => world.bag[0].i = 44,
            2 => world.bag[0].qty = 2,
            3 => world.bag[0].definition_id = "replacement".into(),
            4 => world.bag.push(world.bag[0].clone()),
            _ => model.selected = None,
        }
        // Act
        let actions = update_items(&mut model, &world, event);
        // Assert
        assert!(actions.is_empty());
        assert!(model.selected.is_none());
        assert_eq!(model.feedback, "物品列表已变化，请重新选择");
    }
}

#[test]
fn changing_container_clears_selection() {
    // Arrange
    let mut world = world();
    world.equip = world.bag.clone();
    let mut model = selected(&world);
    // Act
    let actions = update_items(
        &mut model,
        &world,
        ItemListEvent::Container(ItemContainer::Equipment),
    );
    // Assert
    assert!(actions.is_empty());
    assert!(model.selected.is_none());
}

#[test]
fn equipment_cannot_use_or_sell_through_assistant() {
    for operation in [ItemOperation::Use, ItemOperation::Sell] {
        // Arrange
        let mut world = world();
        world.equip = world.bag.clone();
        let item = ItemSelection {
            container: ItemContainer::Equipment,
            item: world.equip[0].clone(),
        };
        let mut model = ItemListModel {
            container: ItemContainer::Equipment,
            selected: Some(item.clone()),
            ..Default::default()
        };
        // Act
        let actions = update_items(
            &mut model,
            &world,
            ItemListEvent::Activate {
                operation,
                expected: item,
            },
        );
        // Assert
        assert!(actions.is_empty());
    }
}

#[test]
fn bound_unsellable_zero_or_out_of_range_inputs_fail_closed() {
    for case in 0..5 {
        // Arrange
        let mut world = world();
        match case {
            0 => world.bag[0].bound = true,
            1 => std::sync::Arc::make_mut(&mut world.item_defs)[0].cannot_player_sell = true,
            2 => world.bag[0].qty = 0,
            3 => world.bag[0].qty = 65536,
            _ => world.bag[0].i = -1,
        }
        let mut model = selected(&world);
        let event = ItemListEvent::Activate {
            operation: ItemOperation::Sell,
            expected: model.selected.clone().unwrap(),
        };
        // Act
        let actions = update_items(&mut model, &world, event);
        // Assert
        assert!(actions.is_empty());
    }
}

#[test]
fn selection_is_owned_by_ui_reducer_and_revalidated_with_latest_world() {
    // Arrange
    let world = world();
    let mut ui = crate::UiModel::default();
    ui.assistant.items.container = ItemContainer::Bag;
    let selected = ItemSelection {
        container: ItemContainer::Bag,
        item: world.bag[0].clone(),
    };
    // Act
    let actions = crate::reduce_with_world(
        &mut ui,
        crate::UiEvent::AssistantItems(ItemListEvent::Select(selected.clone())),
        &world,
    );
    // Assert
    assert!(actions.is_empty());
    assert_eq!(ui.assistant.items.selected, Some(selected));
    assert_eq!(ui.presentation_revision, 1);
}

#[test]
fn only_detached_sale_results_appear_as_item_sale_feedback() {
    for (shop_id, quantity, ok, reason, expected) in [
        ("normal/杭州城/药铺", 3, true, "", ""),
        ("store-gold", 0, true, "", ""),
        ("", 3, true, "", "已出售 鸡肉 × 3"),
        (
            "",
            3,
            false,
            "normal-shop-disabled-outside-city",
            "回城后才能出售！",
        ),
    ] {
        // Arrange
        let mut world = world();
        world.last_shop_result = Some(crate::ShopResult {
            shop_id: shop_id.into(),
            quantity,
            ok,
            reason: reason.into(),
            item_name: "鸡肉".into(),
            ..Default::default()
        });
        // Act
        let view = project_items(&ItemListModel::default(), &world);
        // Assert
        assert_eq!(view.feedback, expected);
    }
}

#[test]
fn trade_flag_alone_reaches_authoritative_sale_validation_and_cooldown() {
    // Arrange
    let mut world = world();
    std::sync::Arc::make_mut(&mut world.item_defs)[0].cannot_trade = true;
    let mut model = selected(&world);
    let event = ItemListEvent::Activate {
        operation: ItemOperation::Sell,
        expected: model.selected.clone().unwrap(),
    };
    // Act
    let actions = update_items(&mut model, &world, event);
    // Assert: Shop.cpp checks FLAG_SALE, GameMain::RecvSellItem checks FLAG_TRADE.
    assert!(matches!(
        actions.as_slice(),
        [ServerAction::InventoryItem {
            operation: ItemOperation::Sell,
            bag_slot: 43,
            quantity: 3
        }]
    ));
}

#[test]
fn unsellable_assistant_item_sale_opens_the_source_message_box() {
    // Arrange
    let mut world = world();
    world.bag[0].bound = true;
    let mut ui = crate::UiModel::default();
    ui.assistant.items = selected(&world);
    let event = ItemListEvent::Activate {
        operation: ItemOperation::Sell,
        expected: ui.assistant.items.selected.clone().unwrap(),
    };

    // Act
    let actions = crate::reduce_with_world(&mut ui, crate::UiEvent::AssistantItems(event), &world);

    // Assert: Shop.cpp:218-222 ShowMessage, not a hover hint.
    assert!(actions.is_empty());
    assert!(matches!(
        &ui.modal,
        Some(crate::Modal::Notice { msg, .. }) if msg == "此物品不可出售！"
    ));
    assert!(ui.assistant.items.feedback.is_empty());
}

#[test]
fn assistant_item_sale_outside_town_opens_the_return_to_town_message_box() {
    // Arrange
    let mut world = world();
    world.map_pk_mode = 1;
    let mut ui = crate::UiModel::default();
    ui.assistant.items = selected(&world);
    let event = ItemListEvent::Activate {
        operation: ItemOperation::Sell,
        expected: ui.assistant.items.selected.clone().unwrap(),
    };

    // Act
    let actions = crate::reduce_with_world(&mut ui, crate::UiEvent::AssistantItems(event), &world);

    // Assert: Shop.cpp:223-227.
    assert!(actions.is_empty());
    assert!(matches!(
        &ui.modal,
        Some(crate::Modal::Notice { msg, .. }) if msg == "回城后才能出售！"
    ));
}
