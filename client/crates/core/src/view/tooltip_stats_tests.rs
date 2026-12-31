use super::*;
use crate::v3_ui::rules_tests::rules;

#[test]
fn a_mount_shows_what_its_tier_adds_on_the_server() {
    // Arrange
    let rules = rules("items/pet_mount_progression.json");
    let levels = rules["mount_tier"]["levels"].as_array().expect("a list");

    // Act
    let shown = MOUNT_TIER_BONUS.to_vec();

    // Assert
    let expected: Vec<_> = levels
        .iter()
        .map(|level| {
            let number = |key: &str| level[key].as_i64().expect("a number");
            (number("attack"), number("defend"), number("accuracy"), number("dodge"))
        })
        .collect();
    assert_eq!(shown, expected);
}

#[test]
fn a_pet_grows_by_the_percentage_of_its_aptitude() {
    // Arrange
    let mut definition = ItemDef { kind: ItemKind::Pet, ..Default::default() };
    definition.stats.life = 1_000;
    let pet = |pet_aptitude| ItemInstance { pet_aptitude, ..Default::default() };

    // Act
    let life = [0, 1, 10, 11]
        .map(|aptitude| EffectiveTooltipStats::from_source(&pet(aptitude), &definition).life);

    // Assert
    assert_eq!(life, [1_000, 1_030, 1_350, 1_350]);
}
