use xlqy_core::assistant::items::ItemOperation;
use xlqy_core::{
    reduce, reduce_with_world, ItemRef, ITEM_MENU_BATCH_USE, Modal, ServerAction, SlotRef, SystemOption, UiEvent,
    UiModel, WindowId,
};

fn open_menu(model: &mut UiModel, slot: u32, qty: u32, equip_kind: Option<u8>) {
    let item = ItemRef {
        id: 51,
        name: "测试道具".into(),
        icon: String::new(),
        qty,
        equip_kind,
        server_idx: u64::from(slot),
        not_usable: false,
    };
    reduce(
        model,
        UiEvent::OpenItemMenu {
            slot: SlotRef::Bag(slot),
            occupant: item,
            anchor_x: 100,
            anchor_y: 100,
        },
    );
}

#[test]
fn item_menu_use_on_a_not_usable_item_sends_nothing() {
    // Arrange: a 符纸-kind item (ITEM-02).
    let mut model = UiModel::default();
    let item = ItemRef {
        name: "符纸".into(),
        qty: 3,
        server_idx: 2,
        not_usable: true,
        ..Default::default()
    };
    reduce(
        &mut model,
        UiEvent::OpenItemMenu {
            slot: SlotRef::Bag(2),
            occupant: item,
            anchor_x: 100,
            anchor_y: 100,
        },
    );

    // Act
    let sent = reduce(&mut model, UiEvent::ActivateItemMenu(0));

    // Assert
    assert!(sent.is_empty());
}

#[test]
fn item_menu_destroy_confirms_and_sends_the_menu_destroy_command() {
    // Arrange
    let mut model = UiModel::default();
    open_menu(&mut model, 6, 4, None);
    reduce(&mut model, UiEvent::ActivateItemMenu(6));
    assert!(
        matches!(&model.modal, Some(Modal::Confirm { msg, .. }) if msg.contains("测试道具」×4") && msg.contains("整组永久删除"))
    );

    // Act
    let sent = reduce(&mut model, UiEvent::ModalConfirm);

    // Assert (ITEM-08: not the cursor-drop `drop`)
    assert_eq!(
        sent,
        vec![ServerAction::Discard {
            target: xlqy_core::DiscardTarget::Menu(6),
            guard: 51,
        }]
    );
}

#[test]
fn confirming_after_an_identical_replacement_sends_nothing() {
    let mut model = UiModel::default();
    let mut world = xlqy_core::WorldSnapshot::default();
    world.bag.push(xlqy_core::ItemInstance {
        i: 6,
        name: "测试道具".into(),
        qty: 4,
        discard_guard: 51,
        ..Default::default()
    });
    open_menu(&mut model, 6, 4, None);
    reduce_with_world(&mut model, UiEvent::ActivateItemMenu(6), &world);
    world.bag[0].discard_guard = 52;
    assert!(reduce_with_world(&mut model, UiEvent::ModalConfirm, &world).is_empty());
    assert!(matches!(model.modal, Some(Modal::Notice { msg, .. }) if msg.contains("物品已变化")));
}

#[test]
fn item_menu_rename_row_prompts_and_emits_itemrenamepet() {
    let mut model = UiModel::default();
    open_menu(&mut model, 4, 1, None);
    assert!(reduce(&mut model, UiEvent::ActivateItemMenu(2)).is_empty());
    assert!(model.modal.is_some());

    let actions = reduce(&mut model, UiEvent::ModalInput("小灵".into()));
    assert_eq!(
        actions,
        vec![ServerAction::Act {
            verb: "itemrenamepet".into(),
            arg: "小灵".into(),
            idx: 4,
        }]
    );
}

#[test]
fn item_menu_bind_row_confirms_and_emits_itembind() {
    let mut model = UiModel::default();
    open_menu(&mut model, 7, 1, Some(0));
    assert!(reduce(&mut model, UiEvent::ActivateItemMenu(3)).is_empty());
    assert!(model.modal.is_some());

    let actions = reduce(&mut model, UiEvent::ModalConfirm);
    assert_eq!(
        actions,
        vec![ServerAction::Act {
            verb: "itembind".into(),
            arg: String::new(),
            idx: 7,
        }]
    );
}

