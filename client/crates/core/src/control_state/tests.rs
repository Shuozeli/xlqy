use super::*;

fn clock(timers: ControlTimers, observed_at: f64, now: f64) -> ControlClock {
    let mut clock = ControlClock::default();
    clock.observe(timers, observed_at);
    clock.observe(timers, now);
    clock
}

fn rooted_for(seconds: i32) -> ControlTimers {
    ControlTimers {
        fixup_seconds: seconds,
        ..ControlTimers::default()
    }
}

#[test]
fn root_locks_movement_but_not_attacks() {
    // Arrange
    let timers = rooted_for(3);

    // Act
    let clock = clock(timers, 10.0, 10.5);

    // Assert
    assert!(clock.movement_locked());
    assert!(!clock.actions_locked());
}

#[test]
fn stun_locks_movement_and_attacks() {
    // Arrange
    let timers = ControlTimers {
        faint_seconds: 2,
        ..ControlTimers::default()
    };

    // Act
    let clock = clock(timers, 0.0, 1.0);

    // Assert
    assert!(clock.movement_locked());
    assert!(clock.actions_locked());
}

#[test]
fn root_releases_when_the_local_countdown_reaches_zero() {
    // Arrange
    let timers = rooted_for(3);

    // Act
    let clock = clock(timers, 10.0, 13.0);

    // Assert
    assert!(!clock.movement_locked());
    assert_eq!(clock.status_text(), None);
}

#[test]
fn zero_projection_releases_immediately() {
    // Arrange
    let mut clock = clock(rooted_for(3), 0.0, 0.5);

    // Act
    clock.observe(ControlTimers::default(), 0.6);

    // Assert
    assert!(!clock.movement_locked());
}

#[test]
fn repeated_projection_does_not_restart_the_countdown() {
    // Arrange
    let mut clock = ControlClock::default();
    clock.observe(rooted_for(2), 0.0);

    // Act
    clock.observe(rooted_for(2), 2.0);

    // Assert
    assert!(!clock.rooted());
}

#[test]
fn status_text_counts_frames_div_25_with_faint_first() {
    // Arrange
    let timers = ControlTimers {
        speed_seconds: 9,
        fixup_seconds: 5,
        faint_seconds: 3,
        ..ControlTimers::default()
    };

    // Act
    let fresh = clock(timers, 0.0, 0.0).status_text();
    let later = clock(timers, 0.0, 0.5).status_text();

    // Assert: 75 frames → 3; 63 frames → 2.
    assert_eq!(fresh.as_deref(), Some("眩晕 3秒"));
    assert_eq!(later.as_deref(), Some("眩晕 2秒"));
}

#[test]
fn root_label_hides_in_its_last_fifteen_frames_and_speed_follows() {
    // Arrange
    let timers = ControlTimers {
        speed_seconds: 4,
        fixup_seconds: 1,
        faint_seconds: 0,
        ..ControlTimers::default()
    };

    // Act: 25 - 10 = 15 frames of root left.
    let clock = clock(timers, 0.0, 0.4);

    // Assert
    assert!(clock.rooted());
    assert_eq!(clock.status_text().as_deref(), Some("变速 3秒"));
}

#[test]
fn root_label_shows_zero_seconds_like_the_source() {
    // Arrange: 50 - 30 = 20 frames left → "定身 0秒".
    let timers = rooted_for(2);

    // Act
    let text = clock(timers, 0.0, 1.2).status_text();

    // Assert
    assert_eq!(text.as_deref(), Some("定身 0秒"));
}

#[test]
fn jump_cooldown_counts_down_from_seventy_five_ticks() {
    // Arrange
    let mut clock = ControlClock::default();
    clock.start_jump_cooldown(10.0);

    // Act
    clock.observe(ControlTimers::default(), 10.5);

    // Assert: 75 - 12 ticks = 63 → `间隔 2秒`.
    assert_eq!(clock.jump_cooldown_ticks(), 63);
    assert_eq!(clock.status_text().as_deref(), Some("间隔 2秒"));
}

