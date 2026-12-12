//! Cancelling a trading prompt never blocks the next trade: Escape and 取消
//! (both `ModalCancel`) and hiding the shop or stall window leave no prompt,
//! draft, held item or queued trade behind.

use xlqy_core::{
    Carried, ItemDef, ItemKind, ItemRef, Modal, ModalOwner, ServerAction, ShopCurrency, ShopEntry, ShopKind,
    ShopSnap, Sim, SlotRef, SystemOption, UiEvent, WindowId, WorldSnapshot,
};

const SELLER: &str = "entity/player/摊主";

fn entry(name: &str) -> ShopEntry {
    ShopEntry {
        item_id: format!("item/shop/{name}"),
        item_name: name.into(),
        unit_price: 10,
        currency: ShopCurrency::Gold,
        stock: -1,
        available: true,
        hud_x: 7,
        hud_y: 40,
        configured_quantity: 1,
        ..Default::default()
    }
}

fn world(kind: ShopKind, shop_id: &str, npc_id: &str) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = "玩家".into();
    world.char.level = 30;
    world.char.gold = 1_000_000;
    world.item_defs = std::sync::Arc::new(
        [("玄铁刀", ItemKind::Weapon), ("铁矿", ItemKind::Material), ("宝石", ItemKind::Gem)]
            .into_iter()
            .map(|(name, kind)| ItemDef {
                definition_id: format!("item/shop/{name}"),
                visual_asset_id: format!("item-visual/shop/{name}"),
                name: name.into(),
                kind,
                ..Default::default()
            })
            .collect(),
    );
    world.shop = Some(ShopSnap {
        shop_id: shop_id.into(),
        kind,
        npc_id: npc_id.into(),
        npc_name: "掌柜".into(),
        items: vec![entry("玄铁刀"), entry("铁矿"), entry("宝石")],
        last_result: None,
    });
    world
}

/// A shop of `kind`, open as the shop click handler sees it.
fn open_shop(kind: ShopKind) -> Sim {
    let (shop_id, npc_id) = match kind {
        ShopKind::Cash => ("cash/藏珍阁/特价", ""),
        _ => ("normal/杭州城/铁匠", "npc/杭州铁匠"),
    };
    let mut sim = Sim::new(world(kind, shop_id, npc_id));
    sim.dispatch_event(UiEvent::OpenWindow(WindowId::Shop));
    sim.clear_sent();
    sim
}

fn click_shelf(sim: &mut Sim, kind: ShopKind, name: &str, item_kind: ItemKind) {
    let shop = sim.backend.world.shop.clone().expect("open shop");
    sim.dispatch_event(UiEvent::ShopBuyRequested {
        shop_kind: kind,
        shop_id: shop.shop_id,
        npc_id: shop.npc_id,
        item_name: name.into(),
        item_kind,
    });
}

/// Answers whichever prompt is up: 确定 on a confirmation, a typed quantity
/// on a quantity box.
fn answer(sim: &mut Sim, quantity: &str) {
    match sim.model.modal {
        Some(Modal::Confirm { .. }) => sim.dispatch_event(UiEvent::ModalConfirm),
        Some(_) => sim.dispatch_event(UiEvent::ModalInput(quantity.into())),
        None => panic!("no purchase prompt is up"),
    }
}

/// The cancel paths a player has. Escape and 取消 are the same typed event
/// (`keyboard_actions` and both message boxes emit `ModalCancel`); hiding
/// the window is the third.
#[derive(Clone, Copy, Debug)]
enum Cancel {
    EscapeOrCancelButton,
    CloseWindow(WindowId),
}

fn cancel(sim: &mut Sim, how: Cancel) {
    match how {
        Cancel::EscapeOrCancelButton => sim.dispatch_event(UiEvent::ModalCancel),
        Cancel::CloseWindow(window) => {
            sim.dispatch_event(UiEvent::CloseWindow(window));
            sim.dispatch_event(UiEvent::OpenWindow(window));
        }
    }
}

fn assert_clean(sim: &Sim, how: Cancel) {
    assert!(sim.model.modal.is_none(), "{how:?} left a prompt up");
    assert_eq!(sim.model.modal_draft, "", "{how:?} left a draft");
    assert!(sim.actions_sent().is_empty(), "{how:?} sent {:?}", sim.actions_sent());
}

const SHOP_CANCELS: [Cancel; 2] = [
    Cancel::EscapeOrCancelButton,
    Cancel::CloseWindow(WindowId::Shop),
];

