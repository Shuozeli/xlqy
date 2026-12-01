use super::*;
use xlqy_core::stage_clear::{StageCleared, FINALE_MS, STAGE_MS, TOWER, WIND_TERRACE};

#[test]
fn nothing_received_yet_projects_seq_zero() {
    // Arrange
    let state = CelebrationState::default();

    // Act
    let view = project_celebration(&state);

    // Assert
    assert_eq!(view, CelebrationView::default());
    assert_eq!((view.seq, view.duration_ms), (0, 0));
}

#[test]
fn a_stage_clear_projects_its_fields_and_the_stage_length() {
    // Arrange
    let mut state = CelebrationState::default();
    state.record(StageCleared {
        activity: WIND_TERRACE,
        stage: 2,
        stages: 4,
        finished: false,
        title: "通过第2个检查点（2/4）".into(),
    });

    // Act
    let view = project_celebration(&state);

    // Assert
    assert_eq!(
        view,
        CelebrationView {
            seq: 1,
            activity: WIND_TERRACE,
            stage: 2,
            stages: 4,
            finished: false,
            title: "通过第2个检查点（2/4）".into(),
            duration_ms: STAGE_MS,
        }
    );
}

#[test]
fn a_finished_run_projects_the_finale_length() {
    // Arrange
    let mut state = CelebrationState::default();
    state.record(StageCleared {
        activity: TOWER,
        stage: 30,
        stages: 0,
        finished: true,
        title: "通天塔通关！".into(),
    });

    // Act
    let view = project_celebration(&state);

    // Assert
    assert!(view.finished);
    assert_eq!(view.duration_ms, FINALE_MS);
}

#[test]
fn a_wrapped_counter_skips_zero() {
    // Arrange
    let mut state = CelebrationState {
        last: None,
        seq: u32::MAX,
    };

    // Act
    state.record(StageCleared::default());

    // Assert
    assert_eq!(state.seq(), 1);
}
