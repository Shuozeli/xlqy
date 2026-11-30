use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, SkillReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/resource-showcase.world.json");

fn catalogue() -> StaticReferenceCatalogue {
    StaticReferenceCatalogue {
        maps: BTreeSet::from(["天乾".to_string()]),
        skills: BTreeMap::from([
            (
                "生活/挖矿".to_string(),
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
                "生活/剥取".to_string(),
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
fn complete_resource_showcase_declares_all_source_actions_for_every_actor_variant() {
    // Arrange
    let world = parse(WORLD).expect("resource showcase fixture parses");

    // Act
    let report = world
        .resolve(&catalogue())
        .expect("resource showcase fixture resolves");

    // Assert
    assert_eq!(report.id, "resources/complete-showcase");
    let characters = world
        .accounts
        .iter()
        .flat_map(|account| &account.characters)
        .collect::<Vec<_>>();
    assert_eq!(characters.len(), 6);
    assert!(characters.iter().all(|character| {
        character.level == 90
            && character.location.map == "天乾"
            && character.location.x == 1878
            && character.location.y == 892
    }));
    let actor_variants = characters
        .iter()
        .map(|character| format!("{:?}/{:?}", character.profession, character.gender))
        .collect::<BTreeSet<_>>();
    assert_eq!(actor_variants.len(), 6);
    assert!(characters.iter().all(|character| {
        character
            .skills
            .iter()
            .map(|skill| skill.skill.as_str())
            .collect::<Vec<_>>()
            == vec!["生活/挖矿", "生活/采集", "生活/剥取"]
    }));
}
