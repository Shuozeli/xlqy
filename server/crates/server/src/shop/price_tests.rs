//! What the shelf shows is what a purchase charges.

use std::path::Path;

use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::models::PlayerState;

use crate::{items::ItemCatalogue, shop::ShopCatalogue};

#[test]
fn every_shelf_price_is_the_price_charged() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &items).expect("shops");

    // Act
    let mut wrong = Vec::new();
    for shop in &shops.shops {
        for row in shops.list(shop, &items, 20_000) {
            let mut player = PlayerState {
                gold: 1_000_000_000,
                item_gold: 1_000_000_000,
                ..PlayerState::default()
            };
            let mut rng = StdRng::seed_from_u64(7);
            let charged = shops
                .buy(
                    &mut player,
                    shop,
                    &row.item_name,
                    1,
                    &items,
                    20_000,
                    &mut rng,
                )
                .map(|sale| sale.total_price)
                .ok();
            if charged != row.available.then_some(row.unit_price) {
                wrong.push((&shop.id, row.item_name, row.unit_price, charged));
            }
        }
    }

    // Assert
    assert!(
        wrong.is_empty(),
        "shown and charged prices differ: {wrong:?}"
    );
}
