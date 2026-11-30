//! Semantic skill-slot commands parsed by the Bevy assistant window.
//! The slot capacity they enforce is the shared editor policy.

#[test]
fn source_slot_semantic_commands_accept_the_last_slot_and_reject_overflow() {
    use crate::assistant::ui::parse_semantic_command;
    for (group, index, valid) in [
        ("attack", 4, true),
        ("attack", 5, true),
        ("attack", 6, false),
        ("buff", 3, true),
        ("buff", 4, false),
    ] {
        for operation in [
            "toggle",
            "open",
            "clear",
            "interval-plus",
            "interval-minus",
            "quick:9",
        ] {
            // Arrange
            let command = format!("assistant-skill:{group}:{index}:{operation}");
            // Act
            let result = parse_semantic_command(&command);
            // Assert
            assert_eq!(result.is_some(), valid, "{command}");
        }
    }
}

#[test]
fn raw_legacy_skill_commands_and_invalid_keys_are_rejected() {
    // Arrange
    let commands = [
        "assistant-skill:attack:0:select:skill-id",
        "assistant-skill:attack:0:quick:10",
        "assistant-skill:attack:0:quick:255",
        "assistant-skill:attack:0:quick:-1",
    ];
    // Act
    let results = commands.map(crate::assistant::ui::parse_semantic_command);
    // Assert
    assert!(results.iter().all(Option::is_none));
}
