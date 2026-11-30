use super::SourceArchetype;

#[test]
fn source_values_round_trip_for_every_archetype() {
    for archetype in SourceArchetype::ALL {
        // Arrange
        let (gender, profession) = archetype.source_values();

        // Act
        let decoded = SourceArchetype::from_source_values(gender, profession);

        // Assert
        assert_eq!(decoded, Some(archetype));
    }
}

#[test]
fn unknown_source_values_have_no_archetype() {
    // Arrange / Act
    let decoded = [(2, 0), (0, 3)]
        .map(|(gender, profession)| SourceArchetype::from_source_values(gender, profession));

    // Assert
    assert_eq!(decoded, [None, None]);
}
