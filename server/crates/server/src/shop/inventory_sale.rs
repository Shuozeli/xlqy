use super::{sell, ItemCatalogue, PlayerState, ShopError, ShopResult, ShopTransaction};

/// Original Assistant.cpp -> Shop::SaleItem needs a city, not an open NPC shop.
/// The map's PK rule is intentionally distinct from the player's chosen PK mode.
pub fn sell_inventory(
    player: &mut PlayerState,
    map_pk_mode: Option<u8>,
    slot: u8,
    quantity: u16,
    items: &ItemCatalogue,
) -> ShopResult<ShopTransaction> {
    authorize(map_pk_mode)?;
    sell(player, slot, quantity, items)
}

fn authorize(map_pk_mode: Option<u8>) -> ShopResult<()> {
    match map_pk_mode {
        Some(0) => Ok(()),
        Some(_) => Err(ShopError("normal-shop-disabled-outside-city")),
        None => Err(ShopError("unknown-map")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> ItemCatalogue {
        ItemCatalogue::load(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .unwrap()
    }

    #[test]
    fn city_inventory_sale_uses_whole_stack_and_credits_source_price_without_shop_context() {
        // Arrange
        let items = items();
        let mut player = PlayerState {
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        player.inventory.bag[43] = Some(items.new_slot("鸡肉", 3).unwrap());
        let expected = i64::from(items.definition("鸡肉").unwrap().economy.base_price) * 3 / 2;
        // Act
        let result = sell_inventory(&mut player, Some(0), 43, 3, &items).unwrap();
        // Assert
        assert!(result.shop_id.is_empty());
        assert_eq!(result.quantity, 3);
        assert_eq!(result.total_price, expected as u64);
        assert_eq!(player.wallet.gold, 100 + expected as u64);
        assert!(player.inventory.bag[43].is_none());
    }

    #[test]
    fn original_detached_sale_does_not_add_a_dead_player_restriction() {
        // Arrange: RecvSellItem checks the city and item, but not the dead flag.
        let items = items();
        let mut player = PlayerState {
            actor: xlqy3_shared::models::ActorState {
                dead: true,
                ..Default::default()
            },
            wallet: xlqy3_shared::models::PlayerWallet {
                gold: 100,
                ..Default::default()
            },
            ..Default::default()
        };
        player.inventory.bag[43] = Some(items.new_slot("鸡肉", 3).unwrap());
        let expected = i64::from(items.definition("鸡肉").unwrap().economy.base_price) * 3 / 2;
        // Act
        let result = sell_inventory(&mut player, Some(0), 43, 3, &items);
        // Assert
        assert_eq!(result.unwrap().total_price, expected as u64);
        assert_eq!(player.wallet.gold, 100 + expected as u64);
        assert!(player.inventory.bag[43].is_none());
        assert!(player.actor.dead);
    }

    #[test]
    fn detached_sale_preserves_inventory_and_money_on_outside_city_or_bound_rejection() {
        for (mode, bound, reason) in [
            (Some(1), false, "normal-shop-disabled-outside-city"),
            (Some(0), true, "sell-bound-item"),
            (None, false, "unknown-map"),
        ] {
            // Arrange
            let items = items();
            let mut player = PlayerState {
                wallet: xlqy3_shared::models::PlayerWallet {
                    gold: 100,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut item = items.new_slot("鸡肉", 3).unwrap();
            item.bound = bound;
            player.inventory.bag[43] = Some(item.clone());
            // Act
            let result = sell_inventory(&mut player, mode, 43, 3, &items);
            // Assert
            assert_eq!(result.unwrap_err(), ShopError(reason));
            assert_eq!(player.wallet.gold, 100);
            assert_eq!(player.inventory.bag[43].as_ref(), Some(&item));
        }
    }
    #[test]
    fn detached_sale_requires_known_city() {
        for (mode, expected) in [
            (Some(0), Ok(())),
            (None, Err(ShopError("unknown-map"))),
            (Some(1), Err(ShopError("normal-shop-disabled-outside-city"))),
        ] {
            // Arrange: server map rule, never a client-supplied city name.
            // Act
            let result = authorize(mode);
            // Assert
            assert_eq!(result, expected);
        }
    }
}
