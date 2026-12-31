use super::*;
use std::time::Duration;

fn automatic_game_session() -> SessionState {
    let mut state = SessionState::automatic("player", "secret", "少侠");
    update_session(&mut state, SessionEvent::EnteredGame);
    state
}

fn connect_effect() -> SessionEffect {
    SessionEffect::Connect {
        account: "player".into(),
        password: "secret".into(),
        remember_account: true,
        resume_token: None,
    }
}

fn token(value: &str) -> ResumeToken {
    ResumeToken(value.into())
}

#[test]
fn automatic_session_remembers_its_startup_character() {
    // Arrange
    let character = "少侠";

    // Act
    let state = SessionState::automatic("player", "secret", character);

    // Assert
    assert_eq!(state.active_character.as_deref(), Some(character));
}

#[test]
fn stalled_automatic_game_session_schedules_a_reconnect() {
    // Arrange
    let mut state = automatic_game_session();

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert!(state.reconnecting());
    assert_eq!(state.status, "连接中断，正在重连…");
    assert_eq!(
        effects,
        vec![SessionEffect::ScheduleReconnect(Duration::from_millis(500))]
    );
}

#[test]
fn reconnect_due_connects_with_the_remembered_credentials() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Act
    let effects = update_session(&mut state, SessionEvent::ReconnectDue);

    // Assert
    assert_eq!(effects, vec![connect_effect()]);
}

#[test]
fn reconnect_due_after_the_player_left_does_nothing() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ConnectionInterrupted);
    update_session(&mut state, SessionEvent::BackToLogin);

    // Act
    let effects = update_session(&mut state, SessionEvent::ReconnectDue);

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::Login);
}

#[test]
fn failed_attempts_back_off_from_half_a_second_to_ten_seconds() {
    // Arrange
    let mut state = automatic_game_session();
    let mut delays = Vec::new();

    // Act
    for _ in 0..8 {
        for effect in update_session(&mut state, SessionEvent::ConnectionInterrupted) {
            if let SessionEffect::ScheduleReconnect(delay) = effect {
                delays.push(delay.as_millis());
            }
        }
        update_session(&mut state, SessionEvent::ReconnectDue);
    }

    // Assert
    assert_eq!(delays, [500, 1_000, 2_000, 4_000, 8_000, 10_000, 10_000, 10_000]);
}

#[test]
fn the_reconnect_never_gives_up_while_the_game_runs() {
    // Arrange: hours of failed attempts (a long server outage).
    let mut state = automatic_game_session();
    for _ in 0..1_000 {
        update_session(&mut state, SessionEvent::ConnectionInterrupted);
        update_session(&mut state, SessionEvent::ReconnectDue);
    }

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert!(state.reconnecting());
    assert_eq!(
        effects,
        vec![SessionEffect::ScheduleReconnect(RECONNECT_MAX_DELAY)]
    );
}

#[test]
fn the_backoff_is_capped_and_never_overflows() {
    // Arrange
    let attempts = [0u8, 1, 4, 5, 9, 200, u8::MAX];

    // Act
    let delays = attempts.map(reconnect_delay);

    // Assert
    assert_eq!(delays[0], RECONNECT_FIRST_DELAY);
    assert_eq!(delays[1], Duration::from_secs(1));
    assert_eq!(delays[2], Duration::from_secs(8));
    assert!(delays[3..].iter().all(|delay| *delay == RECONNECT_MAX_DELAY));
}

#[test]
fn an_issued_token_replaces_the_password() {
    // Arrange
    let mut state = automatic_game_session();

    // Act
    update_session(&mut state, SessionEvent::ResumeTokenIssued(token("t-1")));

    // Assert
    assert_eq!(state.resume_token, Some(token("t-1")));
    assert!(state.password.is_empty(), "the password is not kept in memory");
}

#[test]
fn the_reconnect_logs_in_with_the_token() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ResumeTokenIssued(token("t-1")));
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Act
    let effects = update_session(&mut state, SessionEvent::ReconnectDue);

    // Assert
    assert_eq!(
        effects,
        vec![SessionEffect::Connect {
            account: "player".into(),
            password: String::new(),
            remember_account: true,
            resume_token: Some(token("t-1")),
        }]
    );
}

#[test]
fn an_expired_token_ends_the_reconnect_on_the_login_screen() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ResumeTokenIssued(token("t-1")));
    update_session(&mut state, SessionEvent::ConnectionInterrupted);
    update_session(&mut state, SessionEvent::ReconnectDue);

    // Act
    let effects = update_session(
        &mut state,
        SessionEvent::LoginFailed("登录已失效，请重新登录".into()),
    );

    // Assert
    assert_eq!(
        effects,
        vec![SessionEffect::ForgetLogin { token: Some(token("t-1")), revoke: false }]
    );
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.status, "登录已失效，请重新登录");
    assert_eq!(state.resume_token, None);
    assert!(!state.reconnecting());
}

#[test]
fn a_kick_forgets_the_token() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ResumeTokenIssued(token("t-1")));

    // Act
    update_session(
        &mut state,
        SessionEvent::Kicked("您的帐号已在别处登录".into()),
    );

    // Assert
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.resume_token, None);
}

#[test]
fn the_token_never_appears_in_debug_output() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ResumeTokenIssued(token("secret-token")));

    // Act
    let dump = format!("{state:?}");

    // Assert
    assert!(!dump.contains("secret-token"));
}

