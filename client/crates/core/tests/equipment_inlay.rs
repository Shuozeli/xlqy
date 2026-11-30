//! 宝石镶嵌 panel lifecycle (player report 2026-11-26: 「关不掉」). The panel
//! is opened by the 生活技能 window's 镶嵌 operation and must close by every
//! path, whatever the server answered before.

use xlqy_core::equipment_inlay::{
    view, EquipmentInlayReject, EquipmentInlayRequest, EquipmentInlayRowSnapshot,
    EquipmentInlaySnapshot, EquipmentInlayState, EquipmentInlayUiEvent,
};
use xlqy_core::equipment_progression::InlayStat;
use xlqy_core::{dispatch_with_world, reduce, ServerAction, UiEvent, UiModel, WindowId, WorldSnapshot};

fn snapshot(reject: EquipmentInlayReject, message: &str) -> EquipmentInlaySnapshot {
    EquipmentInlaySnapshot {
        reject,
        message: message.into(),
        item_name: "虎影刀".into(),
        item_class: 1,
        total_stacks: 1,
        rows: vec![EquipmentInlayRowSnapshot {
            stat: InlayStat::Life,
            tier: 1,
            gem: "生命宝石".into(),
            stacks: 1,
            total_bonus: 100,
            next_bonus: 100,
            next_cost: 2,
            gems_available: 19,
        }],
    }
}

/// 生活技能 open with the panel opened from its 镶嵌 operation.
fn opened_from_life_skill() -> (UiModel, WorldSnapshot) {
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::LifeSkill));
    let mut world = WorldSnapshot::default();
    dispatch_with_world(
        &mut model,
        UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Open),
        &mut world,
    );
    (model, world)
}

const CLOSE: ServerAction = ServerAction::EquipmentInlay(EquipmentInlayRequest::Close);

#[test]
fn closing_the_life_skill_window_closes_the_inlay_panel() {
    // Arrange
    let (mut model, mut world) = opened_from_life_skill();
    world.equipment_inlay.receive(snapshot(EquipmentInlayReject::None, ""));

    // Act
    let out = dispatch_with_world(&mut model, UiEvent::CloseWindow(WindowId::LifeSkill), &mut world);

    // Assert
    assert!(view(&world.equipment_inlay).is_none());
    assert!(out.contains(&CLOSE));
}

#[test]
fn toggling_the_life_skill_window_off_closes_the_inlay_panel() {
    // Arrange: the HUD 生活技能 button and its hotkey toggle the window.
    let (mut model, mut world) = opened_from_life_skill();

    // Act
    let out = dispatch_with_world(&mut model, UiEvent::ToggleWindow(WindowId::LifeSkill), &mut world);

    // Assert
    assert!(!world.equipment_inlay.open);
    assert!(out.contains(&CLOSE));
}

#[test]
fn the_inlay_panel_stays_open_while_the_life_skill_window_is_open() {
    // Arrange
    let (mut model, mut world) = opened_from_life_skill();

    // Act
    let out = dispatch_with_world(&mut model, UiEvent::OpenWindow(WindowId::Inventory), &mut world);

    // Assert
    assert!(world.equipment_inlay.open);
    assert!(!out.contains(&CLOSE));
}

#[test]
fn opening_the_panel_asks_the_server_for_a_preview() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::LifeSkill));
    let mut world = WorldSnapshot::default();

    // Act
    let out = dispatch_with_world(
        &mut model,
        UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Open),
        &mut world,
    );

    // Assert
    assert_eq!(out, vec![ServerAction::EquipmentInlay(EquipmentInlayRequest::Preview)]);
    assert!(world.equipment_inlay.open);
}

#[test]
fn the_panel_closes_after_a_successful_inlay() {
    // Arrange
    let (mut model, mut world) = opened_from_life_skill();
    world.equipment_inlay.receive(snapshot(EquipmentInlayReject::None, ""));
    let inlay = EquipmentInlayUiEvent::Inlay(InlayStat::Life);
    dispatch_with_world(&mut model, UiEvent::EquipmentInlay(inlay), &mut world);
    world
        .equipment_inlay
        .receive(snapshot(EquipmentInlayReject::None, "镶嵌成功！"));
    world.equipment_inlay.inventory_changed();

    // Act
    let out = dispatch_with_world(
        &mut model,
        UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Close),
        &mut world,
    );

    // Assert
    assert!(view(&world.equipment_inlay).is_none());
    assert_eq!(world.equipment_inlay.take_refresh(), None);
    assert_eq!(out, vec![CLOSE]);
}

#[test]
fn the_panel_closes_while_an_inlay_answer_is_still_pending() {
    // Arrange: 镶嵌 sent, no answer yet.
    let (mut model, mut world) = opened_from_life_skill();
    world.equipment_inlay.receive(snapshot(EquipmentInlayReject::None, ""));
    let inlay = EquipmentInlayUiEvent::Inlay(InlayStat::Life);
    dispatch_with_world(&mut model, UiEvent::EquipmentInlay(inlay), &mut world);

    // Act
    dispatch_with_world(
        &mut model,
        UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Close),
        &mut world,
    );

    // Assert: the late answer does not bring the panel back.
    assert!(!world
        .equipment_inlay
        .receive(snapshot(EquipmentInlayReject::None, "镶嵌成功！")));
    assert!(view(&world.equipment_inlay).is_none());
}

#[test]
fn the_panel_closes_after_a_gem_short_refusal() {
    // Arrange
    let (mut model, mut world) = opened_from_life_skill();
    world
        .equipment_inlay
        .receive(snapshot(EquipmentInlayReject::GemShort, "宝石不足"));

    // Act
    dispatch_with_world(
        &mut model,
        UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Close),
        &mut world,
    );

    // Assert
    assert!(view(&world.equipment_inlay).is_none());
}

#[test]
fn reopening_after_an_inlay_starts_without_the_old_result() {
    // Arrange
    let (mut model, mut world) = opened_from_life_skill();
    world
        .equipment_inlay
        .receive(snapshot(EquipmentInlayReject::None, "镶嵌成功！"));
    dispatch_with_world(
        &mut model,
        UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Close),
        &mut world,
    );

    // Act
    dispatch_with_world(
        &mut model,
        UiEvent::EquipmentInlay(EquipmentInlayUiEvent::Open),
        &mut world,
    );

    // Assert
    let panel = view(&world.equipment_inlay).expect("reopened panel");
    assert!(panel.message.is_empty());
    assert!(panel.rows.is_empty());
}

#[test]
fn a_reconnect_asks_again_instead_of_waiting_for_a_lost_answer() {
    // Arrange: 镶嵌 sent just before the link dropped.
    let mut state = EquipmentInlayState::default();
    state.apply_ui(EquipmentInlayUiEvent::Open);
    state.receive(snapshot(EquipmentInlayReject::None, ""));
    state.apply_ui(EquipmentInlayUiEvent::Inlay(InlayStat::Life));

    // Act
    state.resync();

    // Assert
    assert_eq!(state.take_refresh(), Some(EquipmentInlayRequest::Preview));
    assert!(view(&state).expect("open panel").rows[0].can_inlay);
}

#[test]
fn a_reconnect_leaves_a_closed_panel_closed() {
    // Arrange
    let mut state = EquipmentInlayState::default();

    // Act
    state.resync();

    // Assert
    assert_eq!(state.take_refresh(), None);
    assert!(view(&state).is_none());
}
