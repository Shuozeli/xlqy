use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{
    parse, EquipmentSlotSeed, ItemReference, ProfessionSeed, StaticReferenceCatalogue,
};

const WORLD: &str = include_str!("fixtures/mount-state.world.json");

#[test]
fn mount_state_world_equips_the_source_mount_for_a_qualified_scholar() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        items: BTreeMap::from([(
            "云晶雀".to_string(),
            ItemReference::equipment(EquipmentSlotSeed::Mount),
        )]),
        ..Default::default()
    };
    let world = parse(WORLD).expect("mount state world parses");

    // Act
    let report = world
        .resolve(&references)
        .expect("mount state world resolves");

    // Assert
    assert_eq!(report.id, "equipment/mount-state");
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "坐骑状态甲");
    assert_eq!(character.level, 90);
    assert_eq!(character.profession, ProfessionSeed::Scholar);
    assert_eq!(character.equipment.len(), 1);
    assert_eq!(character.equipment[0].slot, EquipmentSlotSeed::Mount);
    assert_eq!(character.equipment[0].item, "云晶雀");
}
