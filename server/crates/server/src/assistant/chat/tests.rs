use super::{valid_config, State};
use xlqy3_shared::{assistant_chat::Config, models::AssistantProfile};

fn config(lines: &[&str]) -> Config {
    Config {
        interval_seconds: 10,
        lines: lines.iter().map(|s| (*s).into()).collect(),
        ..Default::default()
    }
}
fn period(state: &mut State, config: &Config) -> Option<(u8, String)> {
    (0..11).filter_map(|_| state.advance(config)).last()
}

#[test]
fn source_post_increment_waits_eleven_callbacks_at_minimum_ten() {
    // Arrange
    let mut state = State::default();
    let config = config(&["你好"]);
    // Act
    let outputs: Vec<_> = (0..11).map(|_| state.advance(&config)).collect();
    // Assert
    assert!(outputs[..10].iter().all(Option::is_none));
    assert_eq!(outputs[10], Some((0, "你好".into())));
}

#[test]
fn disabled_period_freezes_instead_of_resetting_or_advancing() {
    // Arrange
    let mut state = State::default();
    let mut config = config(&["你好"]);
    for _ in 0..10 {
        state.advance(&config);
    }
    config.enabled = false;
    // Act
    let disabled: Vec<_> = (0..30).map(|_| state.advance(&config)).collect();
    config.enabled = true;
    let enabled = state.advance(&config);
    // Assert
    assert!(disabled.iter().all(Option::is_none));
    assert_eq!(enabled, Some((0, "你好".into())));
}

#[test]
fn blank_and_single_ascii_lines_consume_their_full_period_without_collapsing() {
    // Arrange
    let mut state = State::default();
    let config = config(&["甲", "", "x", "乙"]);
    // Act
    let messages: Vec<_> = (0..5).map(|_| period(&mut state, &config)).collect();
    // Assert
    assert_eq!(
        messages,
        [
            Some((0, "甲".into())),
            None,
            None,
            Some((0, "乙".into())),
            Some((0, "甲".into()))
        ]
    );
}

#[test]
fn shortened_memo_keeps_cursor_then_consumes_missing_line_before_wrapping() {
    // Arrange
    let mut state = State::default();
    let mut config = config(&["第一", "第二", "第三"]);
    period(&mut state, &config);
    period(&mut state, &config);
    config.lines = vec!["新行".into()];
    // Act
    let messages = [period(&mut state, &config), period(&mut state, &config)];
    // Assert
    assert_eq!(messages, [None, Some((0, "新行".into()))]);
}

#[test]
fn byte_limit_preserves_gbk_glyph_instead_of_emitting_a_partial_character() {
    // Arrange
    let mut state = State::default();
    let config = config(&[&"甲".repeat(40)]);
    // Act
    let (_, message) = period(&mut state, &config).unwrap();
    // Assert
    assert_eq!(message, "甲".repeat(39));
    assert_eq!(encoding_rs::GBK.encode(&message).0.len(), 78);
}

#[test]
fn unsupported_private_channel_and_unrepresentable_or_multiline_text_fail_validation() {
    // Arrange
    let invalid = [
        Config {
            channel: xlqy3_shared::chat_channel::PRIVATE,
            ..config(&["测试"])
        },
        config(&["甲\n乙"]),
        config(&["😀"]),
        config(&["a\0b"]),
    ];
    // Act
    let results: Vec<_> = invalid.iter().map(valid_config).collect();
    // Assert
    assert_eq!(results, vec![false; 4]);
}

#[test]
fn runtime_idle_and_dead_do_not_disable_chat_or_consume_the_normal_loop_ticket() {
    // Arrange
    let mut runtime = crate::assistant::Runtime::default();
    let actor = crate::assistant::medicine::Observation {
        dead: true,
        ..Default::default()
    };
    let config = config(&["仍可聊天"]);
    let mut emitted = vec![];
    // Act: same admission used by production, with duplicate 100ms observations.
    for now in (0..=11_000).step_by(100) {
        if runtime
            .medicine_tick(now, &Default::default(), &actor, &Default::default())
            .is_some()
        {
            if let Some(line) = runtime.chat_callback(&config) {
                emitted.push(line);
            }
            assert!(runtime.take_main_loop_callback(now).is_some());
        }
    }
    // Assert
    assert_eq!(emitted, [(0, "仍可聊天".into())]);
    assert_eq!(runtime.phase, crate::assistant::Phase::Idle);
}

#[test]
fn v5_profiles_migrate_without_inventing_messages() {
    // Arrange
    let mut profile = AssistantProfile {
        schema_version: 5,
        ..Default::default()
    };
    // Act
    let changed = crate::assistant::migrate_profile(&mut profile).unwrap();
    // Assert
    assert!(changed);
    assert_eq!(
        profile.schema_version,
        xlqy3_shared::models::ASSISTANT_CONFIG_SCHEMA_VERSION
    );
    assert!(profile.config.chat.lines.is_empty());
}

#[test]
fn legacy_profile_cannot_smuggle_chat_fields_without_declaring_v6() {
    // Arrange
    let mut profile = AssistantProfile {
        schema_version: 5,
        ..Default::default()
    };
    profile.config.chat = config(&["未声明的新字段"]);
    let before = profile.clone();
    // Act
    let result = crate::assistant::migrate_profile(&mut profile);
    // Assert
    assert!(result.is_err());
    assert_eq!(profile, before);
}

#[test]
fn current_profile_rejects_invalid_chat_before_runtime_can_use_it() {
    // Arrange
    let mut profile = AssistantProfile::default();
    profile.config.chat.channel = 5;
    let before = profile.clone();
    // Act
    let result = crate::assistant::migrate_profile(&mut profile);
    // Assert
    assert!(result.is_err());
    assert_eq!(profile, before);
}
