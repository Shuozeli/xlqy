use xlqy3_test_world::parse;

const WORLD: &str = include_str!("fixtures/daily-loop.world.json");

#[test]
fn daily_loop_fixture_keeps_combat_real_but_bounded() {
    // Arrange
    let world = parse(WORLD).expect("daily-loop fixture parses");

    // Act
    let character = &world.accounts[0].characters[0];

    // Assert
    assert_eq!(character.ascension, 3);
    assert_eq!(character.attributes.strength, Some(10_000));
    assert_eq!(character.attributes.celerity, Some(10_000));
    assert_eq!(character.attributes.body, Some(100_000));
    assert_eq!(character.attributes.fight_points, Some(200));
}
