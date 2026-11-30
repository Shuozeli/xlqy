use super::AssistantPhase;

#[test]
fn protection_wire_phases_are_running_and_have_distinct_source_labels() {
    for (wire, phase, label) in [
        (10, AssistantPhase::Meditating, "自动打坐"),
        (11, AssistantPhase::Escaping, "自动逃跑"),
    ] {
        // Arrange
        let value = wire;
        // Act
        let actual = AssistantPhase::from_wire(value);
        // Assert
        assert_eq!(actual, phase);
        assert!(actual.is_running());
        assert_eq!(actual.label(), label);
    }
}
