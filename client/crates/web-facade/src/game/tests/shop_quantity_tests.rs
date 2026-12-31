//! Web 商店 quantities: only stackable merchandise offers a quantity (up to the
//! 10,000 stack); a purchase is sent exactly as asked or refused, never reduced.

use xlqy_app::ClientCommand;
use xlqy_core::world::ItemDef;
use xlqy_core::ItemKind;
use xlqy_wire::proto::wrapper::xlqy3::proto as p;
use xlqy_wire::S2cKind;

use super::*;
use crate::game::ItemAction;
use crate::testing::{shop_list, task_panel};
use crate::GameEvent;

fn definition(name: &str, kind: ItemKind) -> ItemDef {
    ItemDef {
        definition_id: format!("item-{name}"),
        name: name.into(),
        kind,
        ..ItemDef::default()
    }
}

/// In the world with 魔魄 (stackable) and 灵风 (a mount) on the shelf.
fn client_in_cash_shop() -> WebClient {
    let mut client = WebClient::new(None);
    client.dispatch(WebUiEvent::EditAccount("webplayer".into()));
    client.dispatch(WebUiEvent::EditPassword("secret".into()));
    client.dispatch(WebUiEvent::SubmitLogin);
    client.on_open();
    client.on_message(&login_ok(&["网页角色"]));
    client.dispatch(WebUiEvent::EnterGame);
    client.receive_frame(S2cKind::Catalogue(
        vec![
            definition("魔魄", ItemKind::Obj),
            definition("灵风", ItemKind::Mount),
        ],
        Vec::new(),
        Default::default(),
        Vec::new(),
        Vec::new(),
    ));
    client.on_message(&placed_world(MAP, (1_000, 1_000), &[], &[]));
    client.on_message(&task_panel(p::TaskPanelKind::Shop, "药店", "npc-1"));
    client.on_message(&shop_list(&[("魔魄", 2), ("灵风", 500)]));
    drain(&mut client);
    client
}

fn buy(client: &mut WebClient, index: u32, quantity: u32) -> Vec<Vec<u8>> {
    game(client, GameEvent::Item(ItemAction::Buy { index, quantity }));
    drain(client)
}

#[test]
fn shop_rows_offer_a_quantity_only_for_stackable_merchandise() {
    // Arrange
    let client = client_in_cash_shop();

    // Act
    let shop = crate::projection::project_app(&client)
        .play
        .unwrap()
        .shop
        .unwrap();

    // Assert
    let limits: Vec<u32> = shop.rows.iter().map(|row| row.max_quantity).collect();
    assert_eq!(limits, [10_000, 1]);
}

#[test]
fn buying_a_full_ten_thousand_stack_sends_exactly_ten_thousand() {
    // Arrange
    let mut client = client_in_cash_shop();

    // Act
    let frames = buy(&mut client, 0, 10_000);

    // Assert
    assert_eq!(
        frames,
        [xlqy_wire::encode_client_command(&ClientCommand::BuyItem {
            shop_id: "药店".into(),
            npc_id: "npc-1".into(),
            item_name: "魔魄".into(),
            quantity: 10_000,
        })]
    );
}

fn cash_shop_balance(client: &WebClient) -> String {
    crate::projection::project_app(client)
        .play
        .unwrap()
        .shop
        .unwrap()
        .balance
}

#[test]
fn cash_shop_shows_the_remaining_gold_and_its_drop_after_a_purchase() {
    // Arrange: the 藏珍阁 catalogue arrives, then the 100,000 钱 frame.
    let mut client = client_in_cash_shop();
    let mut cash = client.world().and_then(|world| world.shop.clone()).expect("shop");
    cash.kind = xlqy_core::ShopKind::Cash;
    client.receive_frame(S2cKind::ShopList(cash));
    client.receive_frame(S2cKind::ShopResult(xlqy_core::ShopResult {
        ok: false,
        gold: 100_000,
        item_gold: 100_000,
        ..Default::default()
    }));
    let before = cash_shop_balance(&client);

    // Act: the accepted purchase result carries the new authoritative balance.
    client.receive_frame(S2cKind::ShopResult(xlqy_core::ShopResult {
        ok: true,
        item_name: "魔魄".into(),
        quantity: 50,
        currency: xlqy_core::ShopCurrency::ItemGold,
        unit_price: 2,
        total_price: 100,
        gold: 99_900,
        item_gold: 99_900,
        ..Default::default()
    }));

    // Assert
    assert_eq!(before, "100000钱");
    assert_eq!(cash_shop_balance(&client), "99900钱");
}

#[test]
fn npc_shop_has_no_item_gold_balance() {
    // Arrange
    let client = client_in_cash_shop();

    // Act
    let balance = cash_shop_balance(&client);

    // Assert
    assert!(balance.is_empty());
}

#[test]
fn buying_more_than_a_stack_is_refused_with_a_notice() {
    // Arrange
    let mut client = client_in_cash_shop();

    // Act
    let frames = buy(&mut client, 0, 10_001);

    // Assert
    assert!(frames.is_empty());
    assert!(notices(&client)
        .iter()
        .any(|notice| notice.contains("10000")));
}

#[test]
fn shop_refusal_notice_uses_the_source_wording_not_the_reason_code() {
    // Arrange
    let mut client = client_in_cash_shop();

    // Act
    client.receive_frame(S2cKind::ShopResult(xlqy_core::ShopResult {
        ok: false,
        reason: "item-not-sellable".into(),
        ..Default::default()
    }));

    // Assert
    assert!(notices(&client)
        .iter()
        .any(|notice| notice == "此物品不可出售！"));
    assert!(!notices(&client)
        .iter()
        .any(|notice| notice.contains("item-not-sellable")));
}

#[test]
fn storing_gold_says_the_new_balance_not_an_operation_code() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.on_message(&crate::testing::currency_result("store-gold", 5, 120));

    // Assert
    let last = notices(&client).last().cloned().unwrap_or_default();
    assert_eq!(last, "仓库银两已更新：120两");
}

#[test]
fn discarding_gold_says_the_amount_not_an_operation_code() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.on_message(&crate::testing::currency_result("discard-gold", 35, 120));

    // Assert
    let last = notices(&client).last().cloned().unwrap_or_default();
    assert_eq!(last, "已丢弃银两：35两");
}
