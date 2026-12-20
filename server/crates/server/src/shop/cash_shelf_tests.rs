//! XLQY 3.0 contract: Classic 藏珍阁老 UI settles strictly in pure 「钱」
//! (`gold`, never `item_gold` / 元宝), selling utility / catalysts / emergency
//! supplies while delisting exp pills and all Category-C core assets.

use xlqy3_shared::models::{PlayerState, ShopKind};

use crate::items::ItemCatalogue;
use crate::shop::ShopCatalogue;

#[test]
fn v3_classic_treasury_delists_exp_pills_and_sells_utility_for_pure_money() {
    let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut items = ItemCatalogue::load(&data).expect("items");
    let shops = ShopCatalogue::load(&data, &mut items).expect("shops");
    let cash_shop = shops
        .shops
        .iter()
        .find(|s| s.kind == ShopKind::Cash)
        .expect("classic treasury shop entry in data");
    let mut player = PlayerState::default();
    player.gold = 100_000;
    player.item_gold = 0;
    let mut rng = rand::rngs::SmallRng::seed_from_u64(1);
    use rand::SeedableRng;
    let err = shops
        .buy(&mut player, cash_shop, "经验丹", 1, &items, 20_000, &mut rng)
        .expect_err("exp pills must stay delisted from 藏珍阁 in XLQY 3.0");
    assert_eq!(err.0, "item-not-in-shop");

    let bought = shops
        .buy(
            &mut player,
            cash_shop,
            "滤鼎催化液",
            2,
            &items,
            20_000,
            &mut rng,
        )
        .expect("utility catalysts must be purchasable with pure money");
    assert_eq!(bought.total_price, 10_000);
    assert_eq!(player.gold, 90_000);
    assert_eq!(player.item_gold, 0);
}
