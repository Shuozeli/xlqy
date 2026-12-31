use super::*;
use xlqy_app::WaitStage;
use std::collections::hash_map::DefaultHasher;

/// A status whose settings arrived and whose assistant is idle.
fn idle() -> AssistantServerStatus {
    let mut status = AssistantServerStatus::default();
    status.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        1,
        Default::default(),
    );
    status.apply_runtime(0, 0, 1, 0, false, 0, String::new(), String::new());
    status
}

fn fingerprint(status: &AssistantServerStatus) -> u64 {
    let mut h = DefaultHasher::new();
    hash_run(status, &mut h);
    h.finish()
}

#[test]
fn the_button_is_off_with_a_reason_until_the_settings_arrive() {
    // Arrange
    let status = AssistantServerStatus::default();
    // Act
    let control = run_control(&status);
    // Assert
    assert!(!control.enabled);
    assert_eq!(control.reason, "尚未同步服务端配置");
}

#[test]
fn the_button_is_on_without_a_reason_when_idle() {
    // Arrange
    let status = idle();
    // Act
    let control = run_control(&status);
    // Assert
    assert_eq!(
        control,
        RunControl { enabled: true, reason: String::new(), stopped: "" }
    );
}

#[test]
fn a_stopping_assistant_can_neither_start_nor_stop() {
    // Arrange
    let mut status = idle();
    status.run_checkbox_checked = true;
    status.phase = AssistantPhase::Stopping;
    // Act
    let control = run_control(&status);
    // Assert
    assert!(!control.enabled);
    assert_eq!(control.reason, "正在停止");
}

#[test]
fn a_refused_start_and_the_last_stop_are_named() {
    // Arrange: killed while running, then 开始挂机 was refused.
    let mut status = idle();
    status.apply_runtime(7, 3, 1, 0, false, 3, String::new(), String::new());
    status.last_control_kind = 2;
    status.last_control_reason = "dead".into();
    // Act
    let control = run_control(&status);
    // Assert
    assert!(control.enabled);
    assert_eq!(control.stopped, "角色死亡");
    assert_eq!(control.reason, xlqy_core::action_feedback::rejection_message("dead"));
}

#[test]
fn a_changed_reason_changes_the_fingerprint() {
    // Arrange
    let before = idle();
    let mut after = idle();
    after.last_control_kind = 2;
    after.last_control_reason = "dead".into();
    // Act
    let (a, b) = (fingerprint(&before), fingerprint(&after));
    // Assert
    assert_ne!(a, b);
}

#[test]
fn the_averages_appear_once_a_second_has_run() {
    // Arrange
    let idle = statistics::Snapshot { experience: 50, ..Default::default() };
    let ran = statistics::Snapshot {
        experience: 50,
        numen: 2,
        running_ms: 1_800_000,
        ..Default::default()
    };
    // Act
    let (none, lines) = (hourly_lines(&idle), hourly_lines(&ran));
    // Assert
    assert!(none.is_empty());
    assert_eq!(lines, ["平均每小时获得经验：100", "平均每小时获得元神：4"]);
}

#[test]
fn only_bag_items_can_be_used_or_sold() {
    // Act
    let on: Vec<_> = ItemContainer::ALL.into_iter().filter(|c| can_activate(*c)).collect();
    // Assert
    assert_eq!(on, [ItemContainer::Bag]);
}

#[test]
fn an_item_row_names_all_nine_columns() {
    // Arrange
    let columns = std::array::from_fn(|i| i.to_string());
    // Act
    let shown = item_columns(&columns);
    // Assert
    let titles: Vec<_> = shown.as_array().unwrap().iter().map(|c| c[0].clone()).collect();
    assert_eq!(titles, ["名称", "类型", "数量", "等级", "价格", "品质", "五行", "耐久", "说明"]);
    assert_eq!(shown[8][1], "8");
}

#[test]
fn a_stop_is_sent_once_and_a_start_can_be_taken_back() {
    // Arrange: one status with an answer pending, one while reconnecting.
    let mut stopping = idle();
    stopping.asked = AssistantAsked::Stop;
    let starting = AssistantServerStatus { asked: AssistantAsked::Start, ..Default::default() };

    // Act
    let controls = [run_control(&stopping), run_control(&starting)];

    // Assert
    assert_eq!(controls.map(|control| control.enabled), [false, true]);
    assert_eq!([stopping.shown_running(), starting.shown_running()], [false, true]);
    assert_ne!(fingerprint(&stopping), fingerprint(&idle()));
}

#[test]
fn the_sheet_names_what_waits() {
    // Arrange: a save on its way and a stop that takes long.
    let note = |stage, doing, text| Some(WaitNote { stage, doing, text });
    let mut status = idle();
    status.notes.saving = note(WaitStage::Answering, "正在保存…", "正在保存…");
    status.notes.run = note(WaitStage::Slow, "正在停止…", "网络有点慢，还在等服务器…");

    // Act
    let shown = waits(&status.notes);

    // Assert
    let words = ["save", "veil", "run", "line", "stats"].map(|key| shown[key].as_str().unwrap());
    assert_eq!(
        words,
        ["正在保存…", "正在保存…", "正在停止…", "网络有点慢，还在等服务器…", ""]
    );
    assert_ne!(fingerprint(&status), fingerprint(&idle()));
}
