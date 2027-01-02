use super::probe::classify_reply;
use super::probe::probe_payload;
use super::*;

#[test]
fn probe_is_an_empty_token_resume_never_a_login() {
    // Arrange
    let version = xlqy_wire::LOGIN_VERSION;

    // Act
    let payload = probe_payload(version);

    // Assert: no account name or password can be on the wire.
    assert!(!payload.is_empty());
    let text = String::from_utf8_lossy(&payload);
    assert!(!text.contains("__xlqy_version_probe__"));
    assert!(!text.contains("__probe__"));
}

#[test]
fn server_version_refusals_read_as_outdated() {
    // Arrange: the server's own wording for an old client.
    let reason = "客户端版本已经过期，请更新客户端";

    // Act
    let outdated = is_outdated_reason(reason);

    // Assert
    assert!(outdated);
    assert!(!is_outdated_reason("登录已失效，请重新登录"));
    assert!(!is_outdated_reason(""));
}

/// Against a running server: `XLQY_PROBE_WS=ws://host:port/ws cargo test
/// --release -p xlqy-godot -- --ignored probe_against_a_live_server`.
#[test]
#[ignore = "needs a running game server (XLQY_PROBE_WS)"]
fn probe_against_a_live_server() {
    // Arrange
    let url = std::env::var("XLQY_PROBE_WS").expect("XLQY_PROBE_WS");

    // Act
    let current = probe_once(&url, xlqy_wire::LOGIN_VERSION);
    let old = probe_once(&url, 1);

    // Assert
    assert_eq!(current, ProbeOutcome::Ok);
    assert!(
        matches!(old, ProbeOutcome::Outdated(ref reason) if reason.contains("过期")),
        "{old:?}"
    );
}

#[test]
fn unframed_server_write_reads_as_an_outdated_protocol() {
    // Arrange
    let garbage = [0xFFu8; 3];

    // Act
    let outcome = classify_reply(&garbage);

    // Assert
    assert!(matches!(outcome, ProbeOutcome::Outdated(_)));
}

#[test]
fn recheck_unlocks_state_outdated_and_recovers_to_ok() {
    // Arrange: gate is stuck in STATE_OUTDATED (e.g. after transient maintenance).
    mark_outdated("客户端版本已经过期，请更新客户端");
    assert_eq!(current_state().0, STATE_OUTDATED);

    // Act: explicit user recheck resets to STATE_CHECKING and clears reason.
    let gen = reset_for_recheck();
    let (state, _, reason) = current_state();
    assert_eq!(state, STATE_CHECKING);
    assert!(reason.is_empty());

    // A stale probe generation from before recheck cannot clobber the state.
    apply_probe_outcome(gen - 1, ProbeOutcome::Outdated("stale".into()));
    assert_eq!(current_state().0, STATE_CHECKING);

    // The current probe succeeds and unlocks the login screen.
    apply_probe_outcome(gen, ProbeOutcome::Ok);

    // Assert
    assert_eq!(current_state().0, STATE_OK);
}
