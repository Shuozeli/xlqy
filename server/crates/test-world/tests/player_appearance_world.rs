use std::collections::BTreeSet;
use xlqy3_test_world::{parse, StaticReferenceCatalogue};

const WORLD: &str = include_str!("fixtures/player-appearance.world.json");

#[test]
fn player_appearance_world_keeps_actor_peer_and_late_joiner_in_source_aoi() {
    // Arrange
    let references = StaticReferenceCatalogue {
        maps: BTreeSet::from(["杭州城".to_string()]),
        ..Default::default()
    };

    // Act
    let world = parse(WORLD).expect("player appearance world parses");
    let report = world
        .resolve(&references)
        .expect("player appearance world resolves");

    // Assert
    assert_eq!(report.id, "world/player-appearance-source-parity");
    assert_eq!(report.accounts.len(), 3);
    assert_eq!(report.character_count, 3);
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
        ["ExprActor", "ExprPeer", "ExprLate"]
    );
    assert!(characters.iter().all(|character| {
        character.location.map == "杭州城"
            && character.location.x.abs_diff(characters[0].location.x) <= 128
            && character.location.y.abs_diff(characters[0].location.y) <= 64
    }));
}