#[test]
fn item_menu_split_row_prompts_only_for_stacks_above_one() {
    let mut model = UiModel::default();
    open_menu(&mut model, 2, 1, None);
    assert!(reduce(&mut model, UiEvent::ActivateItemMenu(4)).is_empty());
    assert!(model.modal.is_none());

    open_menu(&mut model, 2, 10, None);
    assert!(reduce(&mut model, UiEvent::ActivateItemMenu(4)).is_empty());
    assert!(model.modal.is_some());

    let actions = reduce(&mut model, UiEvent::ModalInput("3".into()));
    assert_eq!(
        actions,
        vec![ServerAction::Act {
            verb: "itemsplit".into(),
            arg: "3".into(),
            idx: 2,
        }]
    );
}

#[test]
fn item_menu_sell_row_sells_immediately_or_confirms_when_option_enabled() {
    let mut model = UiModel::default();
    open_menu(&mut model, 5, 6, None);
    let direct = reduce(&mut model, UiEvent::ActivateItemMenu(5));
    assert_eq!(
        direct,
        vec![ServerAction::InventoryItem {
            operation: ItemOperation::Sell,
            bag_slot: 5,
            quantity: 6,
        }]
    );

    model.system_options[SystemOption::ConfirmItemSale.index()] = true;
    open_menu(&mut model, 5, 6, None);
    assert!(reduce(&mut model, UiEvent::ActivateItemMenu(5)).is_empty());
    assert!(model.modal.is_some());
    let confirmed = reduce(&mut model, UiEvent::ModalConfirm);
    assert_eq!(
        confirmed,
        vec![ServerAction::InventoryItem {
            operation: ItemOperation::Sell,
            bag_slot: 5,
            quantity: 6,
        }]
    );
}

#[test]
fn lock_password_mismatch_shows_the_original_notice_and_sends_nothing() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::InventoryLockToggle { locked: false });
    reduce(&mut model, UiEvent::ModalInput("abc".into()));

    // Act
    let sent = reduce(&mut model, UiEvent::ModalInput("abd".into()));

    // Assert
    assert!(sent.is_empty());
    assert!(
        matches!(&model.modal, Some(Modal::Notice { msg, .. }) if msg == "两次输入的密码不一致！")
    );
}

#[test]
fn empty_lock_password_twice_is_sent_to_remove_the_lock() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::InventoryLockToggle { locked: false });
    reduce(&mut model, UiEvent::ModalInput(String::new()));

    // Act
    let sent = reduce(&mut model, UiEvent::ModalInput(String::new()));

    // Assert
    assert_eq!(
        sent,
        vec![ServerAction::Act {
            verb: "itemlock".into(),
            arg: String::new(),
            idx: 0,
        }]
    );
}

#[test]
fn inventory_lock_toggle_prompts_for_itemlock_and_itemunlock() {
    let mut model = UiModel::default();
    assert!(reduce(&mut model, UiEvent::InventoryLockToggle { locked: false }).is_empty());
    assert!(model.modal.is_some());
    assert!(reduce(&mut model, UiEvent::ModalInput("secret123".into())).is_empty());
    assert!(
        matches!(&model.modal, Some(Modal::Input { prompt, .. }) if prompt == "重复输入密码："),
        "ITEM-06: 加锁 asks for the password a second time"
    );
    assert_eq!(
        reduce(&mut model, UiEvent::ModalInput("secret123".into())),
        vec![ServerAction::Act {
            verb: "itemlock".into(),
            arg: "secret123".into(),
            idx: 0,
        }]
    );

    assert!(reduce(&mut model, UiEvent::InventoryLockToggle { locked: true }).is_empty());
    assert!(model.modal.is_some());
    assert_eq!(
        reduce(&mut model, UiEvent::ModalInput("secret123".into())),
        vec![ServerAction::Act {
            verb: "itemunlock".into(),
            arg: "secret123".into(),
            idx: 0,
        }]
    );
}

