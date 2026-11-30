//! `DrawHintPos` 买卖价格 (B/KmItem.cpp:439-472): every owned item
//! (`m_SellCost = TRUE`) shows 卖出价格 in each item window, a shop shelf
//! item shows 买入价格, and the 藏珍阁 hint shows the item actually sold
//! (SHOP-02, SHOP-03/ITEM-03, SHOP-08).
use xlqy_core::item_hint::{hint_lines, HintTone};
use xlqy_core::{
    item_tooltip, project_shop, trade_item_tooltip, ItemDef, ItemInstance, ItemKind,
    ShopCurrency, ShopEntry, ShopKind, ShopSnap, SlotRef, UiModel, WorldSnapshot,
};

fn blade_def() -> ItemDef {
    ItemDef {
        definition_id: "item/blade".into(),
        name: "玄铁刀".into(),
        kind: ItemKind::Weapon,
        equip_slot: 6,
        source_cost: Some(8_000),
        ..Default::default()
    }
}

fn blade(i: i64) -> ItemInstance {
    ItemInstance {
        i,
        definition_id: "item/blade".into(),
        name: "玄铁刀".into(),
        qty: 1,
        item_class: 1,
        ..Default::default()
    }
}

fn texts(tooltip: &xlqy_core::ItemTooltip) -> Vec<(String, HintTone)> {
    hint_lines(tooltip)
        .into_iter()
        .map(|line| (line.text, line.tone))
        .collect()
}

#[test]
fn bag_item_shows_sell_price_from_its_definition_cost() {
    // Arrange
    let world = WorldSnapshot {
        item_defs: vec![blade_def()].into(),
        bag: vec![blade(0)],
        ..Default::default()
    };

    // Act
    let tooltip = item_tooltip(&world, SlotRef::Bag(0)).expect("bag hint");

    // Assert
    assert_eq!(tooltip.sell_cost, 8_000);
    assert!(texts(&tooltip).contains(&("卖出价格 8000".into(), HintTone::White)));
}

#[test]
fn storage_item_shows_sell_price() {
    // Arrange
    let world = WorldSnapshot {
        item_defs: vec![blade_def()].into(),
        store: vec![blade(3)],
        ..Default::default()
    };

    // Act
    let tooltip = item_tooltip(&world, SlotRef::Storage(3)).expect("storage hint");

    // Assert
    assert!(texts(&tooltip).contains(&("卖出价格 8000".into(), HintTone::White)));
}

#[test]
fn trade_partner_item_shows_sell_price() {
    // Arrange
    let mut world = WorldSnapshot {
        item_defs: vec![blade_def()].into(),
        ..Default::default()
    };
    world.trade.theirs.items = vec![blade(2)];

    // Act
    let tooltip = trade_item_tooltip(&world, false, 2).expect("trade hint");

    // Assert
    assert!(texts(&tooltip).contains(&("卖出价格 8000".into(), HintTone::White)));
}

fn shop_world(currency: ShopCurrency, entry: ShopEntry) -> WorldSnapshot {
    WorldSnapshot {
        item_defs: vec![blade_def()].into(),
        shop: Some(ShopSnap {
            kind: if currency == ShopCurrency::ItemGold {
                ShopKind::Cash
            } else {
                ShopKind::Normal
            },
            items: vec![ShopEntry {
                item_id: "item/blade".into(),
                item_name: "玄铁刀".into(),
                currency,
                available: true,
                ..entry
            }],
            ..Default::default()
        }),
        ..Default::default()
    }
}

#[test]
fn npc_shelf_item_shows_buy_price_not_sell_price() {
    // Arrange
    let world = shop_world(
        ShopCurrency::Gold,
        ShopEntry {
            unit_price: 9_000,
            ..Default::default()
        },
    );

    // Act
    let shop = project_shop(&UiModel::default(), &world).expect("shop view");

    // Assert
    let lines = texts(shop.items[0].tooltip.as_ref().expect("shelf hint"));
    assert!(lines.contains(&("买入价格 9000".into(), HintTone::White)));
    assert!(!lines.iter().any(|(text, _)| text.starts_with("卖出价格")));
}

#[test]
fn cash_shelf_hint_shows_the_delivered_item_attributes() {
    // Arrange
    let world = shop_world(
        ShopCurrency::ItemGold,
        ShopEntry {
            unit_price: 300,
            configured_quantity: 5,
            item_class: 3,
            quality: 4,
            wu_xing: 4,
            bound: true,
            appearance_flags: 0x30_0401,
            expires_at_day: 20_030,
            ..Default::default()
        },
    );

    // Act
    let shop = project_shop(&UiModel::default(), &world).expect("shop view");

    // Assert
    let tooltip = shop.items[0].tooltip.as_ref().expect("cash shelf hint");
    assert_eq!((tooltip.item_class, tooltip.quality), (3, 4));
    assert_eq!(tooltip.wu_xing, 4);
    assert!(tooltip.bound);
    assert_eq!(tooltip.appearance_flags, 0x30_0401);
    assert_eq!(tooltip.expires_at_day, 20_030);
    assert_eq!(tooltip.qty, 5);
    assert_eq!(tooltip.sell_cost, 0, "a shelf item draws no 卖出价格");
    assert!(texts(tooltip).contains(&("买入价格 300元宝".into(), HintTone::White)));
}

#[test]
fn npc_shelf_hint_stays_the_bare_catalogue_item() {
    // Arrange
    let world = shop_world(
        ShopCurrency::Gold,
        ShopEntry {
            unit_price: 9_000,
            item_class: 3,
            bound: true,
            ..Default::default()
        },
    );

    // Act
    let shop = project_shop(&UiModel::default(), &world).expect("shop view");

    // Assert
    let tooltip = shop.items[0].tooltip.as_ref().expect("shelf hint");
    assert_eq!(tooltip.item_class, 0);
    assert!(!tooltip.bound);
}
