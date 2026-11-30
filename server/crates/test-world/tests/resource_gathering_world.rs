use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, ProfessionSeed, SkillReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/resource-gathering-gates.world.json");

fn catalogue() -> StaticReferenceCatalogue {
    StaticReferenceCatalogue {
        maps: BTreeSet::from(["仙霞岭秘道".to_string(), "杭州城".to_string()]),
        skills: BTreeMap::from([(
            "生活/采集".to_string(),
            SkillReference {
                profession: None,
                max_level: 7,
            },
        )]),
        ..Default::default()
    }
}

#[test]
fn gathering_world_declares_each_level_gate_as_an_independent_state() {
    // Arrange
    let world = parse(WORLD).expect("gathering gate fixture parses");

    // Act
    let report = world
        .resolve(&catalogue())
        .expect("gathering gate fixture resolves");

    // Assert
    assert_eq!(report.id, "resources/gathering-level-gates");
    assert_eq!(report.accounts.len(), 5);
    assert_eq!(report.character_count, 5);

    let characters = world
        .accounts
        .iter()
        .map(|account| &account.characters[0])
        .collect::<Vec<_>>();
    let skill_level = |index: usize| {
        characters[index]
            .skills
            .iter()
            .find(|skill| skill.skill == "生活/采集")
            .map(|skill| skill.level)
    };

    assert_eq!((characters[0].level, skill_level(0)), (20, Some(2)));
    assert_eq!((characters[1].level, skill_level(1)), (19, Some(2)));
    assert_eq!((characters[2].level, skill_level(2)), (20, Some(1)));
    assert_eq!((characters[3].level, skill_level(3)), (20, None));
    assert_eq!((characters[4].level, skill_level(4)), (1, Some(1)));
    assert!(characters
        .iter()
        .all(|character| character.profession == ProfessionSeed::Taoist));
    assert!(matches!(
        world.clock,
        xlqy3_test_world::ClockSeed::Controlled { .. }
    ));
}

#[test]
fn gathering_world_places_each_player_in_source_click_range_of_its_resource() {
    // Arrange
    let world = parse(WORLD).expect("gathering gate fixture parses");
    let resource_positions = [
        (9824, 8368),
        (23200, 7312),
        (10144, 1200),
        (12704, 8784),
        (4704, 14800),
    ];

    // Act
    let distances = world
        .accounts
        .iter()
        .zip(resource_positions)
        .map(|(account, (resource_x, resource_y))| {
            let player = &account.characters[0].location;
            let dx = i64::from(resource_x) - i64::from(player.x);
            let dy = i64::from(resource_y) - i64::from(player.y);
            dx * dx + 4 * dy * dy
        })
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(distances, vec![4096; 5]);
    assert!(distances
        .iter()
        .all(|distance_squared| *distance_squared <= 10_000));
}
