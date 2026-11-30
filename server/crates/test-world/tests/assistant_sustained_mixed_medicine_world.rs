use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{
    parse, EquipmentSlotSeed, ItemReference, ProfessionSeed, SkillReference,
    StaticReferenceCatalogue,
};

const WORLD: &str = include_str!("fixtures/assistant-sustained-mixed-medicine.world.json");

fn catalogue() -> StaticReferenceCatalogue {
    StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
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
            ("尺素仙笺".to_string(), ItemReference::stackable(1)),
            ("七星符".to_string(), ItemReference::stackable(1)),
            ("试炼卷轴".to_string(), ItemReference::stackable(1)),
            ("土地卷轴".to_string(), ItemReference::stackable(1)),
            ("小还丹".to_string(), ItemReference::stackable(99)),
            ("馒头".to_string(), ItemReference::stackable(99)),
            ("二锅头".to_string(), ItemReference::stackable(99)),
            ("低级饲料".to_string(), ItemReference::stackable(99)),
        ]),
        skills: BTreeMap::from([
            (
                "道家/符术/001".to_string(),
                SkillReference {
                    profession: Some(ProfessionSeed::Taoist),
                    max_level: 30,
                },
            ),
            (
                "道家/咒术/001".to_string(),
                SkillReference {
                    profession: Some(ProfessionSeed::Taoist),
                    max_level: 30,
                },
            ),
            (
                "生活/剥取".to_string(),
                SkillReference {
                    profession: None,
                    max_level: 10,
                },
            ),
            (
                "生活/采集".to_string(),
                SkillReference {
                    profession: None,
                    max_level: 10,
                },
            ),
            (
                "生活/挖矿".to_string(),
                SkillReference {
                    profession: None,
                    max_level: 10,
                },
            ),
        ]),
        ..Default::default()
    }
}

#[test]
fn sustained_mixed_world_starts_each_pool_one_medicine_below_half() {
    // Arrange
    let world = parse(WORLD).expect("sustained mixed medicine world parses");

    // Act
    let report = world
        .resolve(&catalogue())
        .expect("sustained mixed medicine world resolves");

    // Assert
    assert_eq!(report.id, "assistant/sustained-mixed-medicine");
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "Art混合药战甲");
    assert_eq!(character.level, 80);
    assert_eq!(character.ascension, 3);
    assert_eq!(character.pools.life, Some(3271));
    assert_eq!(character.pools.thew, Some(996));
    // Level-nine 召唤石俑 costs 430 mana before the medicine stage. The
    // remaining 2771 plus one 60-point 二锅头 crosses the 2830 half threshold.
    assert_eq!(character.pools.mana, Some(3201));
    assert_eq!(character.pools.pet_life, Some(2826));
    assert_eq!(character.equipment.len(), 10);
    assert_eq!(character.equipment[9].slot, EquipmentSlotSeed::Pet);
    assert_eq!(character.equipment[9].item, "雪刃虎");
    assert_eq!(
        character
            .bag
            .iter()
            .map(|item| (item.slot, item.item.as_str(), item.quantity))
            .collect::<Vec<_>>(),
        vec![
            (0, "尺素仙笺", 1),
            (1, "七星符", 1),
            (2, "试炼卷轴", 1),
            (3, "土地卷轴", 1),
            (20, "小还丹", 1),
            (21, "馒头", 1),
            (22, "二锅头", 1),
            (23, "低级饲料", 1),
        ]
    );
    assert_eq!(character.skills.len(), 5);
    assert_eq!(character.quick_skills.len(), 2);
}