fn world_with_bag_item(slot: i64, bound: bool, not_for_sale: bool) -> xlqy_core::WorldSnapshot {
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.name = "玩家".into();
    world.bag.push(xlqy_core::ItemInstance {
        i: slot,
        definition_id: "item-测试道具".into(),
        name: "测试道具".into(),
        qty: 6,
        bound,
        ..Default::default()
    });
    world.item_defs = std::sync::Arc::new(vec![xlqy_core::world::ItemDef {
        definition_id: "item-测试道具".into(),
        name: "测试道具".into(),
        cannot_player_sell: not_for_sale,
        ..Default::default()
    }]);
    world
}

fn notice(model: &UiModel) -> Option<&str> {
    match model.modal.as_ref() {
        Some(xlqy_core::Modal::Notice { msg, .. }) => Some(msg),
        _ => None,
    }
}

#[test]
fn item_menu_sell_without_an_open_npc_shop_shows_the_source_notice() {
    // Arrange
    let mut model = UiModel::default();
    let world = world_with_bag_item(5, false, false);
    open_menu(&mut model, 5, 6, None);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ActivateItemMenu(5), &world);

    // Assert
    assert!(actions.is_empty());
    assert_eq!(notice(&model), Some("商店买卖时才可出售"));
}

#[test]
fn item_menu_sell_with_the_npc_shop_open_sells_to_that_shop() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = world_with_bag_item(5, false, false);
    world.shop = Some(xlqy_core::ShopSnap {
        shop_id: "杂货店".into(),
        npc_id: "npc/杂货商".into(),
        kind: xlqy_core::ShopKind::Normal,
        ..Default::default()
    });
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Shop));
    open_menu(&mut model, 5, 6, None);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ActivateItemMenu(5), &world);

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::SellItem {
            shop_id: "杂货店".into(),
            npc_id: "npc/杂货商".into(),
            bag_slot: 5,
            quantity: 6,
        }]
    );
}

#[test]
fn item_menu_sell_is_refused_while_only_the_cash_shop_is_open() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = world_with_bag_item(5, false, false);
    world.shop = Some(xlqy_core::ShopSnap {
        kind: xlqy_core::ShopKind::Cash,
        ..Default::default()
    });
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Shop));
    open_menu(&mut model, 5, 6, None);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ActivateItemMenu(5), &world);

    // Assert
    assert!(actions.is_empty());
    assert_eq!(notice(&model), Some("商店买卖时才可出售"));
}

#[test]
fn flag_sale_and_bound_items_are_refused_before_selling_to_the_shop() {
    // Arrange
    let mut model = UiModel::default();
    let flagged = world_with_bag_item(3, false, true);
    let bound = world_with_bag_item(3, true, false);
    let sell = || UiEvent::ShopSellRequested {
        shop_id: "shop".into(),
        npc_id: "npc".into(),
        bag_slot: 3,
        quantity: 6,
    };

    // Act
    let flagged_actions = reduce_with_world(&mut model, sell(), &flagged);
    let flagged_notice = notice(&model).map(str::to_owned);
    model.modal = None;
    let bound_actions = reduce_with_world(&mut model, sell(), &bound);

    // Assert
    assert!(flagged_actions.is_empty());
    assert!(bound_actions.is_empty());
    assert_eq!(flagged_notice.as_deref(), Some("此物品不可出售！"));
    assert_eq!(notice(&model), Some("此物品不可出售！"));
}

#[test]
fn trade_gold_above_the_carried_gold_becomes_all_of_it() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.gold = 300;
    reduce(&mut model, UiEvent::TradeGoldInputRequested);

    // Act
    let actions = reduce_with_world(&mut model, UiEvent::ModalInput("99999".into()), &world);

    // Assert
    assert_eq!(
        actions,
        vec![ServerAction::Trade(xlqy_core::TradeIntent::SetGold {
            gold: 300
        })]
    );
}

