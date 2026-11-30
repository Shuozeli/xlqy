use super::*;

fn state(run_id: u64, revision: u64, running: bool) -> Observation {
    Observation {
        run_id,
        revision,
        running,
    }
}

#[test]
fn snapshot_establishes_a_silent_baseline_even_when_already_running() {
    for running in [false, true] {
        // Arrange
        let next = state(7, 5, running);
        // Act
        let result = transition(None, next, Source::Snapshot);
        // Assert
        assert_eq!(result, Decision::Apply(None));
    }
}

#[test]
fn change_cannot_initialize_a_session_or_claim_a_zero_run() {
    // Arrange
    let idle = state(0, 0, false);
    // Act
    let missing = transition(None, state(7, 5, true), Source::Change);
    let invalid = transition(Some(idle), state(0, 1, true), Source::Snapshot);
    // Assert
    assert_eq!(missing, Decision::Ignore);
    assert_eq!(invalid, Decision::Ignore);
}

#[test]
fn confirmed_edges_use_original_notifications() {
    for (previous, next, notice, text) in [
        (
            state(0, 0, false),
            state(7, 1, true),
            Notice::Started,
            "仙侣助手已经启动了！",
        ),
        (
            state(7, 1, true),
            state(7, 2, false),
            Notice::Stopped,
            "仙侣助手已经停止了！",
        ),
        (
            state(7, 2, false),
            state(8, 3, true),
            Notice::Started,
            "仙侣助手已经启动了！",
        ),
    ] {
        // Arrange / Act
        let source = if notice == Notice::Stopped {
            Source::UserStop
        } else {
            Source::Change
        };
        let result = transition(Some(previous), next, source);
        // Assert
        assert_eq!(result, Decision::Apply(Some(notice)));
        assert_eq!(notice.text(), text);
    }
}

#[test]
fn duplicate_phase_updates_and_resyncs_do_not_announce_edges() {
    for (previous, next, source) in [
        (state(7, 1, true), state(7, 1, true), Source::Change),
        (state(7, 1, true), state(7, 2, true), Source::Change),
        (state(7, 2, false), state(7, 2, false), Source::Change),
        (state(7, 2, false), state(7, 2, false), Source::UserStop),
        (state(7, 1, true), state(7, 2, false), Source::Change),
        (state(7, 1, true), state(7, 2, false), Source::Snapshot),
        (state(7, 2, false), state(8, 3, true), Source::Snapshot),
    ] {
        // Arrange / Act
        let result = transition(Some(previous), next, source);
        // Assert
        assert_eq!(result, Decision::Apply(None));
    }
}

#[test]
fn exchange_button_enters_running_mode_without_the_run_check_start_notice() {
    // Arrange: source Button5Click sets m_Running and emSwapItem directly.
    let idle = state(0, 0, false);
    let exchange = state(9, 1, true);

    // Act
    let entered = transition(Some(idle), exchange, Source::ExchangeStart);
    let completed = transition(Some(exchange), state(9, 2, false), Source::Change);

    // Assert: neither Button5Click nor OnSwapItem calls Run()'s log branches.
    assert_eq!(entered, Decision::Apply(None));
    assert_eq!(completed, Decision::Apply(None));
}

#[test]
fn old_runs_revisions_and_conflicting_same_revision_edges_are_ignored() {
    for source in [Source::Change, Source::UserStop, Source::Snapshot] {
        for next in [
            state(6, 10, false),
            state(7, 2, false),
            state(7, 3, false),
            state(8, 3, true),
        ] {
            // Arrange
            let previous = state(7, 3, true);
            // Act
            let result = transition(Some(previous), next, source);
            // Assert
            assert_eq!(result, Decision::Ignore);
        }
    }
}

#[test]
fn system_log_is_bounded_and_preserves_interleaved_messages() {
    // Arrange
    let mut world = crate::WorldSnapshot::default();
    world.char.name = "Test".into();
    world.chat_log = vec![
        crate::ChatLine {
            channel: crate::chat_channel::SYSTEM,
            text: "existing".into(),
            ..Default::default()
        };
        1000
    ].into();
    // Act
    let changed = record(&mut world, Notice::Started);
    // Assert
    assert!(changed);
    assert_eq!(world.chat_log.len(), 1000);
    assert_eq!(world.chat_log[998].text, "existing");
    let line = &world.chat_log[999];
    assert_eq!(line.channel, 6);
    assert_eq!(line.text, "仙侣助手已经启动了！");
    assert!(line.from.is_empty());
}

#[test]
fn no_message_is_projected_into_an_uninitialized_world() {
    // Arrange
    let mut world = crate::WorldSnapshot::default();
    // Act
    let changed = record(&mut world, Notice::Stopped);
    // Assert
    assert!(!changed);
    assert!(world.chat_log.is_empty());
}
