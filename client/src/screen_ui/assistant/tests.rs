use super::*;

#[test]
fn items_tab_has_source_item_columns_instead_of_activity_toggles() {
    // Arrange
    let context = egui::Context::default();
    let plane = SourcePlane::from_viewport(egui::Rect::from_min_size(
        egui::Pos2::ZERO,
        egui::vec2(800.0, 600.0),
    ));
    let mut model = xlqy_core::AssistantModel::default();
    model.runtime.selected_tab = xlqy_core::AssistantTab::Items;
    let data = xlqy_core::project_assistant(&model);
    let mut trace = UiRenderTree::default();
    // Act
    let _ = context.run_ui(Default::default(), |ui| {
        draw(
            ui.ctx(),
            plane,
            &Default::default(),
            &data,
            &mut Vec::new(),
            &mut Vec::new(),
            &mut trace,
        );
    });
    // Assert: Assistant.dfm ItemList has nine source columns.
    for index in 0..9 {
        assert!(
            trace
                .nodes
                .iter()
                .any(|node| node.id == format!("assistant.items.column.{index}")),
            "Missing source item column {index}"
        );
    }
    assert!(!trace
        .nodes
        .iter()
        .any(|node| node.id.starts_with("assistant.activity.")));
}