#[test]
fn jump_cooldown_ends_after_three_seconds() {
    // Arrange
    let mut clock = ControlClock::default();
    clock.start_jump_cooldown(10.0);

    // Act
    clock.observe(ControlTimers::default(), 13.0);

    // Assert
    assert_eq!(clock.jump_cooldown_ticks(), 0);
    assert_eq!(clock.status_text(), None);
}

#[test]
fn faint_text_outranks_the_jump_interval() {
    // Arrange
    let mut clock = ControlClock::default();
    clock.start_jump_cooldown(0.0);
    let timers = ControlTimers {
        faint_seconds: 2,
        ..ControlTimers::default()
    };

    // Act
    clock.observe(timers, 0.1);

    // Assert
    assert_eq!(clock.status_text().as_deref(), Some("眩晕 2秒"));
}

#[test]
fn stealth_alpha_matches_source_teammate_enemy_and_find_hide_rules() {
    let mut clock = ControlClock::default();
    clock.observe(
        ControlTimers {
            hide_seconds: 10,
            find_hide_seconds: 0,
            ..ControlTimers::default()
        },
        1.0,
    );
    assert!(clock.hidden());
    assert!(!clock.finding_hidden());
    assert_eq!(clock.local_stealth_alpha(), 16);

    let hidden_player = crate::world::Entity {
        id: "entity/player/刺客".into(),
        name: "刺客".into(),
        kind: "player".into(),
        hidden: true,
        ..Default::default()
    };
    let visible_player = crate::world::Entity {
        hidden: false,
        ..hidden_player.clone()
    };
    assert_eq!(entity_stealth_alpha(&visible_player, false, false), 0);
    // Non-teammate without EFFECT_FIND_HIDE: near-invisible (m_Alpha = 1).
    assert_eq!(entity_stealth_alpha(&hidden_player, false, false), 1);
    // Teammate without EFFECT_FIND_HIDE: half-transparent (m_Alpha = 16).
    assert_eq!(entity_stealth_alpha(&hidden_player, false, true), 16);
    // Viewer with EFFECT_FIND_HIDE: revealed (m_Alpha = 0).
    assert_eq!(entity_stealth_alpha(&hidden_player, true, false), 0);
    assert_eq!(entity_stealth_alpha(&hidden_player, true, true), 0);
}

fn immune_for(seconds: i32) -> ControlTimers {
    ControlTimers {
        immunity_seconds: seconds,
        ..ControlTimers::default()
    }
}

#[test]
fn immunity_locks_combat_actions_but_not_movement_or_sit() {
    // Arrange
    let timers = immune_for(3);

    // Act
    let clock = clock(timers, 0.0, 1.0);

    // Assert
    assert!(clock.immune());
    assert!(clock.combat_actions_locked());
    assert!(!clock.movement_locked());
    assert!(!clock.actions_locked());
}

#[test]
fn expired_immunity_releases_combat_actions() {
    // Arrange
    let timers = immune_for(3);

    // Act
    let clock = clock(timers, 0.0, 3.0);

    // Assert
    assert!(!clock.immune());
    assert!(!clock.combat_actions_locked());
}

#[test]
fn stun_also_locks_combat_actions() {
    // Arrange
    let timers = ControlTimers {
        faint_seconds: 2,
        ..ControlTimers::default()
    };

    // Act
    let clock = clock(timers, 0.0, 1.0);

    // Assert
    assert!(clock.combat_actions_locked());
}

#[test]
fn a_slow_and_a_speed_up_have_their_own_words() {
    // Arrange: what the server says; an older one says nothing.
    let says = [(-1, "减速 3秒"), (1, "加速 3秒"), (0, "变速 3秒")];
    for (speed_change, expected) in says {
        let timers = ControlTimers {
            speed_seconds: 3,
            speed_change,
            ..ControlTimers::default()
        };

        // Act
        let text = clock(timers, 0.0, 0.0).status_text();

        // Assert
        assert_eq!(text.as_deref(), Some(expected));
    }
}
