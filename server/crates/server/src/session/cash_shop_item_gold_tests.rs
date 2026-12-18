//! XLQY 3.0 contract: 藏珍阁 cash-shop purchases are disabled on the server
//! and never mutate `item_gold` (`data/v3/economy.json`).

use super::rejected_shop_result;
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
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        item_gold: 0,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(7);

    let err = shops
        .buy(&mut player, shop, "魔魄", 50, &items, 20_000, &mut rng)
        .expect_err("cash shop must be disabled in XLQY 3.0");
    assert_eq!(err.0, "cash-shop-disabled-in-v3");
    let result = wire_item_gold(&rejected_shop_result(&player, &shop.id, err.0, "魔魄", 50));
    assert_eq!(result, 0);
}

#[test]
fn refused_cash_purchase_frame_carries_the_unchanged_item_gold() {
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        item_gold: 0,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(9);

    let err = shops
        .buy(&mut player, shop, "魔魄", 50, &items, 20_000, &mut rng)
        .expect_err("cash shop disabled");
    assert_eq!(err.0, "cash-shop-disabled-in-v3");
    assert_eq!(
        wire_item_gold(&rejected_shop_result(&player, &shop.id, err.0, "魔魄", 50)),
        0
    );
}
