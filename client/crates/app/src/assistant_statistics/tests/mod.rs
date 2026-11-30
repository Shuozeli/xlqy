use super::*;
use xlqy_core::assistant::statistics::Action;

fn ready() -> Authority {
    Authority {
        synchronized: true,
        statistics_ready: true,
        run_id: 7,
        runtime_revision: 8,
        statistics_sequence: 9,
        pending: false,
    }
}

#[test]
fn controls_capture_runtime_and_clear_published_sequence_without_using_reward_counts() {
    // Arrange
    let authority = ready();
    // Act
    let refresh = request(Action::Refresh, 42, authority);
    let clear = request(Action::Clear, 43, authority);
    // Assert
    assert_eq!(
        refresh,
        Some(Command::Refresh {
            client_request_id: 42,
            run_id: 7,
            expected_runtime_revision: 8
        })
    );
    assert_eq!(
        clear,
        Some(Command::Clear {
            client_request_id: 43,
            run_id: 7,
            expected_runtime_revision: 8,
            expected_statistics_sequence: 9
        })
    );
}

#[test]
fn source_file_import_captures_authority_and_all_source_statistics() {
    // Arrange
    let statistics = xlqy_core::assistant::statistics::Snapshot {
        running_ms: 12_000,
        kills: 7,
        named_items: vec![xlqy_core::assistant::statistics::NamedCount {
            name: "并蒂莲".into(),
            amount: 3,
        }],
        ..Default::default()
    };

    // Act
    let command = import(statistics.clone(), 44, ready());

    // Assert
    assert_eq!(
        command,
        Some(Command::Import {
            client_request_id: 44,
            run_id: 7,
            expected_runtime_revision: 8,
            expected_statistics_sequence: 9,
            statistics,
        })
    );
}

#[test]
fn missing_authority_pending_request_and_zero_request_fail_closed() {
    for action in [Action::Refresh, Action::Clear] {
        for authority in [
            Authority {
                synchronized: false,
                ..ready()
            },
            Authority {
                statistics_ready: false,
                ..ready()
            },
            Authority {
                pending: true,
                ..ready()
            },
        ] {
            // Arrange / Act
            let command = request(action, 42, authority);
            // Assert
            assert_eq!(command, None);
        }
        assert_eq!(request(action, 0, ready()), None);
    }
}

#[test]
fn idle_zero_run_is_still_a_valid_statistics_control() {
    // Arrange
    let authority = Authority {
        run_id: 0,
        runtime_revision: 0,
        statistics_sequence: 0,
        ..ready()
    };
    // Act
    let command = request(Action::Clear, 1, authority);
    // Assert
    assert_eq!(
        command,
        Some(Command::Clear {
            client_request_id: 1,
            run_id: 0,
            expected_runtime_revision: 0,
            expected_statistics_sequence: 0
        })
    );
}
