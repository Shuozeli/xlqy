use super::*;
use std::path::Path;

fn items() -> ItemCatalogue {
    ItemCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
        .expect("source catalogue")
}

#[test]
fn source_services_use_owned_items_and_exact_costs_without_a_city_or_shop() {
    let items = items();
    let base = items
        .definition("金鳞刀")
        .unwrap()
        .economy
        .base_price
        .max(0) as u64;
    for map in ["杭州城", "试炼幻境"] {
        {
            // Arrange
            let mut player = PlayerState {
                map: map.into(),
                gold: 1_000_000,
                ..Default::default()
            };
            let mut item = items.new_slot("金鳞刀", 1).unwrap();
            item.item_class = 0;
            item.wear_max = 100;
            item.wear = 50;
            player.inventory.bag[7] = Some(item);
            let expected = base / 2;
            // Act
            let result = apply(
                &mut player,
                &items,
                ItemService::Repair,
                ItemContainer::Bag,
                7,
                false,
                0,
            )
            .unwrap();
            // Assert
            assert_eq!(result.changed, 1);
            assert_eq!(result.spent, expected);
            assert_eq!(player.gold, 1_000_000 - expected);
            let item = player.inventory.bag[7].as_ref().unwrap();
            assert_eq!(item.wear, 100);
        }
    }
}

#[test]
fn source_service_without_money_cannot_change_an_owned_item() {
    // Arrange
    let items = items();
    let mut player = PlayerState {
        map: "试炼幻境".into(),
        gold: 0,
        ..Default::default()
    };
    let mut item = items.new_slot("金鳞刀", 1).unwrap();
    item.wear_max = 100;
    item.wear = 50;
    player.inventory.bag[7] = Some(item);
    // Act
    let result = apply(
        &mut player,
        &items,
        ItemService::Repair,
        ItemContainer::Bag,
        7,
        false,
        0,
    );
    // Assert
    assert_eq!(result.unwrap_err(), "repair-insufficient-gold");
    assert_eq!(player.gold, 0);
    assert_eq!(player.inventory.bag[7].as_ref().unwrap().wear, 50);
}

#[test]
fn vending_player_can_still_repair_an_owned_item() {
    // Arrange (SHOP-24: RepairItem never reads m_OnSale)
    let items = items();
    let mut player = PlayerState {
        gold: 1_000_000,
        on_sale: true,
        ..Default::default()
    };
    let mut item = items.new_slot("金鳞刀", 1).unwrap();
    item.wear_max = 100;
    item.wear = 50;
    player.inventory.bag[7] = Some(item);

    // Act
    let result = apply(
        &mut player,
        &items,
        ItemService::Repair,
        ItemContainer::Bag,
        7,
        false,
        0,
    );

    // Assert
    assert_eq!(result.map(|outcome| outcome.changed).ok(), Some(1));
    assert_eq!(player.inventory.bag[7].as_ref().unwrap().wear, 100);
}

#[test]
fn an_older_client_that_asks_to_identify_hears_that_there_is_no_need() {
    // Arrange
    let items = items();
    let mut player = PlayerState { gold: 1_000, ..Default::default() };
    player.inventory.bag[7] = Some(items.new_slot("金鳞刀", 1).unwrap());

    for all_items in [false, true] {
        // Act
        let result =
            apply(&mut player, &items, ItemService::Identify, ItemContainer::Bag, 7, all_items, 0);

        // Assert
        assert_eq!(result.err(), Some("item-already-identified"));
        assert_eq!(player.gold, 1_000);
    }
}
