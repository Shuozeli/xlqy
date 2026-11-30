use super::*;
use crate::ui_trace::{UiComponentObservation, UiNodeKind, UiRenderNode, UiTraceCoverage};

fn node(rect: LogicalRect, placement: Option<UiPlacement>) -> UiRenderNode {
    UiRenderNode {
        id: "hud.quick-item.0".into(),
        parent_id: Some("hud.quick-items".into()),
        kind: UiNodeKind::Slot,
        rect: Some(rect),
        clip_rect: None,
        declared_z: None,
        computed_order: None,
        trace_metadata_present: true,
        visible: true,
        paint: Vec::new(),
        interaction: None,
        components: UiComponentObservation {
            resolved_hit_rect: Some(rect),
            placement,
            ..UiComponentObservation::default()
        },
    }
}

#[test]
fn source_layout_maps_placed_nodes_back_and_keeps_unplaced_ones() {
    // Arrange: a slot at (2, 538, 37, 37) drawn on the 70% bottom bar, which
    // maps layout p to p * 0.7 + (120, 180).
    let placement = UiPlacement::from_f32(0.7, 120.0, 180.0);
    let drawn = LogicalRect::from_f32(121.4, 556.6, 25.9, 25.9);
    let untouched = LogicalRect::from_f32(10.0, 20.0, 30.0, 30.0);
    let tree = UiRenderTree {
        logical_size: [800, 600],
        nodes: vec![node(drawn, Some(placement)), node(untouched, None)],
        coverage: UiTraceCoverage::default(),
    };

    // Act
    let layout = tree.source_layout();

    // Assert
    let expected = LogicalRect::from_f32(2.0, 538.0, 37.0, 37.0);
    assert_eq!(layout.nodes[0].rect, Some(expected));
    assert_eq!(layout.nodes[0].components.resolved_hit_rect, Some(expected));
    assert_eq!(layout.nodes[0].components.placement, None);
    assert_eq!(layout.nodes[1], tree.nodes[1]);
}

#[test]
fn an_unplaced_node_serializes_without_a_placement_key() {
    // Arrange
    let tree = node(LogicalRect::from_f32(0.0, 0.0, 1.0, 1.0), None);

    // Act
    let json = serde_json::to_string(&tree).expect("serialize");

    // Assert: the 100% trace is byte-for-byte what it was.
    assert!(!json.contains("placement"), "{json}");
}
