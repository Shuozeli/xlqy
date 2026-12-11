use super::{ENHANCEMENT_GEM, GEM_SHOPS};
use crate::{items::ItemCatalogue, shop::ShopCatalogue};
use rand::{rngs::StdRng, SeedableRng};
use std::path::{Path, PathBuf};
use xlqy3_shared::models::{PlayerState, ShopCurrency};

fn data_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data")
}

fn catalogues() -> (ItemCatalogue, ShopCatalogue) {
    let items = ItemCatalogue::load(&data_root()).expect("source items");
    let shops = ShopCatalogue::load(&data_root(), &items).expect("source shops");
    (items, shops)
}

#[test]
fn talisman_sellers_list_the_enhancement_gem_at_its_item_list_price() {
    // Arrange
    let (items, shops) = catalogues();

    // Act
    let listings = GEM_SHOPS.map(|id| {
        let shop = shops
            .authorize(
                id,
                &id.split('/').nth(1).unwrap().to_string(),
                Some("符纸道人"),
            )
            .expect("符纸道人 opens the shop");
        shops.list(shop, &items, 20_000)
    });

    // Assert
    for listing in listings {
        let gem = listing
            .iter()
            .find(|entry| entry.item_name == ENHANCEMENT_GEM)
            .expect("强化宝石 on sale");
        assert_eq!(gem.unit_price, 160);
        assert_eq!(gem.currency, ShopCurrency::Gold);
        assert!(gem.available);
        assert_eq!((gem.hud_x, gem.hud_y), (155, 77));
    }
}

#[test]
fn buying_one_hundred_enhancement_gems_charges_sixteen_thousand_gold() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop(GEM_SHOPS[0]).expect("杭州城 符纸");
    let mut player = PlayerState {
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 20_000,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let mut rng = StdRng::seed_from_u64(7);

    // Act
    let outcome = shops
        .buy(
            &mut player,
            shop,
            ENHANCEMENT_GEM,
            100,
            &items,
            20_000,
            &mut rng,
        )
        .expect("强化宝石 is purchasable");

    // Assert
    assert_eq!((outcome.quantity, outcome.total_price), (100, 16_000));
    assert_eq!(player.wallet.gold, 4_000);
    let bought = player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|slot| slot.name == ENHANCEMENT_GEM)
        .map(|slot| slot.quantity)
        .sum::<u16>();
    assert_eq!(bought, 100);
}

#[test]
fn enhancement_charms_stay_on_sale_in_the_cash_shop() {
    // Arrange
    let (items, shops) = catalogues();
    let shop = shops.shop("cash/藏珍阁/最新").expect("藏珍阁 最新");

    // Act
    let listing = shops.list(shop, &items, 20_000);

    // Assert
    for (name, price) in [("强化幸运符", 50), ("强化灵符", 100)] {
        let entry = listing
            .iter()
            .find(|entry| entry.item_name == name)
            .unwrap();
        assert_eq!(
            (entry.unit_price, entry.currency),
            (price, ShopCurrency::ItemGold)
        );
    }
}
