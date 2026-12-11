//! 经验丹 is on sale in 藏珍阁 丹药 for 1000 元宝 (owner request
//! 2026-11-29, design decision 40 in docs/design/afk-quest-reward-design.md).

use super::*;
use rand::{rngs::StdRng, SeedableRng};
use std::path::PathBuf;

fn data_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
    let items = ItemCatalogue::load(&data_root()).expect("source items");
    let shops = ShopCatalogue::load(&data_root(), &items).expect("source shops");
    (items, shops)
}

fn bag_pills(player: &PlayerState) -> Vec<&xlqy3_shared::models::ItemSlot> {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|slot| slot.name == "经验丹")
        .collect()
}

#[test]
fn pill_page_lists_the_exp_pill_at_one_thousand_item_gold() {
    // Arrange
    let (items, shops) = catalogues();
    let page = shops.shop("cash/藏珍阁/丹药").expect("藏珍阁 丹药");

    // Act
    let listing = shops.list(page, &items, 20_000);

    // Assert
    let row = listing
        .iter()
        .find(|row| row.item_name == "经验丹")
        .expect("经验丹 on the 丹药 shelf");
    assert_eq!(row.unit_price, 1000);
    assert_eq!(row.currency, ShopCurrency::ItemGold);
    assert!(row.available);
    assert_eq!(row.stock, -1);
    assert_eq!((row.hud_x, row.hud_y), (81, 151), "the cell after 补体丹");
    assert_eq!(row.configured_quantity, 1);
    assert_eq!(
        (row.item_class, row.quality, row.bound, row.expires_at_day),
        (0, 0, false, 0)
    );
    assert_eq!(
        row.item_id,
        items.definition("经验丹").expect("经验丹 item").id
    );
}

#[test]
fn no_other_page_sells_the_exp_pill() {
    // Arrange
    let (_, shops) = catalogues();

    // Act
    let pages: Vec<_> = shops
        .shops
        .iter()
        .filter(|shop| shop.entries.iter().any(|entry| entry.item_name == "经验丹"))
        .map(|shop| shop.id.as_str())
        .collect();

    // Assert
    assert_eq!(pages, ["cash/藏珍阁/丹药"]);
}

#[test]
fn buying_an_exp_pill_with_enough_item_gold_delivers_it_and_charges_one_thousand() {
    // Arrange
    let (items, shops) = catalogues();
    let page = shops.shop("cash/藏珍阁/丹药").expect("藏珍阁 丹药");
    let mut player = PlayerState {
        wallet: xlqy3_shared::models::PlayerWallet {
            item_gold: 1_500,
            gold: 7,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(40);

    // Act
    let outcome = shops
        .buy(&mut player, page, "经验丹", 1, &items, 20_000, &mut rng)
        .expect("purchase succeeds");

    // Assert
    assert_eq!(outcome.currency, ShopCurrency::ItemGold);
    assert_eq!((outcome.unit_price, outcome.total_price), (1000, 1000));
    assert_eq!(player.wallet.item_gold, 500);
    assert_eq!(outcome.item_gold, 500);
    assert_eq!(player.wallet.gold, 7, "仙币 untouched");
    let pills = bag_pills(&player);
    assert_eq!(pills.len(), 1);
    assert_eq!(pills[0].quantity, 1);
    assert!(pills[0].cash_shop && pills[0].identified && !pills[0].bound);
    assert_eq!(pills[0].expires_at_day, 0);
}

#[test]
fn buying_ten_exp_pills_charges_ten_thousand_and_delivers_one_stack() {
    // Arrange
    let (items, shops) = catalogues();
    let page = shops.shop("cash/藏珍阁/丹药").expect("藏珍阁 丹药");
    let mut player = PlayerState {
        wallet: xlqy3_shared::models::PlayerWallet {
            item_gold: 100_000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(41);

    // Act
    let outcome = shops
        .buy(&mut player, page, "经验丹", 10, &items, 20_000, &mut rng)
        .expect("a stack purchase succeeds");

    // Assert
    assert_eq!(outcome.total_price, 10_000);
    assert_eq!(player.wallet.item_gold, 90_000);
    let pills = bag_pills(&player);
    assert_eq!(pills.len(), 1, "one stack");
    assert_eq!(pills[0].quantity, 10);
}

#[test]
fn buying_an_exp_pill_without_enough_item_gold_is_refused_and_charges_nothing() {
    // Arrange
    let (items, shops) = catalogues();
    let page = shops.shop("cash/藏珍阁/丹药").expect("藏珍阁 丹药");
    let mut player = PlayerState {
        wallet: xlqy3_shared::models::PlayerWallet {
            item_gold: 999,
            gold: 10_000_000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let before = player.inventory.bag.clone();
    let mut rng = StdRng::seed_from_u64(42);

    // Act
    let error = shops
        .buy(&mut player, page, "经验丹", 1, &items, 20_000, &mut rng)
        .unwrap_err();

    // Assert
    assert_eq!(error, ShopError("insufficient-item-gold"));
    assert_eq!(player.wallet.item_gold, 999);
    assert_eq!(
        player.wallet.gold, 10_000_000,
        "仙币 cannot pay for 元宝 goods"
    );
    assert_eq!(player.inventory.bag, before);
    assert!(bag_pills(&player).is_empty());
}

#[test]
fn exp_pill_stays_outside_the_source_cash_master_for_trade_marking() {
    // Arrange
    let (items, _) = catalogues();

    // Act
    let marked = items.is_source_cash_shop_item("经验丹");

    // Assert
    assert!(
        !marked,
        "ShopItem.txt has no [经验丹]; a traded starter-pack pill keeps m_IbFlag 0"
    );
}
