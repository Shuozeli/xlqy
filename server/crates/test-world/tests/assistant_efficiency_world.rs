use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/assistant-efficiency.world.json");

#[test]
fn efficiency_browser_world_uses_a_controlled_clock_and_source_random_charm() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items: BTreeMap::from([("随机传送符".to_string(), ItemReference::stackable(99))]),
        ..Default::default()
    };

    // Act
    let world = parse(WORLD).expect("assistant efficiency world parses");
    let report = world
        .resolve(&references)
        .expect("assistant efficiency world resolves");

    // Assert
    assert_eq!(report.id, "assistant/efficiency-browser");
    assert!(matches!(
        world.clock,
        xlqy3_test_world::ClockSeed::Controlled { .. }
    ));
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "效率保护甲");
    assert_eq!(character.bag.len(), 1);
    assert_eq!(character.bag[0].item, "随机传送符");
    assert_eq!(character.bag[0].quantity, 2);
}
