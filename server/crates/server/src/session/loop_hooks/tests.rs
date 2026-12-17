//! Structural guard: the WebSocket game loop (`ws::game_loop`, the only game
//! transport since the raw-TCP loop was retired, plus its engine-session
//! handlers in `ws/session_handler.rs` since 2026-12-02) must drive every
//! shared hook and must not bypass them by calling a hooked primitive
//! directly.
//!
//! Behavioural WebSocket coverage lives in `crate::ws::loop_hooks_ws_tests`.

const SESSION_SOURCE: &str = include_str!("../../session.rs");
const WS_SOURCE: &str = include_str!("../../ws.rs");
const SESSION_HANDLER_SOURCE: &str = include_str!("../../ws/session_handler.rs");

/// The body of a top-level `fn` from its signature to its closing `}` at
/// column 0.
fn top_level_fn<'a>(source: &'a str, signature: &str) -> &'a str {
    let start = source
        .find(signature)
        .unwrap_or_else(|| panic!("missing game loop `{signature}`"));
    let rest = &source[start..];
    let end = rest
        .find("\n}\n")
        .unwrap_or_else(|| panic!("unterminated game loop `{signature}`"));
    &rest[..end]
}

/// `ws::game_loop` and its session handlers, with all whitespace removed so
/// a call that rustfmt wraps across lines still matches.
fn game_loop() -> String {
    [
        top_level_fn(WS_SOURCE, "\nasync fn game_loop<"),
        SESSION_HANDLER_SOURCE,
    ]
    .concat()
    .chars()
    .filter(|ch| !ch.is_whitespace())
    .collect()
}

#[test]
fn game_loop_calls_every_shared_hook() {
    // Arrange
    let hooks = [
        "SessionLoopHooks::new(",
        "loop_hooks.before_event(",
        "loop_hooks.effect_tick_ran()",
        "loop_hooks.retire_on_disconnect(",
        "loop_hooks.consume_log_request(",
        "loop_hooks::forward_map_events(",
        "loop_hooks::write_entry_motion_plans(",
        "loop_hooks::task_snapshot(",
    ];

    // Act
    let body = game_loop();
    let missing: Vec<&str> = hooks
        .into_iter()
        .filter(|hook| !body.contains(hook))
        .collect();

    // Assert
    assert!(
        missing.is_empty(),
        "ws::game_loop skips hooks: {missing:#?}"
    );
}

#[test]
fn game_loop_does_not_call_a_hooked_primitive_directly() {
    // Arrange: these must only run through `loop_hooks`, so behaviour added
    // to one primitive cannot be skipped by the loop.
    let primitives = [
        "item_preparation::",
        "ItemPreparationWatch",
        "source_receipt_context::",
        "SpeedAnnouncement::",
        "speed_announcement.observe(",
        "npc_motion::",
        "apply_authoritative_event_to_player_with_stats(",
        "task_state::snapshot",
    ];

    // Act
    let body = game_loop();
    let direct: Vec<&str> = primitives
        .into_iter()
        .filter(|primitive| body.contains(primitive))
        .collect();

    // Assert
    assert!(
        direct.is_empty(),
        "ws::game_loop bypasses hooks: {direct:#?}"
    );
}

#[test]
fn no_second_game_loop_reappears_in_session() {
    // Arrange: the retired raw-TCP loop owned these entry points. A second
    // loop would silently diverge from `ws::game_loop` again (audit D1).
    let retired = [
        "\nasync fn run_inner(",
        "\npub async fn run(",
        "\nasync fn login_phase(",
    ];

    // Act
    let present: Vec<&str> = retired
        .into_iter()
        .filter(|signature| SESSION_SOURCE.contains(signature))
        .collect();

    // Assert
    assert!(
        present.is_empty(),
        "second game loop in session.rs: {present:#?}"
    );
}
