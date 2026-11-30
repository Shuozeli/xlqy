use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/assistant-auto-open-matrix.world.json");
const PACKAGES: [&str; 11] = [
    "小破包",
    "大破包",
    "小布包",
    "大布包",
    "小麻包",
    "大麻包",
    "初级药包",
    "二级药包",
    "三级药包",
    "四级药包",
    "五级药包",
];

#[test]
fn auto_open_matrix_declares_all_source_packages_priority_and_capacity_edges() {
    // Arrange
    let mut items = PACKAGES
        .into_iter()
        .map(|name| (name.to_string(), ItemReference::stackable(99)))
        .collect::<BTreeMap<_, _>>();
    items.insert("骨片".to_string(), ItemReference::stackable(99));
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items,
        ..Default::default()
    };

    // Act
    let world = parse(WORLD).expect("assistant auto-open matrix parses");
    let report = world
        .resolve(&references)
        .expect("assistant auto-open matrix resolves");

    // Assert
    assert_eq!(report.id, "assistant/auto-open-matrix-browser");
    assert_eq!(report.character_count, 14);
    let characters = &world.accounts[0].characters;
    for (character, package) in characters.iter().take(11).zip(PACKAGES) {
        assert_eq!(character.bag.len(), 1);
        assert_eq!(character.bag[0].item, package);
    }
    assert_eq!(
        characters[11]
            .bag
            .iter()
            .map(|item| item.item.as_str())
            .collect::<Vec<_>>(),
        [
            "五级药包",
            "四级药包",
            "三级药包",
            "二级药包",
            "初级药包",
            "大麻包",
            "小麻包",
            "大布包",
            "小布包",
            "大破包",
            "小破包",
        ]
    );
    assert_eq!(characters[12].bag_ranges[0].last_slot, 39);
    assert_eq!(characters[13].bag_ranges[0].last_slot, 40);
}
