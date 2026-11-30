use xlqy3_test_world::parse;

const WORLD: &str = include_str!("fixtures/daily-loop-limit.world.json");

#[test]
fn daily_loop_limit_world_preserves_the_shared_ninth_completion_precondition() {
    // Arrange
    let world = parse(WORLD).expect("daily-loop limit fixture parses");
    // Act
    let character = &world.accounts[0].characters[0];

    // Assert
    assert_eq!(
        character.tasks.source_values["Day"]["循环活动"], 9,
        "the browser must earn the real tenth completion rather than seed it",
    );
    assert_eq!(world.id, "tasks/daily-loop-limit");
}
