mod common;

use common::world;
use xlqy_core::{
    Carried, ItemDef, ItemKind, ItemRef, Modal, ModalOwner, ServerAction, ShopCurrency, ShopEntry,
    ShopItemService, ShopKind, ShopSnap, Sim, SlotRef, UiEvent, WindowId,
};

fn shop_sim() -> Sim {
    let mut world = world();
    std::sync::Arc::make_mut(&mut world.item_defs).extend([
        ItemDef {
            definition_id: "item/shop/玄铁刀".into(),
            visual_asset_id: "item-visual/shop/玄铁刀".into(),
            name: "玄铁刀".into(),
            kind: ItemKind::Weapon,
            ..Default::default()
        },
        ItemDef {
            definition_id: "item/shop/铁矿".into(),
            visual_asset_id: "item-visual/shop/铁矿".into(),
            name: "铁矿".into(),
            kind: ItemKind::Material,
            ..Default::default()
        },
    ]);
    world.shop = Some(ShopSnap {
        shop_id: "normal/杭州城/铁匠".into(),
        kind: ShopKind::Normal,
        npc_id: "npc/杭州铁匠".into(),
        npc_name: "铁匠".into(),
        items: vec![
            ShopEntry {
                item_id: "item/shop/玄铁刀".into(),
                item_name: "玄铁刀".into(),
                unit_price: 8_000,
                currency: ShopCurrency::Gold,
                stock: 1,
                available: true,
                hud_x: 7,
                hud_y: 40,
                configured_quantity: 1,
                ..Default::default()
            },
            ShopEntry {
                item_id: "item/shop/铁矿".into(),
                item_name: "铁矿".into(),
                unit_price: 30,
                currency: ShopCurrency::Gold,
                stock: -1,
                available: true,
                hud_x: 44,
                hud_y: 40,
                configured_quantity: 1,
                ..Default::default()
            },
        ],
        last_result: None,
    });
    let mut sim = Sim::new(world);
    sim.dispatch_event(UiEvent::OpenWindow(WindowId::Shop));
    sim
}

#[test]
fn cash_shop_hud_entry_is_a_typed_server_request() {
    let mut sim = shop_sim();
    sim.clear_sent();
    sim.dispatch_event(UiEvent::OpenCashShopMenu);
    assert_eq!(sim.actions_sent(), &[ServerAction::OpenCashShopMenu]);
}

#[test]
fn shop_projection_joins_catalogue_icons_and_preserves_source_geometry() {
    let sim = shop_sim();
    let shop = sim.view().shop.expect("shop view");
    assert_eq!(shop.items.len(), 2);
    assert_eq!(shop.items[0].item.icon, "item-visual/shop/玄铁刀");
    assert_eq!((shop.items[0].hud_x, shop.items[0].hud_y), (7, 40));
    assert_eq!(shop.items[1].item_kind, ItemKind::Material);
    let tip0 = shop.items[0].tooltip.as_ref().expect("shop tooltip");
    assert_eq!(tip0.shop_price, 8_000);
    assert_eq!(tip0.shop_currency, ShopCurrency::Gold);
    let tip1 = shop.items[1].tooltip.as_ref().expect("shop tooltip");
    assert_eq!(tip1.shop_price, 30);
    assert_eq!(tip1.shop_currency, ShopCurrency::Gold);
}

#[test]
fn equipment_buy_confirms_and_cancel_never_emits_a_purchase() {
    let mut sim = shop_sim();
    sim.dispatch_event(UiEvent::ShopBuyRequested {
        shop_kind: ShopKind::Normal,
        shop_id: "normal/杭州城/铁匠".into(),
        npc_id: "npc/杭州铁匠".into(),
        item_name: "玄铁刀".into(),
        item_kind: ItemKind::Weapon,
    });
    assert!(matches!(
        sim.model.modal,
        Some(Modal::Confirm {
            owner: ModalOwner::Shop,
            ..
        })
    ));
    sim.dispatch_event(UiEvent::ModalCancel);
    assert!(sim.actions_sent().is_empty());

    sim.dispatch_event(UiEvent::ShopBuyRequested {
        shop_kind: ShopKind::Normal,
        shop_id: "normal/杭州城/铁匠".into(),
        npc_id: "npc/杭州铁匠".into(),
        item_name: "玄铁刀".into(),
        item_kind: ItemKind::Weapon,
    });
    sim.dispatch_event(UiEvent::ModalConfirm);
    assert_eq!(
        sim.actions_sent(),
        &[ServerAction::BuyItem {
            shop_id: "normal/杭州城/铁匠".into(),
            npc_id: "npc/杭州铁匠".into(),
            item_name: "玄铁刀".into(),
            quantity: 1,
        }]
    );
}

