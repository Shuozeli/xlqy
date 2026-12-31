use super::fixture::Fixture;

#[test]
fn original_four_group_and_memo_rectangles_are_exact_and_no_old_filter_controls_remain() {
    // Arrange
    let fixture = Fixture::new();
    let origin = fixture.rect("assistant.page").min;
    // Act
    let nodes = &fixture.trace.nodes;
    // Assert: source DFM, not geometry copied from the renderer.
    for (kind, x, y, h) in [
        (0, 8.0, 8.0, 145.0),
        (4, 216.0, 8.0, 145.0),
        (2, 8.0, 157.0, 137.0),
        (3, 216.0, 157.0, 137.0),
    ] {
        let group = fixture.rect(&format!("assistant.filters.{kind}.group"));
        assert_eq!(group.min - origin, bevy_egui::egui::vec2(x, y));
        assert_eq!(group.size(), bevy_egui::egui::vec2(201.0, h));
        let memo = fixture.rect(&format!("assistant.filters.{kind}.memo"));
        // 自动打怪 has two rows of monster colours above its Memo.
        let grades = if kind == 4 { 38.0 } else { 0.0 };
        assert_eq!(memo.min - group.min, bevy_egui::egui::vec2(16.0, 40.0 + grades));
        assert_eq!(memo.size(), bevy_egui::egui::vec2(169.0, h - 56.0 - grades));
    }
    assert!(!nodes
        .iter()
        .any(|node| node.id.starts_with("assistant.filters.1.")
            || node.id.starts_with("assistant.filter.")
            || node.id.contains(".filter") && node.id.starts_with("assistant.activity.")));
}
