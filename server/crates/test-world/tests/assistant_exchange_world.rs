use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/assistant-exchange.world.json");

#[test]
fn exchange_browser_world_covers_all_source_exchange_kinds_and_negative_paths() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string(), "试炼幻境".to_string()]),
        items: BTreeMap::from([
            ("谪仙露".to_string(), ItemReference::stackable(99)),
            ("魔魄".to_string(), ItemReference::stackable(99)),
            ("试炼石".to_string(), ItemReference::stackable(99)),
        ]),
        ..Default::default()
    };

    // Act
    let world = parse(WORLD).expect("assistant exchange world parses");
    let report = world
        .resolve(&references)
        .expect("assistant exchange world resolves");

    // Assert
    assert_eq!(report.id, "assistant/exchange-browser");
    assert!(matches!(
        world.clock,
        xlqy3_test_world::ClockSeed::Controlled { .. }
    ));
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "兑换助手甲");
    assert_eq!(character.location.map, "杭州城");
    assert_eq!(
        (character.location.x, character.location.y),
        (16_768, 9_088)
    );
    assert_eq!(character.bag.len(), 1);
    assert_eq!(character.bag[0].item, "魔魄");
    assert_eq!(character.bag[0].quantity, 2);
    let immortal_dew = &world.accounts[0].characters[1];
    assert_eq!(immortal_dew.name, "兑换助手谪仙露");
    assert_eq!(immortal_dew.location.map, "杭州城");
    assert_eq!(
        (immortal_dew.location.x, immortal_dew.location.y),
        (13_056, 10_304)
    );
    assert_eq!(immortal_dew.bag[0].item, "谪仙露");
    assert_eq!(immortal_dew.bag[0].quantity, 1);
    let trial_stone = &world.accounts[0].characters[2];
    assert_eq!(trial_stone.name, "兑换助手试炼石");
    assert_eq!(trial_stone.location.map, "杭州城");
    assert_eq!(
        (trial_stone.location.x, trial_stone.location.y),
        (11_264, 10_176)
    );
    assert_eq!(trial_stone.bag[0].item, "试炼石");
    assert_eq!(trial_stone.bag[0].quantity, 1);
    let empty = &world.accounts[0].characters[3];
    assert_eq!(empty.name, "兑换助手乙");
    assert!(empty.bag.is_empty());
    let wrong_map = &world.accounts[0].characters[4];
    assert_eq!(wrong_map.name, "兑换助手丙");
    assert_eq!(wrong_map.location.map, "试炼幻境");
    assert_eq!(wrong_map.bag[0].item, "魔魄");
    let manual_stop = &world.accounts[0].characters[5];
    assert_eq!(manual_stop.name, "兑换助手停止");
    assert_eq!(manual_stop.location.map, "杭州城");
    assert_eq!(
        (manual_stop.location.x, manual_stop.location.y),
        (16_256, 9_088),
        "manual-stop coverage must begin outside the 魔魄 exchange rectangle",
    );
    assert_eq!(manual_stop.bag[0].item, "魔魄");
    assert_eq!(manual_stop.bag[0].quantity, 1);
}
