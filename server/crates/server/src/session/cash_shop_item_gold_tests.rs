//! XLQY 3.0 contract: Classic 藏珍阁 settles strictly in pure 「钱」 (`gold`)
//! and NEVER reads or mutates `item_gold` (`data/v3/economy.json`).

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
fn cash_purchase_frames_never_touch_item_gold_and_deduct_pure_money() {
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        gold: 50_000,
        item_gold: 0,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(7);

    // Listed utility item settles strictly in `gold` («钱»), leaving `item_gold == 0`.
    let bought = shops
        .buy(&mut player, shop, "滤鼎催化液", 3, &items, 20_000, &mut rng)
        .expect("classic 藏珍阁 sells utility catalysts for pure money");
    assert_eq!(bought.total_price, 15_000);
    assert_eq!(player.gold, 35_000);
    assert_eq!(player.item_gold, 0);

    // Delisted legacy yuanbao item is rejected cleanly without touching `item_gold`.
    let err = shops
        .buy(&mut player, shop, "魔魄", 50, &items, 20_000, &mut rng)
        .expect_err("delisted legacy item must be rejected");
    assert_eq!(err.0, "item-not-in-shop");
    let result = wire_item_gold(&rejected_shop_result(&player, &shop.id, err.0, "魔魄", 50));
    assert_eq!(result, 0);
}

#[test]
fn refused_cash_purchase_frame_carries_the_unchanged_item_gold() {
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/其他").expect("cash shop");
    let mut player = PlayerState {
        gold: 1_000,
        item_gold: 0,
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(9);

    let err = shops
        .buy(&mut player, shop, "滤鼎催化液", 1, &items, 20_000, &mut rng)
        .expect_err("insufficient money must reject purchase");
    assert_eq!(err.0, "insufficient-gold");
    assert_eq!(player.gold, 1_000);
    assert_eq!(
        wire_item_gold(&rejected_shop_result(
            &player,
            &shop.id,
            err.0,
            "滤鼎催化液",
            1
        )),
        0
    );
}
