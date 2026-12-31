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
    assert_eq!(bought.total_price, 14_000);
    assert_eq!(player.gold, 86_000);
    assert_eq!(player.item_gold, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v3_treasury_sells_all_shop_changes_added_cash_items_and_delists_shanyuanguo() {
        let data = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let mut items = ItemCatalogue::load(&data).expect("items");
        let shops = ShopCatalogue::load(&data, &mut items).expect("shops");
        let cash_shop = shops
            .shops
            .iter()
            .find(|s| s.kind == ShopKind::Cash)
            .expect("classic treasury shop entry in data");

        // Every item added to cash/藏珍阁/* in shop_changes.json must appear and be buyable in pure gold.
        let changes_raw =
            std::fs::read_to_string(data.join("items/shop_changes.json")).expect("shop_changes.json");
        let changes: serde_json::Value = serde_json::from_str(&changes_raw).expect("parse shop_changes");
        let listed: std::collections::HashSet<String> = shops
            .list(cash_shop, &items, 20_000)
            .into_iter()
            .map(|v| v.item_name)
            .collect();

        let mut player = PlayerState::default();
        player.gold = 20_000_000;
        player.item_gold = 0;
        use rand::SeedableRng;
        let mut rng = rand::rngs::SmallRng::seed_from_u64(2);

        for entry in changes["added"].as_array().expect("added array") {
            let shop_id = entry["shop"].as_str().unwrap_or("");
            if !shop_id.starts_with("cash/藏珍阁/") {
                continue;
            }
            let name = entry["item"].as_str().expect("added item name");
            assert!(
                listed.contains(name),
                "cash/藏珍阁 added item '{name}' missing from economy.json utility_shop.items"
            );
            player.effects = Default::default();
            let outcome = shops
                .buy(&mut player, cash_shop, name, 1, &items, 20_000, &mut rng)
                .unwrap_or_else(|e| panic!("failed to buy '{name}' from 藏珍阁: {e:?}"));
            assert!(outcome.total_price > 0, "'{name}' price must be positive");
            assert_eq!(player.item_gold, 0);
        }

        // 善缘果 must stay delisted under 3.0.8 PK rules.
        assert!(!listed.contains("善缘果"), "善缘果 must not be listed");
        let err = shops
            .buy(&mut player, cash_shop, "善缘果", 1, &items, 20_000, &mut rng)
            .expect_err("善缘果 must be delisted in 3.0.8");
        assert_eq!(err.0, "item-delisted-in-v3");
    }
}
