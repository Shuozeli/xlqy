use std::collections::HashSet;
use std::path::Path;

use rand::{rngs::StdRng, SeedableRng};
use xlqy3_shared::models::{PlayerState, ShopKind};

use super::DELISTED;
use crate::{
    items::ItemCatalogue,
    shop::{ShopCatalogue, ShopError},
};

fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &items).expect("shops");
    (items, shops)
}

#[test]
fn no_cash_shelf_sells_levels_fame_or_gear_progress() {
    // Arrange
    let (_, shops) = catalogues();

    // Act
    let still_sold: Vec<_> = shops
        .shops
        .iter()
        .filter(|shop| shop.kind == ShopKind::Cash)
        .flat_map(|shop| shop.entries.iter().map(move |entry| (shop, entry)))
        .filter(|(_, entry)| {
            DELISTED.contains(&entry.item_name.as_str()) || entry.item_name == "经验丹"
        })
        .map(|(shop, entry)| format!("{} {}", shop.id, entry.item_name))
        .collect();

    // Assert
    assert!(still_sold.is_empty(), "{still_sold:?}");
}

#[test]
fn buying_a_delisted_item_is_refused_and_charges_nothing() {
    // Arrange: a client that still shows the old shelf.
    let (items, shops) = catalogues();
    let page = shops.shop("cash/藏珍阁/丹药").expect("丹药 page");
    let mut player = PlayerState {
        item_gold: 100_000,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(7);

    // Act
    let result = shops.buy(&mut player, page, "声望丹", 1, &items, 20_000, &mut rng);

    // Assert
    assert_eq!(result.unwrap_err(), ShopError("item-not-in-shop"));
    assert_eq!(player.item_gold, 100_000);
    assert!(player.inventory.bag.iter().flatten().next().is_none());
}

#[test]
fn the_remaining_rows_fill_the_page_without_gaps_or_overlaps() {
    // Arrange
    let (_, shops) = catalogues();

    for id in [
        "cash/藏珍阁/丹药",
        "cash/藏珍阁/其他",
        "cash/藏珍阁/卷轴",
        "cash/藏珍阁/最新",
        "cash/藏珍阁/符纸",
    ] {
        // Act
        let page = shops.shop(id).unwrap_or_else(|| panic!("missing {id}"));
        let cells: HashSet<_> = page
            .entries
            .iter()
            .map(|entry| (entry.hud_x, entry.hud_y))
            .collect();

        // Assert: one row per cell, and every row but the last is full.
        assert!(!page.entries.is_empty(), "{id}");
        assert_eq!(cells.len(), page.entries.len(), "{id}");
        let last_row = cells.iter().map(|(_, y)| *y).max().expect("a row");
        for row in (40..last_row).step_by(37) {
            let filled = cells.iter().filter(|(_, y)| *y == row).count();
            assert_eq!(filled, 8, "{id} row {row}");
        }
    }
}

#[test]
fn convenience_goods_mounts_and_pets_stay_on_sale() {
    // Arrange
    let (_, shops) = catalogues();

    // Act
    let missing: Vec<_> = [
        ("cash/藏珍阁/丹药", "冥心丹"),
        ("cash/藏珍阁/丹药", "易名丹"),
        ("cash/藏珍阁/卷轴", "四世开源卷轴"),
        ("cash/藏珍阁/其他", "转职丹"),
        ("cash/藏珍阁/符纸", "土地神符"),
        ("cash/藏珍阁/最新", "替身符"),
        ("cash/藏珍阁/坐骑", "烨火"),
        ("cash/藏珍阁/宠物", "冥光狼"),
    ]
    .into_iter()
    .filter(|(page, name)| {
        !shops
            .shop(page)
            .is_some_and(|shop| shop.entries.iter().any(|entry| entry.item_name == *name))
    })
    .collect();

    // Assert
    assert!(missing.is_empty(), "{missing:?}");
}

#[test]
fn the_item_definitions_survive_the_delisting() {
    // Arrange
    let (items, shops) = catalogues();

    // Act
    let missing: Vec<_> = DELISTED
        .into_iter()
        .filter(|name| items.definition(name).is_none() || shops.cash_item(name).is_none())
        .collect();

    // Assert: owned ones stay usable and keep the cash-goods mark.
    assert!(missing.is_empty(), "{missing:?}");
}
