use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, SkillReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/afk-three-ascension.world.json");

fn catalogue() -> StaticReferenceCatalogue {
    StaticReferenceCatalogue {
        maps: BTreeSet::from([
            "杭州城".to_string(),
            "试炼幻境".to_string(),
            "七星洞二层".to_string(),
            "花雨洞二层".to_string(),
        ]),
        skills: BTreeMap::from([(
            "道家/符术/001".to_string(),
            SkillReference {
                profession: Some(xlqy3_test_world::ProfessionSeed::Taoist),
                max_level: 9,
            },
        )]),
        ..Default::default()
    }
}

#[test]
fn three_ascension_afk_world_resolves_each_map_as_an_independent_character() {
    // Arrange
    let world = parse(WORLD).expect("three-ascension AFK fixture parses");

    // Act
    let report = world
        .resolve(&catalogue())
        .expect("three-ascension AFK fixture resolves");

    // Assert
    assert_eq!(report.id, "afk/three-ascension-map-suite");
    assert_eq!(report.accounts.len(), 3);
    assert_eq!(report.character_count, 3);
    let characters = world
        .accounts
        .iter()
        .map(|account| &account.characters[0])
        .collect::<Vec<_>>();
    assert!(characters
        .iter()
        .all(|character| character.level == 90 && character.ascension == 3));
    assert_eq!(
        characters
            .iter()
            .map(|character| character.location.map.as_str())
            .collect::<Vec<_>>(),
        ["试炼幻境", "七星洞二层", "花雨洞二层"]
    );
}

#[test]
fn three_ascension_afk_characters_start_in_range_of_a_source_monster() {
    // Arrange
    let world = parse(WORLD).expect("three-ascension AFK fixture parses");
    let source_spawns = [(10_144_i64, 2_160_i64), (11_488, 6_576), (4_128, 6_832)];

    // Act
    let distances = world
        .accounts
        .iter()
        .zip(source_spawns)
        .map(|(account, (monster_x, monster_y))| {
            let player = &account.characters[0].location;
            let dx = monster_x - i64::from(player.x);
            let dy = monster_y - i64::from(player.y);
            dx * dx + 4 * dy * dy
        })
        .collect::<Vec<_>>();

    // Assert
    assert_eq!(distances, [4_096, 4_096, 4_096]);
    assert!(distances
        .iter()
        .all(|distance_squared| *distance_squared <= 10_000));
}
