use xlqy_core::{ShopKind, ShopSnap, WorldSnapshot};
use xlqy_wire::merge_world_snapshot;

#[test]
fn later_full_snapshot_keeps_the_open_typed_shop_catalogue() {
    // Arrange: a detached Assistant catalogue arrived after the admission
    // snapshot, while a later business-state snapshot does not own that field.
    let mut current = WorldSnapshot::default();
    current.char.name = "少侠".into();
    current.char.map = "杭州城".into();
    current.shop = Some(ShopSnap {
        shop_id: "normal/杭州城/菜店".into(),
        kind: ShopKind::Normal,
        ..Default::default()
    });
    let mut next = WorldSnapshot::default();
    next.char.name = "少侠".into();
    next.char.map = "杭州城".into();
    next.char.gold = 9_999;

    // Act.
    merge_world_snapshot(&mut current, next);

    // Assert: authoritative fields advance without erasing the independently
    // delivered ShopList projection.
    assert_eq!(current.char.gold, 9_999);
    assert_eq!(
        current.shop.as_ref().map(|shop| shop.shop_id.as_str()),
        Some("normal/杭州城/菜店")
    );
}

#[test]
fn explicit_shop_in_full_snapshot_replaces_the_previous_catalogue() {
    // Arrange.
    let mut current = WorldSnapshot {
        shop: Some(ShopSnap {
            shop_id: "normal/杭州城/菜店".into(),
            kind: ShopKind::Normal,
            ..Default::default()
        }),
        ..Default::default()
    };
    let next = WorldSnapshot {
        shop: Some(ShopSnap {
            shop_id: "cash/藏珍阁/符纸".into(),
            kind: ShopKind::Cash,
            ..Default::default()
        }),
        ..Default::default()
    };

    // Act.
    merge_world_snapshot(&mut current, next);

    // Assert.
    assert_eq!(
        current.shop.as_ref().map(|shop| shop.shop_id.as_str()),
        Some("cash/藏珍阁/符纸")
    );
}

fn world_of(name: &str) -> WorldSnapshot {
    let mut world = WorldSnapshot::default();
    world.char.name = name.into();
    world.char.map = "杭州城".into();
    world
}

#[test]
fn a_reconnect_baseline_makes_an_open_inlay_panel_ask_again() {
    // Arrange: 镶嵌 was sent just before the link dropped.
    use xlqy_core::equipment_inlay::{EquipmentInlayRequest, EquipmentInlayUiEvent};
    let mut current = Some(world_of("少侠"));
    let world = current.as_mut().unwrap();
    world.equipment_inlay.apply_ui(EquipmentInlayUiEvent::Open);
    world.equipment_inlay.receive(Default::default());
    world
        .equipment_inlay
        .apply_ui(EquipmentInlayUiEvent::Inlay(xlqy_core::equipment_progression::InlayStat::Life));

    // Act
    xlqy_wire::session_link::merge_baseline(&mut current, world_of("少侠"));

    // Assert
    let inlay = &mut current.as_mut().unwrap().equipment_inlay;
    assert!(inlay.open && !inlay.pending_action);
    assert_eq!(inlay.take_refresh(), Some(EquipmentInlayRequest::Preview));
}

#[test]
fn another_characters_baseline_closes_the_inlay_panel() {
    // Arrange
    use xlqy_core::equipment_inlay::EquipmentInlayUiEvent;
    let mut current = Some(world_of("少侠"));
    let world = current.as_mut().unwrap();
    world.equipment_inlay.apply_ui(EquipmentInlayUiEvent::Open);

    // Act
    xlqy_wire::session_link::merge_baseline(&mut current, world_of("小师妹"));

    // Assert
    assert!(!current.unwrap().equipment_inlay.open);
}