#[test]
fn cancelled_shop_purchase_prompts_never_block_the_next_purchase() {
    // (shop kind, item, item kind, prompt, quantity typed on the retry)
    let cases = [
        (ShopKind::Normal, "玄铁刀", ItemKind::Weapon, "Confirm", 1),
        (ShopKind::Normal, "铁矿", ItemKind::Material, "Quantity", 3),
        (ShopKind::Cash, "玄铁刀", ItemKind::Weapon, "Confirm", 1),
        (ShopKind::Cash, "宝石", ItemKind::Gem, "Quantity", 4),
    ];
    for (kind, name, item_kind, prompt, quantity) in cases {
        for how in SHOP_CANCELS {
            // Arrange: the prompt is up with a half-typed quantity.
            let mut sim = open_shop(kind);
            click_shelf(&mut sim, kind, name, item_kind);
            let opened = match &sim.model.modal {
                Some(Modal::Confirm { owner, .. }) => ("Confirm", *owner),
                Some(Modal::ShopQuantityInput { owner, .. }) => ("Quantity", *owner),
                other => panic!("{kind:?} {name}: unexpected prompt {:?}", other.is_some()),
            };
            assert_eq!(opened, (prompt, ModalOwner::Shop), "{kind:?} {name}");
            sim.dispatch_event(UiEvent::ModalDraftChanged("7".into()));

            // Act 1: cancel it.
            cancel(&mut sim, how);

            // Assert 1: nothing is left behind and nothing was bought.
            assert_clean(&sim, how);

            // Act 2: buy the same item again.
            click_shelf(&mut sim, kind, name, item_kind);
            answer(&mut sim, &quantity.to_string());

            // Assert 2: exactly that purchase is sent and the prompt is gone.
            let shop = sim.backend.world.shop.clone().unwrap();
            assert_eq!(
                sim.actions_sent(),
                &[ServerAction::BuyItem {
                    shop_id: shop.shop_id,
                    npc_id: shop.npc_id,
                    item_name: name.into(),
                    quantity,
                }],
                "{kind:?} {name} after {how:?}"
            );
            assert!(sim.model.modal.is_none());
        }
    }
}

#[test]
fn cancelled_sale_confirmation_never_blocks_the_next_sale() {
    for how in SHOP_CANCELS {
        // Arrange: 确定出售该物品？ is up (the source sale confirmation option is on).
        let mut sim = open_shop(ShopKind::Normal);
        sim.model.system_options[SystemOption::ConfirmItemSale.index()] = true;
        let sell = UiEvent::ShopSellRequested {
            shop_id: "normal/杭州城/铁匠".into(),
            npc_id: "npc/杭州铁匠".into(),
            bag_slot: 2,
            quantity: 1,
        };
        sim.dispatch_event(sell.clone());
        assert!(matches!(
            sim.model.modal,
            Some(Modal::Confirm { owner: ModalOwner::Shop, .. })
        ));

        // Act
        cancel(&mut sim, how);
        sim.dispatch_event(sell.clone());
        sim.dispatch_event(UiEvent::ModalConfirm);

        // Assert
        assert_eq!(
            sim.actions_sent(),
            &[ServerAction::SellItem {
                shop_id: "normal/杭州城/铁匠".into(),
                npc_id: "npc/杭州铁匠".into(),
                bag_slot: 2,
                quantity: 1,
            }],
            "{how:?}"
        );
    }
}

#[test]
fn cancelled_sale_returns_the_held_item_so_the_shelf_sells_to_the_player_again() {
    for kind in [ShopKind::Normal, ShopKind::Cash] {
        for how in SHOP_CANCELS {
            // Arrange: a bag item on the cursor, its sale confirmation up.
            let mut sim = open_shop(kind);
            sim.model.system_options[SystemOption::ConfirmItemSale.index()] = true;
            sim.model.carried = Some(Carried {
                source: SlotRef::Bag(2),
                item: ItemRef {
                    name: "铁矿".into(),
                    qty: 1,
                    ..Default::default()
                },
            });
            assert!(sim.view().shop.expect("shop").carrying_item);
            sim.dispatch_event(UiEvent::ShopSellRequested {
                shop_id: "normal/杭州城/铁匠".into(),
                npc_id: "npc/杭州铁匠".into(),
                bag_slot: 2,
                quantity: 1,
            });

            // Act
            cancel(&mut sim, how);

            // Assert: a shelf click buys again (`carrying_item` turns it into a sale).
            assert_clean(&sim, how);
            assert!(!sim.view().shop.expect("shop").carrying_item, "{kind:?} {how:?}");
        }
    }
}

#[test]
fn cancelled_stall_purchase_prompts_never_block_the_next_purchase() {
    // (stock on the stall, quantity typed on the retry)
    for (available, quantity) in [(1, 1), (5, 2)] {
        for how in [
            Cancel::EscapeOrCancelButton,
            Cancel::CloseWindow(WindowId::VendingBuyer),
        ] {
            // Arrange
            let mut sim = Sim::new(world(ShopKind::Normal, "normal/杭州城/铁匠", "npc/杭州铁匠"));
            sim.dispatch_event(UiEvent::OpenWindow(WindowId::VendingBuyer));
            sim.clear_sent();
            let buy = UiEvent::VendingBuyRequested {
                seller_id: SELLER.into(),
                slot: 0,
                available,
                expected_unit_price: 10,
            };
            sim.dispatch_event(buy.clone());
            assert!(sim.model.modal.is_some(), "stock {available}");

            // Act 1
            cancel(&mut sim, how);

            // Assert 1
            assert_clean(&sim, how);

            // Act 2
            sim.dispatch_event(buy);
            answer(&mut sim, &quantity.to_string());

            // Assert 2
            assert_eq!(
                sim.actions_sent(),
                &[ServerAction::BuyVendingItem {
                    seller_id: SELLER.into(),
                    slot: 0,
                    quantity,
                    expected_unit_price: 10,
                }],
                "stock {available} after {how:?}"
            );
        }
    }
}

#[test]
fn closing_an_unrelated_window_keeps_the_purchase_prompt() {
    // Arrange
    let mut sim = open_shop(ShopKind::Normal);
    sim.dispatch_event(UiEvent::OpenWindow(WindowId::Character));
    click_shelf(&mut sim, ShopKind::Normal, "铁矿", ItemKind::Material);

    // Act
    sim.dispatch_event(UiEvent::CloseWindow(WindowId::Character));

    // Assert
    assert!(matches!(
        sim.model.modal,
        Some(Modal::ShopQuantityInput { .. })
    ));
}
