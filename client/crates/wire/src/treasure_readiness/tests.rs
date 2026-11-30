use super::super::{entity, entity_from_npc_view, p};
use flatbuffers::FlatBufferBuilder;

#[test]
fn login_snapshot_preserves_appended_source_chest_delay() {
    // Arrange
    let mut b = FlatBufferBuilder::new();
    let row = p::SnapEntity::create(
        &mut b,
        &p::SnapEntityArgs {
            resource_delay_seconds: 5,
            ..Default::default()
        },
    );
    b.finish(row, None);
    let row = flatbuffers::root::<p::SnapEntity>(b.finished_data()).unwrap();
    // Act
    let decoded = entity(row);
    // Assert
    assert_eq!(decoded.resource_delay_seconds, 5);
}

#[test]
fn live_visibility_uses_npc_speed_only_for_item_task_objects() {
    for (kind, interaction, expected) in [
        (p::EntityKind::TaskObject, p::EntityInteraction::Item, 5),
        (p::EntityKind::Enemy, p::EntityInteraction::Item, 0),
        (p::EntityKind::TaskObject, p::EntityInteraction::Dig, 0),
    ] {
        // Arrange
        let mut b = FlatBufferBuilder::new();
        let row = p::NpcView::create(
            &mut b,
            &p::NpcViewArgs {
                entity_kind: kind,
                interaction,
                speed: 5,
                ..Default::default()
            },
        );
        b.finish(row, None);
        let row = flatbuffers::root::<p::NpcView>(b.finished_data()).unwrap();
        // Act
        let decoded = entity_from_npc_view(row);
        // Assert
        assert_eq!(decoded.resource_delay_seconds, expected);
    }
}
