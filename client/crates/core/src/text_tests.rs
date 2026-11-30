use super::*;

#[test]
fn dialogue_harness_commands_are_typed_events() {
    let world = WorldSnapshot::default();
    assert!(matches!(
        parse_event("dialoguecontinue", &world),
        Some(UiEvent::DialogueContinue)
    ));
    assert!(matches!(
        parse_event("dialoguechoose:2", &world),
        Some(UiEvent::DialogueChoose(2))
    ));
    assert!(matches!(
        parse_event("dialogueclose", &world),
        Some(UiEvent::DialogueClose)
    ));
    assert!(matches!(
        parse_event("dialoguecancel", &world),
        Some(UiEvent::DialogueCancel)
    ));
    assert!(matches!(
        parse_event("dialoguesubmit:secret:value", &world),
        Some(UiEvent::DialogueSubmit(value)) if value == "secret:value"
    ));
}

#[test]
fn exit_popup_harness_command_is_the_typed_exit_choice() {
    // Arrange
    let world = WorldSnapshot::default();

    // Act
    let event = parse_event("exit:quit", &world);

    // Assert
    assert!(matches!(event, Some(UiEvent::ExitChoice(ExitChoice::Quit))));
}

#[test]
fn unknown_exit_popup_choice_is_rejected() {
    // Arrange
    let world = WorldSnapshot::default();

    // Act
    let event = parse_event("exit:logout", &world);

    // Assert
    assert!(event.is_none());
}

#[test]
fn assistant_tabs_use_the_same_typed_event_as_egui() {
    let world = WorldSnapshot::default();
    for (command, expected) in [
        ("assistanttab:basic", AssistantTab::Basic),
        ("assistanttab:skills", AssistantTab::Skills),
        ("assistanttab:items", AssistantTab::Items),
        ("assistanttab:protection", AssistantTab::Protection),
        ("assistanttab:chat", AssistantTab::Chat),
        ("assistanttab:tasks", AssistantTab::Tasks),
        ("assistanttab:filters", AssistantTab::Filters),
        ("assistanttab:statistics", AssistantTab::Statistics),
    ] {
        assert!(
            matches!(parse_event(command, &world), Some(UiEvent::AssistantTab(actual)) if actual == expected),
            "{command}"
        );
    }
    assert!(parse_event("assistanttab:unknown", &world).is_none());
}
