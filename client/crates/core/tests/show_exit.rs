//! In-game Esc (source `KmGame::ShowExit`, GameMain.cpp:2726-2758) and the
//! quick-key exit cancel (`UseQuickSkill`, GameMain.cpp:2279-2286).

use xlqy_core::pk_mode::PkUiEvent;
use xlqy_core::{reduce, ExitChoice, HudPopup, ServerAction, TradeIntent, UiEvent, UiModel, WindowId};

fn esc(model: &mut UiModel, standing: bool) -> Vec<ServerAction> {
    reduce(model, UiEvent::Pk(PkUiEvent::ShowExit { standing }))
}

#[test]
fn esc_with_nothing_open_opens_the_exit_panel() {
    // Arrange
    let mut model = UiModel::default();

    // Act
    esc(&mut model, true);

    // Assert
    assert_eq!(model.hud_popup, Some(HudPopup::Exit));
}

#[test]
fn esc_on_the_open_exit_panel_closes_it() {
    // Arrange
    let mut model = UiModel::default();
    esc(&mut model, true);

    // Act
    esc(&mut model, true);

    // Assert
    assert_eq!(model.hud_popup, None);
}

#[test]
fn esc_while_standing_clears_the_target_first() {
    // Arrange
    let mut model = UiModel::default();
    model.locked_target_id = Some("npc-1".into());

    // Act
    esc(&mut model, true);

    // Assert
    assert_eq!(model.locked_target_id, None);
    assert_eq!(model.hud_popup, None, "the exit panel waits for the next Esc");
}

#[test]
fn esc_while_moving_keeps_the_target_and_logs_the_source_line() {
    // Arrange
    let mut model = UiModel::default();
    model.locked_target_id = Some("npc-1".into());

    // Act
    esc(&mut model, false);

    // Assert
    assert_eq!(model.locked_target_id.as_deref(), Some("npc-1"));
    assert_eq!(
        model.chat_notice.as_deref(),
        Some("只有在站立状态下才能取消目标")
    );
    assert_eq!(model.hud_popup, None);
}

#[test]
fn esc_with_open_windows_closes_them_all_instead_of_opening_the_exit_panel() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Friend));
    reduce(&mut model, UiEvent::ToggleHudPopup(HudPopup::Help));

    // Act
    esc(&mut model, true);

    // Assert
    assert!(!model.is_open(WindowId::Inventory));
    assert!(!model.is_open(WindowId::Friend));
    assert_eq!(model.hud_popup, None);
}

#[test]
fn esc_closing_the_trade_window_cancels_the_trade() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Trade));

    // Act
    let actions = esc(&mut model, true);

    // Assert
    assert!(!model.is_open(WindowId::Trade));
    assert!(actions.contains(&ServerAction::Trade(TradeIntent::Cancel)));
}

fn counting_down() -> UiModel {
    let mut model = UiModel::default();
    model.pk.mode = 1;
    model.pk.map_pk_mode = 1;
    model.pk.char_level = 40;
    reduce(&mut model, UiEvent::ExitChoice(ExitChoice::Quit));
    assert!(model.pk.logout_countdown.is_some());
    model
}

#[test]
fn a_quick_item_key_cancels_the_exit_countdown() {
    // Arrange
    let mut model = counting_down();

    // Act
    reduce(&mut model, UiEvent::QuickItem(2));

    // Assert
    assert_eq!(model.pk.logout_countdown, None);
    assert_eq!(model.chat_notice.as_deref(), Some("你取消了退出游戏"));
}

#[test]
fn f10_cancels_the_exit_countdown() {
    // Arrange
    let mut model = counting_down();

    // Act
    reduce(&mut model, UiEvent::QuickSkill(9));

    // Assert
    assert_eq!(model.pk.logout_countdown, None);
}

#[test]
fn a_quick_skill_index_past_f10_does_not_cancel_the_countdown() {
    // Arrange: UseQuickSkill returns for i > 9 before CancelLogout.
    let mut model = counting_down();

    // Act
    reduce(&mut model, UiEvent::QuickSkill(10));

    // Assert
    assert!(model.pk.logout_countdown.is_some());
}

fn esc_with_world(
    model: &mut UiModel,
    world: &mut xlqy_core::WorldSnapshot,
) -> Vec<ServerAction> {
    xlqy_core::dispatch_with_world(model, UiEvent::Pk(PkUiEvent::ShowExit { standing: true }), world)
}

#[test]
fn esc_closes_the_open_recycle_window_instead_of_opening_the_exit_panel() {
    // Arrange: CloseAllWindow (GameMain.cpp:2393) hides every UI node,
    // including a service window opened from the bag.
    use xlqy_core::equipment_recycle::{EquipmentRecycleRequest, EquipmentRecycleUiEvent};
    let mut model = UiModel::default();
    let mut world = xlqy_core::WorldSnapshot::default();
    world.equipment_recycle.apply_ui(EquipmentRecycleUiEvent::Open);

    // Act
    let out = esc_with_world(&mut model, &mut world);

    // Assert
    assert!(!world.equipment_recycle.open);
    assert_eq!(model.hud_popup, None);
    assert!(out.contains(&ServerAction::EquipmentRecycle(EquipmentRecycleRequest::Close)));
}

#[test]
fn esc_closes_world_service_windows_together_with_ordinary_windows() {
    // Arrange
    let mut model = UiModel::default();
    reduce(&mut model, UiEvent::OpenWindow(WindowId::Inventory));
    let mut world = xlqy_core::WorldSnapshot::default();
    world.equipment_upgrade.open = true;
    world.equipment_inlay.open = true;

    // Act
    esc_with_world(&mut model, &mut world);

    // Assert
    assert!(!model.is_open(WindowId::Inventory));
    assert!(!world.equipment_upgrade.open);
    assert!(!world.equipment_inlay.open);
    assert_eq!(model.hud_popup, None);
}

#[test]
fn esc_with_only_hud_shown_still_opens_the_exit_panel_through_the_world_path() {
    // Arrange
    let mut model = UiModel::default();
    let mut world = xlqy_core::WorldSnapshot::default();

    // Act
    esc_with_world(&mut model, &mut world);

    // Assert
    assert_eq!(model.hud_popup, Some(HudPopup::Exit));
}
