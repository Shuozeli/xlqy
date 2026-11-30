use std::collections::BTreeSet;
use xlqy3_test_world::{parse, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/assistant-team-routing.world.json");

#[test]
fn assistant_team_routing_world_keeps_two_independent_pairs_nearby() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        ..Default::default()
    };

    // Act
    let world = parse(WORLD).expect("assistant team-routing world parses");
    let report = world
        .resolve(&references)
        .expect("assistant team-routing world resolves");

    // Assert
    assert_eq!(report.id, "assistant/team-message-routing");
    assert_eq!(report.accounts.len(), 4);
    assert_eq!(report.character_count, 4);
    let characters = world
        .accounts
        .iter()
        .map(|account| &account.characters[0])
        .collect::<Vec<_>>();
    assert_eq!(
        characters
            .iter()
            .map(|character| character.name.as_str())
            .collect::<Vec<_>>(),
        ["TeamLead", "TeamRun", "TeamCtrl", "CtrlLead"]
    );
    assert!(characters
        .iter()
        .all(|character| character.location.map == "杭州城"));
    assert!(characters.iter().all(|character| {
        character.location.x.abs_diff(characters[0].location.x) <= 64
            && character.location.y.abs_diff(characters[0].location.y) <= 64
    }));
}
