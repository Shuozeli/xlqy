use crate::assistant::{AssistantPhase, AssistantServerStatus};
use xlqy_core::assistant::lifecycle::Notice;

fn event(run: u64, revision: u64, phase: u8) -> xlqy_wire::AssistantServerState {
    xlqy_wire::AssistantServerState {
        run_id: run,
        runtime_revision: revision,
        config_revision: 1,
        started_at_server_ms: None,
        phase,
        run_checkbox_checked: phase != 0 && phase != 12,
        reason: if phase == 0 { 1 } else { 0 },
        target_entity_id: "target".into(),
        current_skill_id: "skill".into(),
        config_version: 7,
        validated_config: None,
        statistics: None,
    }
}

fn idle() -> AssistantServerStatus {
    let mut status = AssistantServerStatus::default();
    assert!(status.apply_runtime(0, 0, 1, 0, false, 0, String::new(), String::new()));
    status
}

#[test]
fn control_receipt_does_not_preempt_the_confirmed_start_edge() {
    // Arrange: server emits Accepted first, then StateChanged with the new stamp.
    let mut status = idle();
    status.apply_control_receipt(42, 0, String::new());
    assert_eq!(
        (status.run_id, status.runtime_revision, status.phase),
        (0, 0, AssistantPhase::Idle)
    );
    // Act
    let notice = status.apply_change(event(7, 1, 1));
    // Assert
    assert_eq!(notice, Some(Notice::Started));
    assert_eq!(
        (status.run_id, status.runtime_revision, status.phase),
        (7, 1, AssistantPhase::Searching)
    );
}

#[test]
fn exchange_phase_is_running_without_a_run_check_notice() {
    // Arrange
    let mut status = idle();
    let mut exchange = event(9, 1, 12);
    exchange.reason = 0;

    // Act
    let notice = status.apply_change(exchange);

    // Assert
    assert_eq!(notice, None);
    assert_eq!(status.phase, AssistantPhase::Exchanging);
    assert!(!status.run_checkbox_checked);
    assert!(!status.can_stop());
    status.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        1,
        Default::default(),
    );
    assert!(status.can_start());
}

#[test]
fn normal_run_switches_to_exchange_and_completes_without_a_false_stop_notice() {
    // Arrange: an ordinary RunCheck start has already created run 9.
    let mut status = idle();
    assert_eq!(status.apply_change(event(9, 1, 1)), Some(Notice::Started));
    let mut exchange = event(9, 2, 12);
    exchange.run_checkbox_checked = true;
    let mut completion = event(9, 3, 0);
    completion.reason = 0;
    completion.run_checkbox_checked = true;

    // Act: Button5Click replaces emNormal with emSwapItem; exhaustion ends it.
    let switched = status.apply_change(exchange);
    let exchange_phase = status.phase;
    let completed = status.apply_change(completion);

    // Assert: source Run() did not stop or restart on either edge.
    assert_eq!(switched, None);
    assert_eq!(exchange_phase, AssistantPhase::Exchanging);
    assert_eq!(completed, None);
    assert_eq!(status.phase, AssistantPhase::Idle);
    assert_eq!(
        status.stop_reason,
        super::super::status::AssistantStopReason::None
    );
    assert_eq!(status.run_id, 9);
    assert!(status.run_checkbox_checked);
    assert!(status.can_stop());
}

#[test]
fn rejection_changes_only_request_feedback_not_lifecycle() {
    // Arrange
    let mut status = idle();
    // Act
    status.apply_control_receipt(42, 3, "stale-revision".into());
    // Assert
    assert_eq!(
        (status.run_id, status.runtime_revision, status.phase),
        (0, 0, AssistantPhase::Idle)
    );
    assert_eq!(status.control_error(), Some("stale-revision"));
}

#[test]
fn phase_updates_same_revision_stay_visible_without_duplicate_start() {
    // Arrange
    let mut status = idle();
    status.apply_change(event(7, 1, 1));
    // Act
    let notices: Vec<_> = [2, 4, 5, 6, 7, 8, 9, 10, 11]
        .into_iter()
        .map(|phase| status.apply_change(event(7, 1, phase)))
        .collect();
    // Assert
    assert!(notices.iter().all(Option::is_none));
    assert_eq!(status.phase, AssistantPhase::Escaping);
    assert_eq!(status.target_entity_id, "target");
}

#[test]
fn stop_is_announced_once_and_old_start_cannot_resurrect_it() {
    // Arrange
    let mut status = idle();
    status.apply_change(event(7, 1, 1));
    // Act
    let stopped = status.apply_change(event(7, 2, 0));
    let duplicate = status.apply_change(event(7, 2, 0));
    let stale = status.apply_change(event(7, 1, 1));
    // Assert
    assert_eq!(stopped, Some(Notice::Stopped));
    assert_eq!((duplicate, stale), (None, None));
    assert_eq!(status.phase, AssistantPhase::Idle);
    assert_eq!(status.runtime_revision, 2);
}

#[test]
fn invalid_phase_or_delta_before_snapshot_cannot_enable_controls() {
    for state in [event(7, 1, 1), event(7, 1, 255)] {
        // Arrange
        let mut status = AssistantServerStatus::default();
        // Act
        let notice = status.apply_change(state);
        // Assert
        assert_eq!(notice, None);
        assert!(!status.synchronized);
        assert!(!status.can_start());
        assert!(!status.can_stop());
    }
}

#[test]
fn stale_snapshot_does_not_replace_target_or_revision() {
    // Arrange
    let mut status = idle();
    status.apply_change(event(7, 3, 2));
    let before = status.clone();
    // Act
    let applied = status.apply_runtime(7, 2, 0, 0, false, 1, String::new(), String::new());
    // Assert
    assert!(!applied);
    assert_eq!(status, before);
}

#[test]
fn new_session_accepts_a_reset_server_clock_without_false_start() {
    // Arrange
    let mut status = idle();
    status.apply_change(event(7, 3, 2));
    crate::assistant_window::clear_session(&mut status);
    // Act
    let applied = status.apply_runtime(0, 0, 0, 0, false, 0, String::new(), String::new());
    // Assert
    assert!(applied);
    assert_eq!(status.phase, AssistantPhase::Idle);
    assert_eq!(status.run_id, 0);
}