#[test]
fn equip_slot_right_click_menu_exposes_unequip_and_repair_and_emits_actions() {
    use xlqy_core::{build_view, EquipSlot, ItemDef, ItemInstance, ItemKind, WorldSnapshot};

    let mut world = WorldSnapshot::default();
    world.item_defs = vec![ItemDef {
        definition_id: "wep/1".into(),
        name: "幽冥剑".into(),
        kind: ItemKind::Weapon,
        equip_slot: 7,
        ..Default::default()
    }]
    .into();
    world.equip.push(ItemInstance {
        i: EquipSlot::Weapon.to_idx() as i64,
        definition_id: "wep/1".into(),
        name: "幽冥剑".into(),
        qty: 1,
        equippable: true,
        equip_slot: 7,
        ..Default::default()
    });

    let mut model = UiModel::default();
    let occ = xlqy_core::slot_occupant(&world, SlotRef::Equip(EquipSlot::Weapon)).unwrap();
    reduce(
        &mut model,
        UiEvent::OpenItemMenu {
            slot: SlotRef::Equip(EquipSlot::Weapon),
            occupant: occ.clone(),
            anchor_x: 560,
            anchor_y: 80,
        },
    );
    let view = build_view(&model, &world);
    let labels: Vec<&str> = view
        .item_menu
        .as_ref()
        .expect("equip item menu")
        .rows
        .iter()
        .map(|r| r.label)
        .collect();
    assert_eq!(labels, vec!["卸下", "修理", "展示"]);

    let unequip_actions = reduce(&mut model, UiEvent::ActivateItemMenu(0));
    assert_eq!(
        unequip_actions,
        vec![ServerAction::Act {
            verb: "unequip".into(),
            arg: String::new(),
            idx: EquipSlot::Weapon.to_idx() as u64,
        }]
    );

    reduce(
        &mut model,
        UiEvent::OpenItemMenu {
            slot: SlotRef::Equip(EquipSlot::Weapon),
            occupant: occ,
            anchor_x: 560,
            anchor_y: 80,
        },
    );
    let repair_actions = reduce(&mut model, UiEvent::ActivateItemMenu(1));
    assert!(matches!(
        repair_actions.as_slice(),
        [ServerAction::V3(
            xlqy_core::v3_ui::V3ActionRequest::MaterialRepair(_)
        )]
    ));
}

#[test]
fn quick_item_return_to_bag_empty_or_occupied_weapon_slot_always_succeeds() {
    use xlqy_core::{ItemDef, ItemInstance, ItemKind, WorldSnapshot};

    let mut world = WorldSnapshot::default();
    world.item_defs = vec![
        ItemDef {
            definition_id: "wep/1".into(),
            name: "幽冥剑".into(),
            kind: ItemKind::Weapon,
            equip_slot: 7,
            ..Default::default()
        },
        ItemDef {
            definition_id: "pot/1".into(),
            name: "血灵丹".into(),
            kind: ItemKind::Food,
            ..Default::default()
        },
    ]
    .into();
    world.bag.push(ItemInstance {
        i: 0,
        definition_id: "wep/1".into(),
        name: "幽冥剑".into(),
        qty: 1,
        equippable: true,
        equip_slot: 7,
        ..Default::default()
    });
    world.quick_items.push(ItemInstance {
        i: 2,
        definition_id: "pot/1".into(),
        name: "血灵丹".into(),
        qty: 5,
        usable: true,
        ..Default::default()
    });

    // Pick up potion from QuickItem(2), then drop onto Bag(0) holding a Weapon:
    // reducer redirects to first free bag slot Bag(1) instead of failing with quick-items-only!
    let mut model = UiModel::default();
    let quick_occ = xlqy_core::slot_occupant(&world, SlotRef::QuickItem(2));
    assert!(reduce_with_world(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::QuickItem(2),
            occupant: quick_occ,
        },
        &world
    )
    .is_empty());
    let bag0_occ = xlqy_core::slot_occupant(&world, SlotRef::Bag(0));
    let actions = reduce_with_world(
        &mut model,
        UiEvent::SlotClicked {
            slot: SlotRef::Bag(0),
            occupant: bag0_occ,
        },
        &world,
    );
    assert_eq!(
        actions,
        vec![ServerAction::MoveItem {
            from: SlotRef::QuickItem(2),
            to: SlotRef::Bag(1),
        }]
    );
    assert!(model.carried.is_none());
}

