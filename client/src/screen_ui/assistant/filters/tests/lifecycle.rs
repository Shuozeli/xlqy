use super::fixture::Fixture;
use bevy_egui::egui;
use xlqy_core::assistant::{
    filters::{Command, Edit, Kind},
    CONFIG_SCHEMA_VERSION,
};
use xlqy_wire::{AssistantActivityConfigState, AssistantConfigState, AssistantTargetFilterState};

#[test]
fn long_memo_scrolls_vertically_without_moving_other_groups_or_editing_data() {
    // Arrange
    let mut fixture = Fixture::new();
    fixture
        .server
        .config_editor
        .edit_filters(Command::Edit(Edit::Lines(
            Kind::Mine,
            (0..80)
                .map(|i| format!("Name{i}"))
                .collect::<Vec<_>>()
                .join("\n"),
        )));
    fixture.frame(vec![]);
    fixture.frame(vec![]);
    let viewport = fixture.rect("assistant.filters.3.memo");
    let before = fixture.rect("assistant.filters.3.lines");
    let other = fixture.rect("assistant.filters.0.lines");
    let data = fixture.server.config_editor.draft.clone();
    fixture.frame(vec![egui::Event::PointerMoved(viewport.center())]);
    // Act
    fixture.frame(vec![egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        phase: egui::TouchPhase::Move,
        delta: egui::vec2(0.0, -240.0),
        modifiers: Default::default(),
    }]);
    fixture.frame(vec![]);
    // Assert
    assert!(fixture.rect("assistant.filters.3.lines").top() < before.top());
    assert_eq!(fixture.rect("assistant.filters.3.memo"), viewport);
    assert_eq!(fixture.rect("assistant.filters.0.lines"), other);
    assert_eq!(fixture.server.config_editor.draft, data);
}

#[test]
fn legacy_page_requires_explicit_group_clicks_and_preserves_server_copy_until_save() {
    // Arrange
    let mut fixture = Fixture::new();
    let config = AssistantConfigState {
        activities: [1, 4]
            .map(|kind| AssistantActivityConfigState {
                kind,
                enabled: false,
                filter: AssistantTargetFilterState {
                    exclude_exact_names: vec!["旧规则".into()],
                    ..Default::default()
                },
            })
            .to_vec(),
        ..Default::default()
    };
    fixture
        .server
        .config_editor
        .apply_server(CONFIG_SCHEMA_VERSION, 32, config.clone());
    fixture.frame(vec![]);
    fixture.frame(vec![]);
    assert!(!fixture
        .trace
        .nodes
        .iter()
        .any(|n| n.id == "assistant.filters.0.lines"));
    // Act
    fixture.click("assistant.filters.legacy.4.discard");
    fixture.frame(vec![]);
    // Assert
    assert_eq!(fixture.server.config_editor.saved, config);
    assert_eq!(fixture.server.config_editor.filter_view().legacy.len(), 1);
    assert!(!fixture.server.config_editor.saved_filters_ready());
    assert!(!fixture.server.config_editor.draft.activities[0]
        .filter
        .exclude_exact_names
        .is_empty());
    fixture.server.config_editor.revert();
    assert_eq!(fixture.server.config_editor.draft, config);
}
