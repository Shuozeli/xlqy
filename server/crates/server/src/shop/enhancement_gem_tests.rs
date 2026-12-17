//! 强化宝石 is never sold (owner decision 2026-12-16): it comes from daily
//! activities and 声望 exchange. 符纸道人 sold it for 160 仙币 without a limit
//! from 2026-11-18, so one new character's starting 仙币 bought 6,250.

use rand::{rngs::StdRng, SeedableRng};
use std::path::Path;
use xlqy3_shared::models::PlayerState;

use crate::{items::ItemCatalogue, shop::ShopCatalogue};

const GEM: &str = "强化宝石";

fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &items).expect("shops");
    (items, shops)
}

#[test]
fn no_shop_sells_the_enhancement_gem() {
    // Arrange
    let (_, shops) = catalogues();

    // Act
    let sellers: Vec<_> = shops
        .shops
        .iter()
        .filter(|shop| shop.entries.iter().any(|entry| entry.item_name == GEM))
        .map(|shop| shop.id.as_str())
        .collect();

    // Assert
    assert!(sellers.is_empty(), "{GEM} is on sale in {sellers:?}");
}

#[test]
fn the_talisman_shops_refuse_to_sell_the_enhancement_gem() {
    for id in ["normal/杭州城/符纸", "normal/江陵府/符纸"] {
        // Arrange
        let (items, shops) = catalogues();
        let shop = shops.shop(id).expect("符纸 shop");
        let mut player = PlayerState {
            gold: 1_000_000,
            ..PlayerState::default()
        };
        let mut rng = StdRng::seed_from_u64(7);

        // Act
        let result = shops.buy(&mut player, shop, GEM, 1, &items, 20_000, &mut rng);

        // Assert
        assert!(result.is_err(), "{id} sold {GEM}");
        assert_eq!(player.gold, 1_000_000);
        assert!(player.inventory.bag.iter().flatten().next().is_none());
    }
}
