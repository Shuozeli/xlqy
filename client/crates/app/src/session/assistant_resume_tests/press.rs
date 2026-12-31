//! The player's own clicks on the run control, also around a lost link.

use super::*;

#[test]
fn a_stop_pressed_before_the_drop_is_not_undone_by_the_reconnect() {
    // Arrange: the click goes out, the link drops before the answer.
    let mut harness = Harness::in_game(true);
    harness.press(false);
    harness.follow();
    harness.drop_link();
    let shown_while_away = harness.resume.asked();
    harness.reconnect();

    // Act: the new session's assistant is stopped, as a fresh login's is.
    harness.status(status(false));
    harness.follow();

    // Assert
    assert_eq!(shown_while_away, AssistantAsked::Stop);
    assert_eq!((harness.starts, harness.stops), (0, 1));
    assert_eq!(harness.resume.asked(), AssistantAsked::Nothing);
}

#[test]
fn a_stop_pressed_during_the_reconnect_takes_the_resume_back() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    let shown_before = harness.resume.asked();

    // Act
    harness.press(false);
    harness.reconnect();
    harness.status(status(false));

    // Assert
    assert_eq!(shown_before, AssistantAsked::Start);
    assert_eq!((harness.starts, harness.stops), (0, 0));
    assert_eq!(harness.resume.asked(), AssistantAsked::Nothing);
}

#[test]
fn a_run_the_server_kept_is_stopped_once_more_after_the_reconnect() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.press(false);
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(true));
    harness.follow();
    let asked = harness.resume.asked();
    harness.status(status(false));

    // Assert
    assert_eq!((harness.starts, harness.stops), (0, 2));
    assert_eq!(asked, AssistantAsked::Stop);
    assert_eq!(harness.resume.asked(), AssistantAsked::Nothing);
}

#[test]
fn more_clicks_on_stop_send_nothing_more() {
    // Arrange
    let mut harness = Harness::in_game(true);

    // Act
    for start in [false, false, true, false] {
        harness.press(start);
    }

    // Assert
    assert_eq!((harness.starts, harness.stops), (0, 1));
    assert_eq!(harness.resume.asked(), AssistantAsked::Stop);
}

#[test]
fn starting_by_hand_after_a_stop_resumes_again_after_a_drop() {
    // Arrange: stopped by hand, then started by hand.
    let mut harness = Harness::in_game(true);
    harness.press(false);
    harness.status(status(false));
    harness.press(true);
    let asked = harness.resume.asked();
    harness.status(status(true));
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(asked, AssistantAsked::Start);
    assert_eq!((harness.starts, harness.stops), (2, 1));
}

#[test]
fn a_start_pressed_before_the_drop_is_not_sent_again() {
    // Arrange
    let mut harness = Harness::in_game(false);
    harness.press(true);
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.starts, 1);
    assert_eq!(harness.resume.asked(), AssistantAsked::Nothing);
}

#[test]
fn a_drop_before_the_answer_to_the_resumed_start_keeps_the_run() {
    // Arrange: resumed, but the link drops before the run shows.
    let mut harness = Harness::in_game(true);
    harness.drop_link();
    harness.reconnect();
    harness.status(status(false));
    harness.drop_link();
    harness.reconnect();

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(harness.starts, 2);
}

#[test]
fn a_stop_on_the_heels_of_a_start_waits_for_the_run_and_ends_it() {
    // Arrange: the start is on its way, the status still says stopped.
    let mut harness = Harness::in_game(false);
    harness.press(true);
    harness.press(false);
    harness.follow();
    let (early, asked) = (harness.stops, harness.resume.asked());

    // Act
    harness.status(status(true));
    harness.status(status(false));

    // Assert
    assert_eq!((early, asked), (0, AssistantAsked::Stop));
    assert_eq!((harness.starts, harness.stops), (1, 1));
    assert_eq!(harness.resume.asked(), AssistantAsked::Nothing);
}

#[test]
fn a_refused_order_gives_the_control_back() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.press(false);

    // Act
    harness.refuse();
    let asked = harness.resume.asked();
    harness.press(false);

    // Assert
    assert_eq!(asked, AssistantAsked::Nothing);
    assert_eq!(harness.stops, 2);
}

#[test]
fn a_logout_forgets_a_stop_without_an_answer() {
    // Arrange
    let mut harness = Harness::in_game(true);
    harness.press(false);

    // Act
    harness.step(SessionEvent::LogoutRequested(LogoutKind::ReturnToLogin));

    // Assert
    assert_eq!(harness.resume.asked(), AssistantAsked::Nothing);
}

#[test]
fn a_run_that_ended_at_once_leaves_no_start_under_way() {
    // Arrange: the run started and ended between two frames.
    let mut harness = Harness::in_game(false);
    harness.press(true);

    // Act
    harness.status(AssistantResumeView { revision: 2, ..status(false) });

    // Assert
    assert_eq!(harness.starts, 1);
    assert_eq!(harness.resume.asked(), AssistantAsked::Nothing);
}

#[test]
fn a_start_waits_for_the_settings_being_saved() {
    // Arrange
    let mut harness = Harness::in_game(false);
    harness.status(AssistantResumeView { saving: true, ..status(false) });
    harness.press(true);
    let while_saving = (harness.starts, harness.resume.asked());

    // Act
    harness.status(status(false));

    // Assert
    assert_eq!(while_saving, (0, AssistantAsked::Start));
    assert_eq!(harness.starts, 1);
}
