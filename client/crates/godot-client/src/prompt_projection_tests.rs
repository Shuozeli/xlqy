use super::*;
use crate::ui::{ItemInstance, ShopEntry, ShopKind, ShopSnap, UiEvent, UiModel, WorldSnapshot};

fn cash_shop() -> WorldSnapshot {
    WorldSnapshot {
        item_gold: 45,
        shop: Some(ShopSnap {
            kind: ShopKind::Cash,
            items: vec![ShopEntry {
                item_id: "符".into(),
                item_name: "符".into(),
                unit_price: 10,
                currency: ui::ShopCurrency::ItemGold,
                available: true,
                ..Default::default()
            }],
            ..Default::default()
        }),
        item_defs: vec![ui::ItemDef {
            definition_id: "符".into(),
            kind: ui::ItemKind::Charm,
            ..Default::default()
        }]
        .into(),
        ..Default::default()
    }
}

fn asked(event: UiEvent, world: &WorldSnapshot) -> Value {
    let mut model = UiModel::default();
    model.system_options[ui::SystemOption::ConfirmItemSale.index()] = true;
    ui::reduce(&mut model, event);
    let mut prompt = json!({});
    add_details(&mut prompt, &model, world);
    prompt
}

#[test]
fn a_purchase_shows_price_money_and_limit() {
    // Arrange
    let world = cash_shop();
    let buy = UiEvent::ShopBuyRequested {
        shop_kind: ShopKind::Cash,
        shop_id: String::new(),
        npc_id: String::new(),
        item_name: "符".into(),
        item_kind: ui::ItemKind::Charm,
    };
    // Act
    let prompt = asked(buy, &world);
    // Assert
    let expected = json!({
        "sale": false, "name": "符", "unit": 10, "currency": "元宝", "money": 45, "max": 10_000, "qty": null,
    });
    assert_eq!(prompt["deal"], expected);
    assert_eq!(prompt["numeric"], true);
}

#[test]
fn a_sale_names_the_goods_and_the_quantity() {
    // Arrange
    let mut world = cash_shop();
    world.bag = vec![ItemInstance {
        i: 3,
        name: "馒头".into(),
        qty: 4,
        ..Default::default()
    }];
    let sell = UiEvent::ShopSellRequested {
        shop_id: String::new(),
        npc_id: String::new(),
        bag_slot: 3,
        quantity: 2,
    };
    // Act
    let prompt = asked(sell, &world);
    // Assert
    assert_eq!(prompt["deal"]["name"], "馒头");
    assert_eq!(prompt["deal"]["qty"], 2);
    assert_eq!(prompt["deal"]["sale"], true);
}

#[test]
fn only_password_questions_hide_what_is_typed() {
    for (event, secret) in [
        (UiEvent::InventoryLockToggle { locked: false }, true),
        (UiEvent::InventoryLockToggle { locked: true }, true),
        (UiEvent::ShowNotice("好".into()), false),
    ] {
        // Act
        let prompt = asked(event, &WorldSnapshot::default());
        // Assert
        assert_eq!(prompt["secret"], secret);
    }
}