#[test]
fn item_menu_batch_use_asks_how_many_and_sends_one_command() {
    // Arrange
    let mut model = UiModel::default();
    open_menu(&mut model, 8, 37, None);

    // Act
    let opened = reduce(&mut model, UiEvent::ActivateItemMenu(ITEM_MENU_BATCH_USE));
    let prompt = match &model.modal {
        Some(Modal::Input { prompt, .. }) => prompt.clone(),
        _ => String::new(),
    };
    reduce(&mut model, UiEvent::ModalDraftChanged("1a2".into()));
    let draft = model.modal_draft.clone();
    let sent = reduce(&mut model, UiEvent::ModalInput(draft.clone()));

    // Assert
    assert!(opened.is_empty());
    assert_eq!(prompt, "使用多少个？（共37个）");
    assert_eq!(draft, "12");
    assert_eq!(
        sent,
        vec![ServerAction::Act {
            verb: "itemusemany".into(),
            arg: "12".into(),
            idx: 8,
        }]
    );
}

#[test]
fn item_menu_batch_use_with_no_number_sends_nothing() {
    for typed in ["", "0", " 00 "] {
        // Arrange
        let mut model = UiModel::default();
        open_menu(&mut model, 8, 37, None);
        reduce(&mut model, UiEvent::ActivateItemMenu(ITEM_MENU_BATCH_USE));

        // Act
        let sent = reduce(&mut model, UiEvent::ModalInput(typed.into()));

        // Assert
        assert!(sent.is_empty(), "{typed:?}");
        assert!(model.modal.is_none());
    }
}

#[test]
fn item_menu_batch_use_is_ignored_for_one_item_and_for_equipment() {
    for (qty, equip_kind) in [(1, None), (5, Some(0))] {
        // Arrange
        let mut model = UiModel::default();
        open_menu(&mut model, 8, qty, equip_kind);

        // Act
        let sent = reduce(&mut model, UiEvent::ActivateItemMenu(ITEM_MENU_BATCH_USE));

        // Assert
        assert!(sent.is_empty());
        assert!(model.modal.is_none());
    }
}

fn submit(model: &mut UiModel) -> Vec<ServerAction> {
    let line = model.chat_draft.clone();
    reduce(model, UiEvent::ChatSubmit(line))
}

#[test]
fn show_names_the_item_in_the_line_and_sends_its_place() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::ChatDraftChanged("出这个".into()));
    open_menu(&mut model, 3, 1, None);

    // Act
    reduce(&mut model, UiEvent::ActivateItemMenu(xlqy_core::ITEM_MENU_SHOW));
    let sent = submit(&mut model);

    // Assert
    assert!(matches!(
        sent.as_slice(),
        [ServerAction::Chat { text, show, .. }] if text == "出这个[测试道具]" && show == "bag:3"
    ));
}

#[test]
fn a_name_taken_out_of_the_line_shows_nothing() {
    // Arrange
    let mut model = UiModel::default();
    open_menu(&mut model, 3, 1, None);
    reduce(&mut model, UiEvent::ActivateItemMenu(xlqy_core::ITEM_MENU_SHOW));
    reduce(&mut model, UiEvent::ChatDraftChanged("算了".into()));

    // Act
    let sent = submit(&mut model);

    // Assert
    assert!(matches!(
        sent.as_slice(),
        [ServerAction::Chat { text, show, .. }] if text == "算了" && show.is_empty()
    ));
}

#[test]
fn a_second_item_takes_the_place_of_the_first_in_the_line() {
    // Arrange
    let mut model = UiModel::default();
    open_menu(&mut model, 3, 1, None);
    reduce(&mut model, UiEvent::ActivateItemMenu(xlqy_core::ITEM_MENU_SHOW));

    // Act
    reduce(
        &mut model,
        UiEvent::ChatShow { place: "piece:77".into(), name: "青锋剑".into() },
    );
    let sent = submit(&mut model);

    // Assert
    assert!(matches!(
        sent.as_slice(),
        [ServerAction::Chat { text, show, .. }] if text == "[青锋剑]" && show == "piece:77"
    ));
}
