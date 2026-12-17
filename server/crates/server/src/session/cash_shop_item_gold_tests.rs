//! A 藏珍阁 purchase reaches the client with the new 元宝 balance in both
//! FlatBuffers frames the `BuyItem` handler sends (ShopResult + Inventory),
//! so `KmItemShop::m_GoldNum` updates at once (GameMain.cpp:3460-3461).

use super::{accepted_shop_result, inventory_update, rejected_shop_result};
use crate::{items::ItemCatalogue, shop::ShopCatalogue};
use rand::{rngs::StdRng, SeedableRng};
use std::path::Path;
use xlqy3_shared::{
    encode::{decode_s2c, encode_s2c},
    models::{PlayerState, S2cMsg},
};

fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&root).expect("source items");
    let shops = ShopCatalogue::load(&root, &items).expect("source shops");
    (items, shops)
}

fn wire_item_gold(message: &S2cMsg) -> u64 {
    match decode_s2c(&encode_s2c(message)).expect("FlatBuffers round trip") {
        S2cMsg::ShopResult { item_gold, .. } | S2cMsg::Inventory { item_gold, .. } => item_gold,
        other => panic!("unexpected frame {other:?}"),
    }
}

#[test]
fn cash_purchase_frames_carry_the_reduced_item_gold() {
    // Arrange: a new character's 100,000 元宝.
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        item_gold: 100_000,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(7);

    // Act
    let transaction = shops
        .buy(
            &mut player,
            shop,
            "七宝神仙图",
            50,
            &items,
            20_000,
            &mut rng,
        )
        .expect("affordable purchase");
    let result = wire_item_gold(&accepted_shop_result(transaction));
    let inventory = wire_item_gold(&inventory_update(&player));

    // Assert: 50 七宝神仙图 at 10 元宝 each.
    assert_eq!(player.item_gold, 99_500);
    assert_eq!(result, 99_500);
    assert_eq!(inventory, 99_500);
}

#[test]
fn refused_cash_purchase_frame_carries_the_unchanged_item_gold() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        item_gold: 1,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(8);
    let reason = shops
        .buy(
            &mut player,
            shop,
            "七宝神仙图",
            50,
            &items,
            20_000,
            &mut rng,
        )
        .unwrap_err()
        .0;

    // Act
    let result = wire_item_gold(&rejected_shop_result(
        &player,
        reason,
        &shop.id,
        "七宝神仙图",
        50,
    ));

    // Assert
    assert_eq!(reason, "insufficient-item-gold");
    assert_eq!(result, 1);
}