fn open_material_quantity_prompt(sim: &mut Sim) {
    sim.dispatch_event(UiEvent::ShopBuyRequested {
        shop_kind: ShopKind::Normal,
        shop_id: "normal/杭州城/铁匠".into(),
        npc_id: "npc/杭州铁匠".into(),
        item_name: "铁矿".into(),
        item_kind: ItemKind::Material,
    });
}

fn material_buy(quantity: u16) -> ServerAction {
    ServerAction::BuyItem {
        shop_id: "normal/杭州城/铁匠".into(),
        npc_id: "npc/杭州铁匠".into(),
        item_name: "铁矿".into(),
        quantity,
    }
}

#[test]
fn material_buy_opens_the_quantity_input() {
    // Arrange
    let mut sim = shop_sim();

    // Act
    open_material_quantity_prompt(&mut sim);

    // Assert
    assert!(matches!(
        sim.model.modal,
        Some(Modal::ShopQuantityInput {
            owner: ModalOwner::Shop,
            ..
        })
    ));
    // InputBox.cpp ShowModal clears the edit box: no prefilled "1".
    assert_eq!(sim.model.modal_draft, "");
    assert!(matches!(
        &sim.model.modal,
        Some(Modal::ShopQuantityInput { prompt, .. }) if prompt == "输入物品数量："
    ));
}

#[test]
fn material_buy_sends_the_typed_quantity_unchanged() {
    // Arrange
    let mut sim = shop_sim();
    open_material_quantity_prompt(&mut sim);

    // Act
    sim.dispatch_event(UiEvent::ModalInput("999".into()));

    // Assert
    assert_eq!(sim.actions_sent(), &[material_buy(999)]);
    assert!(sim.model.modal.is_none());
}

#[test]
fn material_buy_of_a_full_ten_thousand_stack_is_sent_exactly() {
    // Arrange
    let mut sim = shop_sim();
    open_material_quantity_prompt(&mut sim);

    // Act
    sim.dispatch_event(UiEvent::ModalInput("10000".into()));

    // Assert
    assert_eq!(
        sim.actions_sent(),
        &[material_buy(xlqy_core::ITEM_STACK_LIMIT)]
    );
    assert_eq!(xlqy_core::ITEM_STACK_LIMIT, 10_000);
}

#[test]
fn material_buy_over_the_stack_limit_is_refused_not_reduced() {
    // Arrange
    let mut sim = shop_sim();
    open_material_quantity_prompt(&mut sim);

    // Act
    sim.dispatch_event(UiEvent::ModalInput("10001".into()));

    // Assert
    assert!(sim.actions_sent().is_empty());
    assert!(matches!(
        &sim.model.modal,
        Some(Modal::ShopQuantityInput { prompt, .. }) if prompt.contains("10000")
    ));
    assert_eq!(sim.model.modal_draft, "10001");
}

#[test]
fn material_buy_of_zero_or_malformed_quantity_buys_one() {
    // Shop.cpp:15-17: `StrToIntDef(.., 0)` then `if (Num < 1) Num = 1`.
    for text in ["0", "", "12a", "99999999999999999999"] {
        // Arrange
        let mut sim = shop_sim();
        open_material_quantity_prompt(&mut sim);

        // Act
        sim.dispatch_event(UiEvent::ModalInput(text.into()));

        // Assert
        assert_eq!(sim.actions_sent(), &[material_buy(1)], "{text:?}");
        assert!(sim.model.modal.is_none(), "{text:?}");
    }
}

