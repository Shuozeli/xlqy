use super::*;

#[test]
fn wire_phases_have_stable_labels_and_running_state() {
    // Arrange
    let phases = [0u8, 2, 12, 255];

    // Act
    let labels: Vec<_> = phases.iter().map(|phase| phase_label(*phase)).collect();
    let running: Vec<_> = phases
        .iter()
        .map(|phase| phase_is_running(*phase))
        .collect();

    // Assert
    assert_eq!(labels, ["已停止", "追击目标", "自动兑换", "未知状态"]);
    assert_eq!(running, [false, true, true, false]);
}

#[test]
fn stop_reasons_are_absent_for_none_and_named_otherwise() {
    // Arrange
    let reasons = [0u8, 2, 9, 200];

    // Act
    let labels: Vec<_> = reasons
        .iter()
        .map(|reason| stop_reason_label(*reason))
        .collect();

    // Assert
    assert_eq!(
        labels,
        [
            None,
            Some("已由手动操作接管"),
            Some("服务端已重启"),
            Some("未知停止原因")
        ]
    );
}
