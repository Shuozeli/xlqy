use super::*;

#[test]
fn unchanged_mode_sends_nothing() {
    // Arrange
    let mut timer = None;

    // Act
    let check = check_switch(DUEL, DUEL, 40, 0, &mut timer);

    // Assert
    assert_eq!((check, timer), (SwitchCheck::Unchanged, None));
}

#[test]
fn a_second_switch_within_three_minutes_is_refused() {
    // Arrange
    let mut timer = None;
    assert_eq!(
        check_switch(PEACE, DUEL, 40, 1_000, &mut timer),
        SwitchCheck::Send
    );

    // Act
    let early = check_switch(DUEL, PEACE, 40, 180_999, &mut timer);
    let later = check_switch(DUEL, PEACE, 40, 181_000, &mut timer);

    // Assert
    assert_eq!(early, SwitchCheck::Refused("切换一次PK模式最少间隔3分钟"));
    assert_eq!(later, SwitchCheck::Send);
}

#[test]
fn feud_below_feud_floor_is_refused_after_restarting_the_timer() {
    // Arrange
    let mut timer = None;

    // Act
    let check = check_switch(PEACE, FEUD, 79, 5_000, &mut timer);

    // Assert
    assert_eq!(check, SwitchCheck::Refused("三飞80级以上才可开启仇杀模式"));
    assert_eq!(timer, Some(5_000));
}

#[test]
fn third_ascension_level_80_and_fourth_ascension_meet_feud_floor() {
    use crate::world::AscensionClass::{First, Fourth, Mortal, Second, Third};
    assert!(!meets_feud_level(100, Mortal));
    assert!(!meets_feud_level(100, First));
    assert!(!meets_feud_level(100, Second));
    assert!(!meets_feud_level(79, Third));
    assert!(meets_feud_level(80, Third));
    assert!(meets_feud_level(1, Fourth));
}

#[test]
fn countdown_needs_a_pk_mode_outside_town() {
    // Arrange
    let cases = [(DUEL, 1), (FEUD, 2), (DUEL, 0), (PEACE, 1)];

    // Act
    let needed: Vec<bool> = cases
        .iter()
        .map(|(pk, map)| logout_needs_countdown(*pk, *map))
        .collect();

    // Assert
    assert_eq!(needed, [true, true, false, false]);
}

#[test]
fn countdown_prints_six_to_one_then_leaves() {
    // Arrange
    let mut countdown = LogoutCountdown::start(LogoutKind::Quit, 0);
    let mut lines = Vec::new();

    // Act
    let mut now = 0;
    let leave = loop {
        match countdown.poll(now, DUEL, 1) {
            LogoutStep::Line(line) => lines.push(line),
            LogoutStep::Leave(kind) => break kind,
            LogoutStep::Wait => {}
        }
        now += 250;
    };

    // Assert
    assert_eq!(leave, LogoutKind::Quit);
    assert_eq!(lines.first().map(String::as_str), Some("6秒后退出游戏……"));
    assert_eq!(lines.last().map(String::as_str), Some("1秒后退出游戏……"));
    assert_eq!(lines.len(), 6);
    assert_eq!(now, 6_000);
}

#[test]
fn switching_to_peace_mid_countdown_leaves_at_the_next_pass() {
    // Arrange
    let mut countdown = LogoutCountdown::start(LogoutKind::ReturnToLogin, 0);
    assert!(matches!(countdown.poll(0, FEUD, 1), LogoutStep::Line(_)));

    // Act
    let step = countdown.poll(1_000, PEACE, 1);

    // Assert
    assert_eq!(step, LogoutStep::Leave(LogoutKind::ReturnToLogin));
}

#[test]
fn honor_tiers_follow_the_308_name_colours() {
    // Arrange
    let values = [0, 1, 30, 90];

    // Act
    let tiers: Vec<&str> = values.iter().map(|value| honor_tier(*value)).collect();

    // Assert
    assert_eq!(tiers, ["白名", "浅红名", "红名", "深红名"]);
}
