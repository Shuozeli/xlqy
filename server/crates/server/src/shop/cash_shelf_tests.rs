//! SHOP-08: a 藏珍阁 shelf row carries the attributes of the item it
//! delivers (`KmItemShop::LoadItem` writes 类别/品质/五行/认主/属性/有效期
//! into each shelf `KmItem`), identical to what `cash_buy` hands out.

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

#[test]
fn cash_shelf_row_carries_the_delivered_class_quality_and_flags() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/坐骑").expect("藏珍阁 坐骑");

    // Act
    let listing = shops.list(shop, &items, 20_000);

    // Assert
    let row = listing
        .iter()
        .find(|row| row.item_name == "灵风")
        .expect("灵风 on sale");
    assert_eq!((row.item_class, row.quality), (3, 4));
    assert_eq!(row.appearance_flags, 3_146_241);
    assert!(row.bound);
    assert_eq!(row.expires_at_day, 0);
}

#[test]
fn cash_shelf_row_matches_the_item_the_purchase_delivers() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/坐骑").expect("藏珍阁 坐骑");
    let row = shops
        .list(shop, &items, 20_000)
        .into_iter()
        .find(|row| row.item_name == "灵风")
        .expect("灵风 on sale");
    let mut player = PlayerState {
        item_gold: 1_000_000,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(7);

    // Act
    shops
        .buy(&mut player, shop, "灵风", 1, &items, 20_000, &mut rng)
        .expect("purchase succeeds");

    // Assert
    let bought = player
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|slot| slot.name == "灵风")
        .expect("灵风 delivered");
    assert_eq!(
        (
            bought.item_class,
            bought.quality,
            bought.wu_xing,
            bought.bound,
            bought.appearance_flags,
            bought.expires_at_day,
        ),
        (
            row.item_class,
            row.quality,
            row.wu_xing,
            row.bound,
            row.appearance_flags,
            row.expires_at_day,
        )
    );
}

#[test]
fn normal_shelf_rows_carry_no_cash_attributes() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("normal/杭州城/武器").expect("weapon shop");

    // Act
    let listing = shops.list(shop, &items, 20_000);

    // Assert
    assert!(listing.iter().all(|row| row.item_class == 0
        && row.quality == 0
        && row.appearance_flags == 0
        && row.wu_xing == WuXing::None
        && row.expires_at_day == 0));
}

#[test]
fn everything_the_cash_shop_sells_is_delivered_bound_and_cannot_be_traded() {
    // Arrange
    let (items, shops) = catalogues();
    let on_sale: Vec<_> = shops
        .shops
        .iter()
        .filter(|shop| shop.kind == ShopKind::Cash)
        .flat_map(|shop| {
            shops
                .list(shop, &items, 20_000)
                .into_iter()
                .filter(|row| row.available)
                .map(move |row| (shop, row))
        })
        .collect();
    assert!(on_sale.len() >= 100, "{} rows on sale", on_sale.len());

    for (shop, row) in on_sale {
        let mut player = PlayerState {
            item_gold: 1_000_000,
            ..PlayerState::default()
        };
        let mut rng = StdRng::seed_from_u64(7);

        // Act
        shops
            .buy(
                &mut player,
                shop,
                &row.item_name,
                1,
                &items,
                20_000,
                &mut rng,
            )
            .unwrap_or_else(|error| panic!("{}: {error:?}", row.item_name));

        // Assert
        let bought = player.inventory.bag.iter().flatten().next();
        let bought = bought.unwrap_or_else(|| panic!("{} delivered", row.item_name));
        assert!(row.bound && bought.bound, "{}", row.item_name);
        assert!(
            crate::direct_trade::validate_offer_item(bought, &items, 20_000).is_err(),
            "{}",
            row.item_name
        );
    }
}
