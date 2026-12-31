use super::*;
use crate::assistant::AssistantPhase;

fn synchronized(phase: AssistantPhase) -> AssistantServerStatus {
    let mut status = AssistantServerStatus::default();
    status.config_editor.apply_server(
        xlqy_core::assistant::CONFIG_SCHEMA_VERSION,
        3,
        Default::default(),
    );
    status.synchronized = true;
    status.run_id = 7;
    status.runtime_revision = 9;
    status.config_revision = 3;
    status.phase = phase;
    status.run_checkbox_checked = !matches!(
        phase,
        AssistantPhase::Idle | AssistantPhase::Exchanging | AssistantPhase::Unknown
    );
    status
}

#[test]
fn shortcut_uses_same_start_stop_path_as_checkbox_for_every_known_phase() {
    for wire in 0..=11 {
        // Arrange
        let status = synchronized(AssistantPhase::from_wire(wire));
        let before = status.clone();
        let explicit = if status.can_stop() {
            WindowCommand::Run(false)
        } else {
            WindowCommand::Run(true)
        };
        let expected = if wire == 0 {
            Some(AssistantUiAction::Start)
        } else if wire == 9 {
            None
        } else {
            Some(AssistantUiAction::Stop)
        };
        // Act
        let toggle = action(WindowCommand::ToggleRun, &status);
        // Assert
        assert_eq!(toggle, expected, "wire phase {wire}");
        assert_eq!(toggle, action(explicit, &status));
        assert_eq!(status, before);
    }
}

#[test]
fn unsynchronized_unknown_and_uninitialized_shortcuts_fail_closed() {
    let mut unsynchronized = synchronized(AssistantPhase::Searching);
    unsynchronized.synchronized = false;
    let mut missing_config = synchronized(AssistantPhase::Idle);
    missing_config.config_editor = Default::default();
    for status in [
        AssistantServerStatus::default(),
        unsynchronized,
        missing_config,
        synchronized(AssistantPhase::Unknown),
    ] {
        // Act
        let command = action(WindowCommand::ToggleRun, &status);
        // Assert
        assert_eq!(command, None);
    }
}

#[test]
fn explicit_commands_never_reverse_the_requested_direction() {
    for (phase, command) in [
        (AssistantPhase::Idle, WindowCommand::Run(false)),
        (AssistantPhase::Searching, WindowCommand::Run(true)),
        (AssistantPhase::Idle, WindowCommand::Apply),
    ] {
        // Arrange
        let status = synchronized(phase);
        // Act
        let selected = action(command, &status);
        // Assert
        assert_eq!(selected, None);
    }
}

#[test]
fn stop_remains_available_with_unsaved_conflicting_settings() {
    // Arrange
    let mut status = synchronized(AssistantPhase::PreparingCast);
    status.config_editor.dirty = true;
    status.config_editor.saving = true;
    status.config_editor.conflict = true;
    // Act
    let selected = action(WindowCommand::ToggleRun, &status);
    // Assert
    assert_eq!(selected, Some(AssistantUiAction::Stop));
    assert!(
        status.config_editor.dirty && status.config_editor.saving && status.config_editor.conflict
    );
}

#[test]
fn idle_origin_exchange_run_checkbox_starts_normal_mode() {
    // Arrange: Button5Click does not check the original RunCheck.
    let status = synchronized(AssistantPhase::Exchanging);

    // Act
    let checked = action(WindowCommand::Run(true), &status);
    let unchecked = action(WindowCommand::Run(false), &status);

    // Assert: the checked edge is Start-in-place, never Stop.
    assert_eq!(checked, Some(AssistantUiAction::Start));
    assert_eq!(unchecked, None);
}

#[test]
fn normal_origin_exchange_and_idle_completion_keep_checked_run_control() {
    for phase in [AssistantPhase::Exchanging, AssistantPhase::Idle] {
        // Arrange: Button5/6 leave an already-checked RunCheck untouched.
        let mut status = synchronized(phase);
        status.run_checkbox_checked = true;

        // Act / Assert: an unchecked edge remains a source Run() stop, even
        // after the exchange itself has already completed.
        assert_eq!(
            action(WindowCommand::Run(false), &status),
            Some(AssistantUiAction::Stop)
        );
        assert_eq!(action(WindowCommand::Run(true), &status), None);
    }
}

#[test]
fn shortcut_is_a_no_op_during_an_idle_origin_exchange() {
    // Arrange: Button5Click sets m_Running without checking RunCheck.
    let status = synchronized(AssistantPhase::Exchanging);

    // Act
    let selected = action(WindowCommand::ToggleRun, &status);

    // Assert: !IsRunning() is false, already equal to the checkbox.
    assert_eq!(selected, None);
}

#[test]
fn shortcut_is_a_no_op_after_a_normal_origin_exchange_completes() {
    // Arrange: OnSwapItem clears m_Running; RunCheck stays checked.
    let mut status = synchronized(AssistantPhase::Idle);
    status.run_checkbox_checked = true;

    // Act
    let selected = action(WindowCommand::ToggleRun, &status);

    // Assert: !IsRunning() is true, already equal to the checkbox.
    assert_eq!(selected, None);
}

#[test]
fn shortcut_stops_a_normal_origin_exchange() {
    // Arrange
    let mut status = synchronized(AssistantPhase::Exchanging);
    status.run_checkbox_checked = true;

    // Act
    let selected = action(WindowCommand::ToggleRun, &status);

    // Assert
    assert_eq!(selected, Some(AssistantUiAction::Stop));
}

#[test]
fn a_click_takes_a_start_under_way_back_and_leaves_a_stop_alone() {
    // Arrange: while the connection is away nothing is synchronized.
    let asked = |asked| AssistantServerStatus { asked, ..Default::default() };
    let commands = [
        WindowCommand::ToggleRun,
        WindowCommand::Run(false),
        WindowCommand::Run(true),
    ];

    // Act
    let starting = commands.map(|command| action(command, &asked(AssistantAsked::Start)));
    let stopping = commands.map(|command| action(command, &asked(AssistantAsked::Stop)));

    // Assert
    let stop = Some(AssistantUiAction::Stop);
    assert_eq!(starting, [stop.clone(), stop, None]);
    assert_eq!(stopping, [None, None, None]);
}