#[test]
fn old_session_still_online_counts_as_one_more_failed_attempt() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ConnectionInterrupted);
    update_session(&mut state, SessionEvent::ReconnectDue);

    // Act
    let effects = update_session(
        &mut state,
        SessionEvent::LoginFailed("您要登录的帐号已经在线".into()),
    );

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert_eq!(state.reconnect_attempts, 2);
    assert_eq!(
        effects,
        vec![
            SessionEffect::Disconnect,
            SessionEffect::ScheduleReconnect(Duration::from_secs(1)),
        ]
    );
}

#[test]
fn character_still_online_during_a_reconnect_retries() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Act
    let effects = update_session(
        &mut state,
        SessionEvent::CharacterSelectFailed("角色已经在线".into()),
    );

    // Assert
    assert_eq!(effects.first(), Some(&SessionEffect::Disconnect));
    assert!(state.reconnecting());
}

#[test]
fn wrong_password_during_a_reconnect_ends_it_on_the_login_screen() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Act
    let effects = update_session(
        &mut state,
        SessionEvent::LoginFailed("password-invalid".into()),
    );

    // Assert
    assert!(effects.is_empty());
    assert_eq!(state.screen, SessionScreen::Login);
    assert_eq!(state.status, "你要登录的帐号密码有误");
    assert!(!state.reconnecting());
}

#[test]
fn reentering_the_game_announces_the_reconnect() {
    // Arrange
    let mut state = automatic_game_session();
    update_session(&mut state, SessionEvent::ConnectionInterrupted);
    update_session(&mut state, SessionEvent::ReconnectDue);

    // Act
    let effects = update_session(&mut state, SessionEvent::EnteredGame);

    // Assert
    assert_eq!(state.screen, SessionScreen::Game);
    assert!(!state.reconnecting());
    assert_eq!(
        effects,
        vec![SessionEffect::Announce("断线重连成功……".into())]
    );
}

#[test]
fn ordinary_game_entry_announces_nothing() {
    // Arrange
    let mut state = SessionState::automatic("player", "secret", "少侠");

    // Act
    let effects = update_session(&mut state, SessionEvent::EnteredGame);

    // Assert
    assert!(effects.is_empty());
    assert!(state.status.is_empty());
}

#[test]
fn a_reconnecting_session_stays_in_the_game_world() {
    // Arrange
    let mut state = automatic_game_session();

    // Act
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.screen, SessionScreen::Connecting);
    assert!(state.in_game_world());
}

#[test]
fn the_standby_shows_the_reconnect_message_only_while_reconnecting() {
    // Arrange
    let mut state = automatic_game_session();
    let before = state.reconnect_message().map(str::to_owned);

    // Act
    update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(before, None);
    assert_eq!(state.reconnect_message(), Some("连接中断，正在重连…"));
}

/// Plays `attempts` failed attempts and gives the waits before them.
fn waits(state: &mut SessionState, attempts: usize) -> Vec<u128> {
    let mut waits = Vec::new();
    for _ in 0..attempts {
        for effect in update_session(state, SessionEvent::ConnectionInterrupted) {
            if let SessionEffect::ScheduleReconnect(delay) = effect {
                waits.push(delay.as_millis());
            }
        }
        update_session(state, SessionEvent::ReconnectDue);
    }
    waits
}

fn restarting_session(account: &str) -> SessionState {
    let mut state = SessionState::automatic(account, "secret", "少侠");
    update_session(&mut state, SessionEvent::EnteredGame);
    update_session(&mut state, SessionEvent::ServerRestarting);
    state
}

#[test]
fn a_server_that_is_restarted_is_tried_again_quickly_and_then_as_usual() {
    // Arrange
    let mut state = restarting_session("player");

    // Act
    let quick = waits(&mut state, 40);
    let text = state.status.clone();
    let slow = waits(&mut state, 5);

    // Assert
    assert_eq!(text, "服务器更新中，正在重新连接…");
    assert!(quick.iter().all(|wait| (500..1_000).contains(wait)), "{quick:?}");
    assert_eq!(slow, [1_000, 2_000, 4_000, 8_000, 10_000]);
    assert_eq!(state.status, "连接中断，正在重连…");
}

#[test]
fn players_do_not_all_come_back_at_the_same_moment() {
    // Arrange
    let players: Vec<_> = (0..50).map(|number| format!("player-{number}")).collect();

    // Act
    let first = players.iter().map(|name| waits(&mut restarting_session(name), 1)[0]);
    let mut first: Vec<_> = first.collect();
    first.sort_unstable();
    first.dedup();

    // Assert
    assert!(first.len() > 35, "{first:?}");
    assert!(first[first.len() - 1] - first[0] > 300, "{first:?}");
}

#[test]
fn a_lost_link_after_the_update_is_a_lost_link_again() {
    // Arrange
    let mut state = restarting_session("player");
    update_session(&mut state, SessionEvent::ConnectionInterrupted);
    update_session(&mut state, SessionEvent::ReconnectDue);
    update_session(&mut state, SessionEvent::EnteredGame);

    // Act
    let effects = update_session(&mut state, SessionEvent::ConnectionInterrupted);

    // Assert
    assert_eq!(state.status, "连接中断，正在重连…");
    assert_eq!(effects, [SessionEffect::ScheduleReconnect(RECONNECT_FIRST_DELAY)]);
}
