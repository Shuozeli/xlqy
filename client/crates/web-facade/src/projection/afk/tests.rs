use super::*;
use xlqy_core::afk::{AfkCommission, AfkItemAmount, AfkOfflineReport, AfkRate, AfkStatus};

fn commission(accepted: bool, completed: bool) -> AfkCommission {
    AfkCommission {
        target: "野猪".into(),
        map: "杭州城郊".into(),
        required: 20,
        progress: 5,
        accepted,
        completed,
        ..AfkCommission::default()
    }
}

#[test]
fn nothing_received_is_not_loaded() {
    // Arrange
    let state = AfkState {
        status: None,
        pending: true,
    };

    // Act
    let view = project_afk(&state);

    // Assert
    assert!(!view.loaded);
    assert!(view.pending);
    assert!(!view.has_report);
}

#[test]
fn commissions_flatten_into_parallel_rows_with_states() {
    // Arrange
    let state = AfkState {
        status: Some(AfkStatus {
            commissions: vec![
                commission(false, false),
                commission(true, false),
                commission(true, true),
            ],
            ..AfkStatus::default()
        }),
        pending: false,
    };

    // Act
    let view = project_afk(&state);

    // Assert
    assert!(view.loaded);
    assert_eq!(view.commission_targets.len(), 3);
    assert_eq!(
        view.commission_states,
        [COMMISSION_OPEN, COMMISSION_ACCEPTED, COMMISSION_DONE]
    );
    assert_eq!(view.commission_required, [20, 20, 20]);
}

#[test]
fn rate_and_last_report_are_flattened_in_seconds() {
    // Arrange
    let state = AfkState {
        status: Some(AfkStatus {
            offline_enabled: true,
            offline_percent: 70,
            offline_rate: AfkRate {
                numen_per_hour: 30,
                gold_per_hour: 12_000,
                items: vec![AfkItemAmount {
                    name: "人参".into(),
                    amount: 2500,
                }],
                sample_days: 3,
            },
            last_report: Some(AfkOfflineReport {
                at_unix_ms: 1_790_000_000_500,
                offline_secs: 7200,
                settled_secs: 3600,
                numen: -5,
                gold: 8400,
                items: vec![AfkItemAmount {
                    name: "人参".into(),
                    amount: 4,
                }],
                ..AfkOfflineReport::default()
            }),
            ..AfkStatus::default()
        }),
        pending: false,
    };

    // Act
    let view = project_afk(&state);

    // Assert
    assert_eq!((view.numen_per_hour, view.gold_per_hour), (30, 12_000));
    assert_eq!(view.rate_item_milli, [2500]);
    assert!(view.has_report);
    assert_eq!(view.report_at_secs, 1_790_000_000);
    assert_eq!((view.report_numen, view.report_gold), (0, 8400));
    assert_eq!(view.report_item_counts, [4]);
    assert_eq!(view.offline_percent, 70);
}