#[test]
fn buy_quantity_limit_is_a_full_stack_only_for_quantity_merchandise() {
    // Arrange
    let sim = shop_sim();
    let world = &sim.backend.world;
    let shop = world.shop.as_ref().expect("shop");

    // Act
    let limits: Vec<u16> = shop
        .items
        .iter()
        .map(|entry| xlqy_core::entry_buy_quantity_limit(world, entry))
        .collect();

    // Assert
    assert_eq!(limits, [1, 10_000]);
    assert_eq!(xlqy_core::buy_quantity_limit(ItemKind::Gem), 1);
    assert_eq!(xlqy_core::buy_quantity_limit(ItemKind::Unknown), 1);
    assert_eq!(xlqy_core::buy_quantity_limit(ItemKind::Obj), 10_000);
}

#[test]
fn selling_uses_authoritative_bag_slot_and_clears_only_local_cursor() {
    let mut sim = shop_sim();
    sim.model.carried = Some(Carried {
        source: SlotRef::Bag(7),
        item: ItemRef {
            id: 42,
            name: "旧铁剑".into(),
            icon: "item-visual/test/旧铁剑".into(),
            qty: 3,
            equip_kind: Some(6),
            server_idx: 7,
            not_usable: false,
        },
    });
    assert_eq!(
        sim.view().shop.unwrap().carried_bag_item.unwrap().bag_slot,
        7
    );
    sim.dispatch_event(UiEvent::ShopSellRequested {
        shop_id: "normal/杭州城/铁匠".into(),
        npc_id: "npc/杭州铁匠".into(),
        bag_slot: 7,
        quantity: 3,
    });
    assert_eq!(
        sim.actions_sent(),
        &[ServerAction::SellItem {
            shop_id: "normal/杭州城/铁匠".into(),
            npc_id: "npc/杭州铁匠".into(),
            bag_slot: 7,
            quantity: 3,
        }]
    );
    assert!(sim.model.carried.is_none());
}

#[test]
fn identify_and_repair_modes_are_typed_and_close_resets_them() {
    let mut sim = shop_sim();
    sim.dispatch_event(UiEvent::SetShopService(Some(ShopItemService::Repair)));
    sim.dispatch_event(UiEvent::ApplyShopService {
        service: ShopItemService::Repair,
        slot: SlotRef::Bag(2),
        shop_id: "normal/杭州城/铁匠".into(),
        npc_id: "npc/杭州铁匠".into(),
    });
    assert!(matches!(
        sim.actions_sent(),
        [ServerAction::ItemService {
            service: ShopItemService::Repair,
            container: SlotRef::Bag(2),
            all_items: false,
            ..
        }]
    ));

    sim.dispatch_event(UiEvent::ApplyShopServiceAll {
        service: ShopItemService::Identify,
        shop_id: "normal/杭州城/铁匠".into(),
        npc_id: "npc/杭州铁匠".into(),
    });
    assert!(matches!(
        sim.actions_sent().last(),
        Some(ServerAction::ItemService {
            service: ShopItemService::Identify,
            all_items: true,
            ..
        })
    ));
    sim.dispatch_event(UiEvent::SetShopService(Some(ShopItemService::Repair)));
    sim.dispatch_event(UiEvent::CloseWindow(WindowId::Shop));
    sim.dispatch_event(UiEvent::OpenWindow(WindowId::Inventory));
    assert!(sim.view().inventory.unwrap().shop_service.is_none());
}

#[test]
fn shop_service_on_an_item_that_needs_nothing_sends_no_command() {
    // Arrange (SHOP-24, Equip.cpp:256-272): 回城符 @5 is identified and has
    // no wear; the empty weapon slot holds nothing.
    let mut sim = shop_sim();
    let events = [
        (ShopItemService::Identify, SlotRef::Bag(5)),
        (ShopItemService::Repair, SlotRef::Bag(5)),
        (ShopItemService::Repair, SlotRef::Equip(xlqy_core::EquipSlot::Weapon)),
    ];

    // Act
    for (service, slot) in events {
        sim.dispatch_event(UiEvent::ApplyShopService {
            service,
            slot,
            shop_id: "normal/杭州城/铁匠".into(),
            npc_id: "npc/杭州铁匠".into(),
        });
    }

    // Assert
    assert!(sim.actions_sent().is_empty());
}

