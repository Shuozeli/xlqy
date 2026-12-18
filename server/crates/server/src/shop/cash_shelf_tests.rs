//! XLQY 3.0 contract: 藏珍阁 cash shop is completely retired (`data/v3/economy.json`).

use xlqy3_shared::models::{PlayerState, ShopKind};

use crate::items::ItemCatalogue;
use crate::shop::ShopCatalogue;

#[test]
fn v3_disables_cash_shop_purchases() {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &mut items).expect("shops");
    let cash_shop = shops
        .shops
        .iter()
        .find(|s| s.kind == ShopKind::Cash)
        .expect("legacy cash shop entry in data");
    let mut player = PlayerState::default();
    player.item_gold = 100_000;
    let mut rng = rand::rngs::SmallRng::seed_from_u64(1);
    use rand::SeedableRng;
    let err = shops
        .buy(&mut player, cash_shop, "经验丹", 1, &items, 20_000, &mut rng)
        .expect_err("cash shop must be disabled in XLQY 3.0");
    assert_eq!(err.0, "cash-shop-disabled-in-v3");
}
