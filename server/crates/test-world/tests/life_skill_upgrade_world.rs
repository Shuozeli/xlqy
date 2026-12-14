use std::collections::{BTreeMap, BTreeSet};
use xlqy3_test_world::{parse, SkillReference, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/life-skill-upgrade.world.json");

#[test]
fn life_skill_upgrade_world_starts_at_the_exact_source_proficiency_boundary() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        skills: BTreeMap::from([(
            "生活/挖矿".to_string(),
            SkillReference {
                profession: None,
                max_level: 10,
            },
        )]),
        ..Default::default()
    };
    let world = parse(WORLD).expect("life-skill upgrade world parses");

    // Act
    let report = world
        .resolve(&references)
        .expect("life-skill upgrade world resolves");

    // Assert
    assert_eq!(report.id, "skills/life-skill-upgrade");
    let character = &world.accounts[0].characters[0];
    assert_eq!(character.name, "技能甲");
    assert_eq!(character.attributes.life_skill_points, Some(2));
    assert_eq!(character.skills.len(), 1);
    assert_eq!(character.skills[0].skill, "生活/挖矿");
    assert_eq!(character.skills[0].level, 5);
    assert_eq!(character.skills[0].experience, 3600);
}