fn cash_shop_sim(item_gold: i64) -> Sim {
    let mut world = world();
    std::sync::Arc::make_mut(&mut world.item_defs).push(ItemDef {
        definition_id: "item/cash/金刚石".into(),
        visual_asset_id: "item-visual/cash/金刚石".into(),
        name: "金刚石".into(),
        kind: ItemKind::Gem,
        ..Default::default()
    });
    world.item_gold = item_gold;
    world.shop = Some(ShopSnap {
        shop_id: "cash/藏珍阁/宝石".into(),
        kind: ShopKind::Cash,
        items: vec![ShopEntry {
            item_id: "item/cash/金刚石".into(),
            item_name: "金刚石".into(),
            unit_price: 50,
            currency: ShopCurrency::ItemGold,
            stock: -1,
            available: true,
            hud_x: 7,
            hud_y: 40,
            configured_quantity: 1,
            ..Default::default()
        }],
        ..Default::default()
    });
    let mut sim = Sim::new(world);
    sim.dispatch_event(UiEvent::OpenWindow(WindowId::Shop));
    sim
}

fn request_cash(sim: &mut Sim, item_kind: ItemKind) {
    sim.dispatch_event(UiEvent::ShopBuyRequested {
        shop_kind: ShopKind::Cash,
        shop_id: "cash/藏珍阁/宝石".into(),
        npc_id: String::new(),
        item_name: "金刚石".into(),
        item_kind,
    });
}

#[test]
fn cash_shop_gem_opens_the_empty_item_shop_quantity_prompt() {
    // Arrange: ItemShop.cpp:130 asks for every kind above ITEM_PET.
    let mut sim = cash_shop_sim(100_000);

    // Act
    request_cash(&mut sim, ItemKind::Gem);

    // Assert
    assert!(matches!(
        &sim.model.modal,
        Some(Modal::ShopQuantityInput { prompt, .. }) if prompt == "输入购买数量："
    ));
    assert_eq!(sim.model.modal_draft, "");
}

#[test]
fn cash_shop_pet_is_a_single_item_confirmation() {
    // Arrange
    let mut sim = cash_shop_sim(100_000);

    // Act
    request_cash(&mut sim, ItemKind::Pet);

    // Assert
    assert!(matches!(
        &sim.model.modal,
        Some(Modal::Confirm {
            on_ok: ServerAction::BuyItem { quantity: 1, .. },
            ..
        })
    ));
}

#[test]
fn quantity_draft_keeps_five_digits_and_full_width_ime_digits() {
    // Arrange
    let mut sim = cash_shop_sim(100_000);
    request_cash(&mut sim, ItemKind::Gem);

    // Act: a Chinese IME commits full-width digits; letters are not digits.
    sim.dispatch_event(UiEvent::ModalDraftChanged("１2a34567".into()));

    // Assert
    assert_eq!(sim.model.modal_draft, "12345");
}

#[test]
fn cash_shop_typed_quantity_is_sent_exactly() {
    // Arrange
    let mut sim = cash_shop_sim(100_000);
    request_cash(&mut sim, ItemKind::Gem);

    // Act
    sim.dispatch_event(UiEvent::ModalInput("12".into()));

    // Assert
    assert_eq!(
        sim.actions_sent(),
        &[ServerAction::BuyItem {
            shop_id: "cash/藏珍阁/宝石".into(),
            npc_id: String::new(),
            item_name: "金刚石".into(),
            quantity: 12,
        }]
    );
    assert!(sim.model.modal.is_none());
}

#[test]
fn cash_shop_view_carries_the_remaining_item_gold() {
    // Arrange: XLQY 3.0 classic 藏珍阁 settles strictly in pure 「钱」 (`world.char.gold`),
    // never 元宝 (`world.item_gold`).
    let sim = cash_shop_sim(100_000);

    // Act
    let shop = sim.view().shop.expect("cash shop view");

    // Assert
    assert_eq!(shop.kind, ShopKind::Cash);
    assert_eq!(shop.item_gold, sim.backend.world.char.gold as u64);
}

#[test]
fn cash_shop_gem_entry_may_buy_a_full_stack() {
    // Arrange
    let sim = cash_shop_sim(100_000);
    let world = &sim.backend.world;
    let entry = &world.shop.as_ref().expect("shop").items[0];

    // Act
    let limit = xlqy_core::entry_buy_quantity_limit(world, entry);

    // Assert
    assert_eq!(limit, xlqy_core::ITEM_STACK_LIMIT);
}
