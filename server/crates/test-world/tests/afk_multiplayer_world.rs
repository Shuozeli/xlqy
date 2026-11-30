use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{
    parse, EquipmentSlotSeed, ItemReference, ProfessionSeed, SkillReference,
    StaticReferenceCatalogue,
};

const WORLD: &str = include_str!("fixtures/afk-multiplayer-ancient-beast.world.json");

fn catalogue() -> StaticReferenceCatalogue {
    StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string(), "试炼幻境".to_string()]),
        items: BTreeMap::from([
            (
                "玉蓝珊冠".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Head),
            ),
            (
                "凤凰项链".to_string(),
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
                "思雨手镯".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Wrist),
            ),
            (
                "玄仙道衣".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Body),
            ),
            (
                "冰缕靴".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Feet),
            ),
            (
                "炎蛇食妖剑".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Weapon),
            ),
            (
                "圣灵冠".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Head),
            ),
            (
                "翠联三环".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Accessory),
            ),
            (
                "启缘钻戒".to_string(),
                ItemReference {
                    allowed_equipment_slots: BTreeSet::from([
                        EquipmentSlotSeed::RingLeft,
                        EquipmentSlotSeed::RingRight,
                    ]),
                    max_stack: 1,
                },
            ),
            (
                "烈焰护手".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Wrist),
            ),
            (
                "公明华衣".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Body),
            ),
            (
                "王者之靴".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Feet),
            ),
            (
                "噬魂血魔杖".to_string(),
                ItemReference::equipment(EquipmentSlotSeed::Weapon),
            ),
        ]),
        skills: BTreeMap::from([
            (
                "道家/符术/001".to_string(),
                SkillReference {
                    profession: Some(ProfessionSeed::Taoist),
                    max_level: 9,
                },
            ),
            (
                "儒家/火系/014".to_string(),
                SkillReference {
                    profession: Some(ProfessionSeed::Scholar),
                    max_level: 9,
                },
            ),
        ]),
        ..Default::default()
    }
}

#[test]
fn multiplayer_ancient_beast_world_resolves_two_independent_accounts() {
    // Arrange
    let world = parse(WORLD).expect("multiplayer ancient-beast world parses");

    // Act
    let report = world
        .resolve(&catalogue())
        .expect("multiplayer ancient-beast world resolves");

    // Assert
    assert_eq!(report.id, "afk/multiplayer-ancient-beast");
    assert_eq!(report.accounts.len(), 2);
    assert_eq!(report.character_count, 2);
    assert_eq!(world.accounts[0].id, "afk-party-leader-account");
    assert_eq!(world.accounts[1].id, "afk-party-member-account");
    assert_eq!(world.accounts[0].characters[0].name, "试炼队长");
    assert_eq!(world.accounts[1].characters[0].name, "试炼队友");
}

#[test]
fn multiplayer_ancient_beast_characters_share_the_source_map_and_start_nearby() {
    // Arrange
    let world = parse(WORLD).expect("multiplayer ancient-beast world parses");
    let leader = &world.accounts[0].characters[0];
    let member = &world.accounts[1].characters[0];

    // Act
    let dx = i64::from(leader.location.x) - i64::from(member.location.x);
    let dy = i64::from(leader.location.y) - i64::from(member.location.y);
    let source_distance_squared = dx * dx + 4 * dy * dy;

    // Assert
    assert_eq!(leader.location.map, "试炼幻境");
    assert_eq!(member.location.map, "试炼幻境");
    assert!(source_distance_squared <= 10_000);
    assert!(world.accounts.iter().all(|account| {
        let character = &account.characters[0];
        character.level == 90
            && character.ascension == 3
            && character.skills.len() == 1
            && character.equipment.len() == 8
    }));
}
