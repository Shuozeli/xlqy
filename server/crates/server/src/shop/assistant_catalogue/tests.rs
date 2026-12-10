use super::*;
use crate::items::ItemCatalogue;
use crate::shop::{ShopCatalogue, ShopError};

fn catalogue() -> ShopCatalogue {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&root).unwrap();
    ShopCatalogue::load(&root, &items).unwrap()
}

#[test]
fn all_nineteen_original_assistant_categories_resolve_without_npc_or_player_state() {
    let shops = catalogue();
    for name in [
        "布料", "菜店", "宠物", "当铺", "符纸", "护腕", "酒楼", "客栈", "粮店", "帽子", "佩戴",
        "肉铺", "丝线", "武器", "鞋子", "药铺", "衣服", "杂货", "坐骑",
    ] {
        // Arrange: exact original local catalogue path, no fabricated NPC.
        let id = format!("normal/杭州城/{name}");
        // Act
        let result = assistant_catalogue(&shops, &id);
        // Assert
        let shop = result.unwrap();
        assert_eq!(shop.id, id);
        assert_eq!(shop.name, name);
        assert!(!shop.entries.is_empty());
    }
}

#[test]
fn detached_catalogue_does_not_grant_access_to_other_normal_or_cash_shops() {
    let shops = catalogue();
    for shop in &shops.shops {
        if shop.area == "杭州城" && shop.kind == crate::shop::ShopKind::Normal {
            continue;
        }
        // Arrange
        let id = &shop.id;
        // Act
        let result = assistant_catalogue(&shops, id);
        // Assert
        assert_eq!(result.unwrap_err(), ShopError("not-assistant-shop"));
    }
}

#[test]
fn catalogue_open_does_not_authorize_a_later_purchase_outside_city() {
    for (map_mode, reason) in [
        (Some(1), "normal-shop-disabled-outside-city"),
        (Some(2), "normal-shop-disabled-outside-city"),
        (None, "unknown-map"),
    ] {
        // Arrange: the catalogue was available to browse, not a transaction lease.
        let shops = catalogue();
        let id = "normal/杭州城/药铺";
        assert!(assistant_catalogue(&shops, id).is_ok());
        // Act
        let result = authorize_assistant_transaction(&shops, map_mode, id);
        // Assert
        assert_eq!(result.unwrap_err(), ShopError(reason));
    }
}

#[test]
fn city_authorization_keeps_the_original_catalogue_scope() {
    for (id, reason) in [
        ("cash/藏珍阁/符纸", "not-assistant-shop"),
        ("normal/杭州城/不存在", "unknown-shop"),
    ] {
        // Arrange
        let shops = catalogue();
        // Act
        let result = authorize_assistant_transaction(&shops, Some(0), id);
        // Assert
        assert_eq!(result.unwrap_err(), ShopError(reason));
    }
}

#[test]
fn city_assistant_purchase_credits_inventory_and_debits_source_price_without_npc() {
    use rand::{rngs::StdRng, SeedableRng};
    // Arrange
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = ItemCatalogue::load(&root).unwrap();
    let shops = ShopCatalogue::load(&root, &items).unwrap();
    let shop = authorize_assistant_transaction(&shops, Some(0), "normal/杭州城/药铺").unwrap();
    let entry = shop.entries.iter().find(|entry| entry.available).unwrap();
    let price = items
        .definition(&entry.item_name)
        .unwrap()
        .economy
        .base_price as u64;
    let mut player = crate::shop::PlayerState {
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 10_000_000,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut rng = StdRng::seed_from_u64(19);
    // Act
    let result = shops.buy(&mut player, shop, &entry.item_name, 1, &items, 0, &mut rng);
    // Assert
    let transaction = result.unwrap();
    assert_eq!(transaction.total_price, price);
    assert_eq!(player.wallet.gold, 10_000_000 - price);
    assert!(player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == entry.item_name && item.quantity == 1));
}

#[test]
fn unknown_catalogue_fails_closed() {
    // Arrange
    let shops = catalogue();
    // Act
    let result = assistant_catalogue(&shops, "normal/杭州城/不存在");
    // Assert
    assert_eq!(result.unwrap_err(), ShopError("unknown-shop"));
}
