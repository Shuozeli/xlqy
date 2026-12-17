//! What the shelf shows is what a purchase charges.

use std::path::Path;
use xlqy3_shared::models::ShopKind;

use crate::{items::ItemCatalogue, shop::ShopCatalogue};

fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &items).expect("shops");
    (items, shops)
}

#[test]
fn every_shelf_price_is_the_price_charged() {
    // Arrange
    let (items, shops) = catalogues();

    // Act
    let mut wrong = Vec::new();
    for shop in &shops.shops {
        for entry in shop.entries.iter().filter(|entry| entry.available) {
            let charged = match shop.kind {
                ShopKind::Cash => shops.cash_items[&entry.item_name].unit_price,
                _ => items.definition(&entry.item_name).unwrap().economy.base_price,
            };
            if entry.unit_price != charged {
                wrong.push((&shop.id, &entry.item_name, entry.unit_price, charged));
            }
        }
    }

    // Assert
    assert!(wrong.is_empty(), "shown and charged prices differ: {wrong:?}");
}
