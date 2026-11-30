use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/item-extension-icons.world.json");
const ITEMS: [&str; 7] = [
    "荧光点点",
    "鸾凤合鸣",
    "雪纷飞",
    "桃舞飘香",
    "星光灿烂",
    "心心相印",
    "龙凤两仪",
];

#[test]
fn extension_normalization_world_places_every_regression_item_in_a_visible_slot() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items: ITEMS
            .iter()
            .map(|name| (name.to_string(), ItemReference::stackable(100)))
            .collect::<BTreeMap<_, _>>(),
        ..Default::default()
    };
    let world = parse(WORLD).expect("item extension icon world parses");

    // Act
    let report = world
        .resolve(&references)
        .expect("item extension icon world resolves");

    // Assert
    assert_eq!(report.id, "items/extension-normalization-icons");
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.location.map, "杭州城");
    assert_eq!(character.bag.len(), ITEMS.len());
    assert_eq!(
        character
            .bag
            .iter()
            .map(|entry| (entry.slot, entry.item.as_str()))
            .collect::<Vec<_>>(),
        ITEMS
            .iter()
            .enumerate()
            .map(|(slot, name)| (slot as u16, *name))
            .collect::<Vec<_>>()
    );
}
