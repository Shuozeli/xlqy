//! One purchase may buy up to the product's 10,000-item stack (user decision;
//! the source capped it at 100). A purchase either delivers exactly what it
//! charges for or is refused whole with nothing charged.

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

fn bag_quantity(player: &PlayerState, name: &str) -> u64 {
    player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|slot| slot.name == name)
        .map(|slot| u64::from(slot.quantity))
        .sum()
}

#[test]
fn cash_buy_of_ten_thousand_scrolls_delivers_and_charges_ten_thousand() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        item_gold: 150_000,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(1);

    // Act
    let outcome = shops
        .buy(
            &mut player,
            shop,
            "七宝神仙图",
            10_000,
            &items,
            20_000,
            &mut rng,
        )
        .expect("a full stack is purchasable");

    // Assert
    assert_eq!(outcome.quantity, 10_000);
    assert_eq!(outcome.unit_price, 10);
    assert_eq!(outcome.total_price, 100_000);
    assert_eq!(player.item_gold, 50_000);
    assert_eq!(bag_quantity(&player, "七宝神仙图"), 10_000);
    assert_eq!(
        player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|slot| slot.name == "七宝神仙图")
            .count(),
        1,
        "one 10,000 stack"
    );
}

#[test]
fn cash_buy_over_the_stack_limit_is_refused_and_charges_nothing() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        item_gold: 150_000,
        ..PlayerState::default()
    };
    let before = player.inventory.bag.clone();
    let mut rng = StdRng::seed_from_u64(2);

    // Act
    let error = shops
        .buy(
            &mut player,
            shop,
            "七宝神仙图",
            10_001,
            &items,
            20_000,
            &mut rng,
        )
        .unwrap_err();

    // Assert
    assert_eq!(error, ShopError("invalid-quantity"));
    assert_eq!(player.item_gold, 150_000);
    assert_eq!(player.inventory.bag, before);
    assert!(player.inventory.cursor.is_none());
}

#[test]
fn cash_buy_of_a_non_stackable_item_in_quantity_is_refused_whole() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/坐骑").expect("cash mount shop");
    let mut player = PlayerState {
        item_gold: 1_000_000,
        ..PlayerState::default()
    };
    let before = player.inventory.bag.clone();
    let mut rng = StdRng::seed_from_u64(3);

    // Act
    let error = shops
        .buy(&mut player, shop, "灵风", 2, &items, 20_000, &mut rng)
        .unwrap_err();

    // Assert
    assert_eq!(error, ShopError("invalid-quantity"));
    assert_eq!(player.item_gold, 1_000_000);
    assert_eq!(player.inventory.bag, before);
    assert!(player.inventory.cursor.is_none());
}

#[test]
fn normal_buy_of_a_full_stack_delivers_and_charges_exactly() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("normal/杭州城/药铺").expect("drug store");
    let unit = u64::try_from(items.definition("跌打散").unwrap().economy.base_price).unwrap();
    let mut player = PlayerState {
        gold: unit * 10_000,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(4);

    // Act
    let outcome = shops
        .buy(
            &mut player,
            shop,
            "跌打散",
            10_000,
            &items,
            20_000,
            &mut rng,
        )
        .expect("a full stack is purchasable");

    // Assert
    assert_eq!(outcome.total_price, unit * 10_000);
    assert_eq!(player.gold, 0);
    assert_eq!(bag_quantity(&player, "跌打散"), 10_000);
}

#[test]
fn normal_buy_over_the_stack_limit_is_refused_and_charges_nothing() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("normal/杭州城/药铺").expect("drug store");
    let mut player = PlayerState {
        gold: 100_000_000,
        ..PlayerState::default()
    };
    let before = player.inventory.bag.clone();
    let mut rng = StdRng::seed_from_u64(5);

    // Act
    let error = shops
        .buy(
            &mut player,
            shop,
            "跌打散",
            10_001,
            &items,
            20_000,
            &mut rng,
        )
        .unwrap_err();

    // Assert
    assert_eq!(error, ShopError("invalid-quantity"));
    assert_eq!(player.gold, 100_000_000);
    assert_eq!(player.inventory.bag, before);
    assert!(player.inventory.cursor.is_none());
}
