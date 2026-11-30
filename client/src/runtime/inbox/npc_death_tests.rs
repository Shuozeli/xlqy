use super::npc_death::death_life;

#[test]
fn npc_death_carries_the_life_before_the_killing_blow() {
    // Arrange
    let event = xlqy_wire::S2cKind::NpcDied {
        id: "entity/enemy/1".into(),
        life_before_death: 37,
    };

    // Act
    let life = death_life(&event);

    // Assert
    assert_eq!(life, Some(("entity/enemy/1", 37)));
}

#[test]
fn an_older_server_without_the_field_falls_back_to_derived_life() {
    // Arrange
    let event = xlqy_wire::S2cKind::NpcDied {
        id: "entity/enemy/1".into(),
        life_before_death: 0,
    };

    // Act
    let life = death_life(&event);

    // Assert
    assert_eq!(life, None);
}
