use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/assistant-auto-open.world.json");

#[test]
fn auto_open_browser_world_has_one_source_package_and_a_controlled_clock() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items: BTreeMap::from([("小破包".to_string(), ItemReference::stackable(99))]),
        ..Default::default()
    };

    // Act
    let world = parse(WORLD).expect("assistant auto-open world parses");
    let report = world
        .resolve(&references)
        .expect("assistant auto-open world resolves");

    // Assert
    assert_eq!(report.id, "assistant/auto-open-browser");
    assert!(matches!(
        world.clock,
        xlqy3_test_world::ClockSeed::Controlled { .. }
    ));
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "开包助手甲");
    assert_eq!(character.bag.len(), 1);
    assert_eq!(character.bag[0].slot, 0);
    assert_eq!(character.bag[0].item, "小破包");
    assert_eq!(character.bag[0].quantity, 1);
}
