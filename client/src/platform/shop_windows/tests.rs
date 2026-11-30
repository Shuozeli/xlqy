use super::{drain, receive};
use xlqy_core::{ShopKind, ShopSnap, UiEvent, WindowId};

#[test]
fn callback_queue_retains_typed_open_events_in_order_and_drains_once() {
    // Arrange
    assert!(drain().is_empty());
    receive(&ShopSnap {
        kind: ShopKind::Normal,
        ..Default::default()
    });
    receive(&ShopSnap {
        kind: ShopKind::Normal,
        npc_id: "npc/merchant".into(),
        ..Default::default()
    });
    // Act
    let events = drain();
    // Assert
    assert!(matches!(
        events.as_slice(),
        [
            UiEvent::OpenWindow(WindowId::Shop),
            UiEvent::OpenWindow(WindowId::Shop),
            UiEvent::OpenWindow(WindowId::Inventory)
        ]
    ));
    assert!(drain().is_empty());
}
