//! XLQY 3.0 contract: 强化宝石 is delisted from all shops (`data/v3/economy.json`).

use rand::rngs::SmallRng;
use rand::SeedableRng;
use xlqy3_shared::models::{PlayerState, ShopKind};

use crate::items::ItemCatalogue;
use crate::shop::ShopCatalogue;

#[test]
fn v3_delists_enhancement_gems_from_shops() {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &mut items).expect("shops");
    let normal_shop = shops
        .shops
        .iter()
        .find(|s| s.kind == ShopKind::Normal)
        .expect("normal shop");
    let mut player = PlayerState::default();
    player.gold = 1_000_000;
    let mut rng = SmallRng::seed_from_u64(1);
    let err = shops
        .buy(&mut player, normal_shop, "强化宝石", 1, &items, 20_000, &mut rng)
        .expect_err("强化宝石 must be delisted in XLQY 3.0");
    assert_eq!(err.0, "item-delisted-in-v3");
}
