use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, EquipmentSlotSeed, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/assistant-maintenance.world.json");

#[test]
fn maintenance_browser_world_has_one_damaged_unidentified_weapon() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items: BTreeMap::from([(
            "金鳞刀".to_string(),
            ItemReference::equipment(EquipmentSlotSeed::Weapon),
        )]),
        ..Default::default()
    };

    // Act
    let world = parse(WORLD).expect("assistant maintenance world parses");
    let report = world
        .resolve(&references)
        .expect("assistant maintenance world resolves");

    // Assert
    assert_eq!(report.id, "assistant/maintenance-browser");
    assert!(matches!(
        world.clock,
        xlqy3_test_world::ClockSeed::Controlled { .. }
    ));
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "维护助手甲");
    assert_eq!(character.currencies.gold, Some(1_000_000));
    assert_eq!(character.bag.len(), 1);
    let weapon = &character.bag[0];
    assert_eq!(weapon.slot, 7);
    assert_eq!(weapon.item, "金鳞刀");
    assert_eq!(weapon.wear, Some(50));
    assert!(!weapon.identified);
}
