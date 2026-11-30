use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, EquipmentSlotSeed, ItemReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/assistant-protection-priority.world.json");

fn catalogue() -> StaticReferenceCatalogue {
    StaticReferenceCatalogue {
        maps: BTreeSet::from(["试炼幻境".to_string()]),
        items: BTreeMap::from([
            (
                "金蝶钗".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Head),
            ),
            (
                "吉祥项链".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Accessory),
            ),
            (
                "缘启钻戒".to_string(),
                ItemReference {
                    allowed_equipment_slots: BTreeSet::from([
                        EquipmentSlotSeed::RingLeft,
                        EquipmentSlotSeed::RingRight,
                    ]),
                    max_stack: 1,
                },
            ),
            (
                "含香手镯".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Wrist),
            ),
            (
                "三霄法裙".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Body),
            ),
            (
                "莲花环绕靴".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Feet),
            ),
            (
                "业火剑".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Weapon),
            ),
            (
                "幻象".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Mount),
            ),
            (
                "雪刃虎".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Pet),
            ),
        ]),
        ..Default::default()
    }
}

#[test]
fn protection_priority_world_declares_one_low_life_equipped_player() {
    // Arrange
    let world = parse(WORLD).expect("protection priority world parses");

    // Act
    let report = world
        .resolve(&catalogue())
        .expect("protection priority world resolves");

    // Assert
    assert_eq!(report.id, "assistant/protection-priority");
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "Art保护优先战甲");
    assert_eq!(character.location.map, "试炼幻境");
    assert_eq!(character.pools.life, Some(1000));
    assert_eq!(character.equipment.len(), 10);
    assert!(character.bag.is_empty());
    assert!(character.skills.is_empty());
    assert!(character.quick_skills.is_empty());
}
