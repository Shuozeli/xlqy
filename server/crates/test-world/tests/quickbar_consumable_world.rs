use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/quickbar-consumable.world.json");

#[test]
fn quickbar_consumable_world_starts_with_low_thew_and_an_unbound_food_stack() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items: BTreeMap::from([("馒头".to_string(), ItemReference::stackable(99))]),
        ..Default::default()
    };
    let world = parse(WORLD).expect("quickbar consumable world parses");

    // Act
    let report = world
        .resolve(&references)
        .expect("quickbar consumable world resolves");

    // Assert
    assert_eq!(report.id, "inventory/quickbar-consumable");
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "快捷物品甲");
    assert_eq!(character.pools.thew, Some(0));
    assert!(character.quick_items.is_empty());
    assert_eq!(character.bag.len(), 1);
    assert_eq!(character.bag[0].slot, 0);
    assert_eq!(character.bag[0].item, "馒头");
    assert_eq!(character.bag[0].quantity, 3);
}
