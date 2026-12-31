//! HUD PK menu checks and the PK-mode exit countdown (source GameClient
//! `KmGame::SetPkMode` / `BeginLogout` / `CancelLogout`).

use xlqy_core::pk_mode::PkUiEvent;
use xlqy_core::{reduce, ExitChoice, ServerAction, UiEvent, UiModel};

fn duelling_in_the_field() -> UiModel {
    let mut model = UiModel::default();
    model.pk.mode = 1;
    model.pk.map_pk_mode = 1;
    model.pk.char_level = 40;
    model
}

#[test]
fn a_second_pk_switch_within_three_minutes_shows_the_source_notice() {
    // Arrange
    let mut model = UiModel::default();
    model.pk.char_level = 40;
    model.clock_ms = 1_000;
    assert_eq!(
        reduce(&mut model, UiEvent::Pk(PkUiEvent::Select(1))),
        vec![ServerAction::SetPkMode(1)]
    );
    model.pk.mode = 1;
    model.clock_ms = 60_000;

    // Act
    let actions = reduce(&mut model, UiEvent::Pk(PkUiEvent::Select(0)));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(
        model.chat_notice.as_deref(),
        Some("切换一次PK模式最少间隔3分钟")
    );
}

#[test]
fn feud_below_third_ascension_lv80_is_refused_locally() {
    // Arrange
    let mut model = UiModel::default();
    model.pk.char_level = 79;
    model.pk.asc_class = xlqy_core::AscensionClass::Third;

    // Act
    let actions = reduce(&mut model, UiEvent::Pk(PkUiEvent::Select(2)));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(
        model.chat_notice.as_deref(),
        Some("三飞80级以上才可开启仇杀模式")
    );
}

#[test]
fn feud_confirmation_modal_opens_for_eligible_player_and_lock_blocks_leaving() {
    let mut model = UiModel::default();
    model.pk.char_level = 80;
    model.pk.asc_class = xlqy_core::AscensionClass::Third;

    // Selecting 仇杀 opens confirmation modal instead of immediately sending.
    let actions = reduce(&mut model, UiEvent::Pk(PkUiEvent::Select(2)));
    assert!(actions.is_empty());
    assert!(matches!(
        model.modal,
        Some(xlqy_core::Modal::Confirm {
            on_ok: ServerAction::SetPkMode(2),
            ..
        })
    ));
    assert_eq!(
        reduce(&mut model, UiEvent::ModalConfirm),
        vec![ServerAction::SetPkMode(2)]
    );

    // While 24h online lock is active, switching back to Peace is refused locally.
    model.pk.mode = 2;
    model.pk.feud_lock_remaining_ms = 3_600_000;
    let blocked = reduce(&mut model, UiEvent::Pk(PkUiEvent::Select(0)));
    assert!(blocked.is_empty());
    assert!(model
        .chat_notice
        .as_deref()
        .is_some_and(|s| s.contains("仇杀模式锁定中")));
}

#[test]
fn choosing_the_current_mode_sends_nothing() {
    // Arrange
    let mut model = duelling_in_the_field();

    // Act
    let actions = reduce(&mut model, UiEvent::Pk(PkUiEvent::Select(1)));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(model.chat_notice, None);
}

#[test]
fn quitting_in_a_pk_mode_outside_town_counts_down_six_seconds() {
    // Arrange
    let mut model = duelling_in_the_field();

    // Act
    let first = reduce(&mut model, UiEvent::ExitChoice(ExitChoice::Quit));
    let first_notice = model.chat_notice.clone();
    let mut left = Vec::new();
    let mut lines = vec![first_notice.clone().unwrap_or_default()];
    for second in 1..=6 {
        model.clock_ms = second * 1_000;
        left = reduce(&mut model, UiEvent::Pk(PkUiEvent::LogoutTick));
        if left.is_empty() {
            lines.push(model.chat_notice.clone().unwrap_or_default());
        }
    }

    // Assert
    assert!(first.is_empty());
    assert_eq!(first_notice.as_deref(), Some("6秒后退出游戏……"));
    assert_eq!(lines.last().map(String::as_str), Some("1秒后退出游戏……"));
    assert_eq!(left, vec![ServerAction::Quit]);
    assert_eq!(model.pk.logout_countdown, None);
}

#[test]
fn quitting_in_town_leaves_at_once() {
    // Arrange
    let mut model = duelling_in_the_field();
    model.pk.map_pk_mode = 0;

    // Act
    let actions = reduce(&mut model, UiEvent::ExitChoice(ExitChoice::Quit));

    // Assert
    assert_eq!(actions, vec![ServerAction::Quit]);
}

#[test]
fn returning_to_login_leaves_at_once_in_town_and_counts_down_in_pk_field() {
    // Arrange (town)
    let mut town = duelling_in_the_field();
    town.pk.map_pk_mode = 0;

    // Act & Assert (town)
    assert_eq!(
        reduce(&mut town, UiEvent::ExitChoice(ExitChoice::ReturnToLogin)),
        vec![ServerAction::ReturnToLogin]
    );

    // Arrange (PK field)
    let mut field = duelling_in_the_field();

    // Act (PK field)
    let first = reduce(&mut field, UiEvent::ExitChoice(ExitChoice::ReturnToLogin));
    let mut left = Vec::new();
    for second in 1..=6 {
        field.clock_ms = second * 1_000;
        left = reduce(&mut field, UiEvent::Pk(PkUiEvent::LogoutTick));
    }

    // Assert (PK field)
    assert!(first.is_empty());
    assert_eq!(left, vec![ServerAction::ReturnToLogin]);
    assert_eq!(field.pk.logout_countdown, None);
}

#[test]
fn a_quick_skill_cancels_the_countdown() {
    // Arrange
    let mut model = duelling_in_the_field();
    reduce(&mut model, UiEvent::ExitChoice(ExitChoice::Quit));

    // Act
    reduce(&mut model, UiEvent::QuickSkill(0));
    model.clock_ms = 10_000;
    let later = reduce(&mut model, UiEvent::Pk(PkUiEvent::LogoutTick));

    // Assert
    assert_eq!(model.pk.logout_countdown, None);
    assert!(later.is_empty());
    assert_eq!(model.chat_notice.as_deref(), Some("你取消了退出游戏"));
}

#[test]
fn a_ground_click_cancel_without_a_countdown_says_nothing() {
    // Arrange
    let mut model = duelling_in_the_field();

    // Act
    reduce(&mut model, UiEvent::Pk(PkUiEvent::CancelLogout));

    // Assert
    assert_eq!(model.chat_notice, None);
}

// ── client `KmNpc::IsCanPk` (who a click attacks) ──

fn hero_and_player(
    my_pk: u8,
    their_pk: i64,
    map_pk_mode: u8,
) -> (xlqy_core::WorldSnapshot, xlqy_core::Entity) {
    let mut world = xlqy_core::WorldSnapshot::default();
    world.char.name = "甲".into();
    world.char.level = 80;
    world.char.asc_class = xlqy_core::AscensionClass::Third;
    world.char.pk_mode = my_pk;
    world.map_pk_mode = map_pk_mode;
    let other = xlqy_core::Entity {
        id: "entity/player/乙".into(),
        name: "乙".into(),
        kind: "player".into(),
        level: 40,
        pk: their_pk,
        ..Default::default()
    };
    world.entities.push(other.clone());
    (world, other)
}

#[test]
fn mutual_duel_can_be_attacked_even_in_town() {
    // Arrange
    let (world, other) = hero_and_player(1, 1, 0);

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(attack);
}

#[test]
fn feud_in_town_is_never_attacked() {
    // Arrange
    let (world, other) = hero_and_player(2, 1, 0);

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(!attack);
}

#[test]
fn feud_on_a_field_map_attacks_a_peaceful_player() {
    // Arrange
    let (world, other) = hero_and_player(2, 0, 1);

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(attack);
}

#[test]
fn white_player_can_attack_red_player_in_town() {
    // Arrange: 3.0.8 allows attacking red players even in safe cities.
    let (world, mut other) = hero_and_player(0, 0, 0);
    other.honor = 30;

    // Act & Assert
    assert!(xlqy_core::pk_mode::can_pk(&world, &other));
}

#[test]
fn feud_spares_white_if_attacker_below_third_ascension_lv80() {
    let (mut world, other) = hero_and_player(2, 0, 1);
    world.char.level = 79;
    world.char.asc_class = xlqy_core::AscensionClass::Third;
    assert!(!xlqy_core::pk_mode::can_pk(&world, &other));
}

#[test]
fn white_player_of_any_level_can_retaliate_against_feud_or_red() {
    let (mut world, other) = hero_and_player(0, 2, 1);
    world.char.level = 10;
    world.char.asc_class = xlqy_core::AscensionClass::Mortal;
    assert!(xlqy_core::pk_mode::can_pk(&world, &other));
}

#[test]
fn the_feud_floor_matches_the_server_rule() {
    // Arrange
    use xlqy_core::AscensionClass::{Fifth, First, Fourth, Mortal, Second, Third, Unspecified};
    let cases = [
        (99, Mortal, false),
        (99, First, false),
        (99, Second, false),
        (79, Third, false),
        (80, Third, true),
        (1, Fourth, true),
        (1, Fifth, true),
        (80, Unspecified, false),
    ];

    // Act
    let results: Vec<bool> = cases
        .iter()
        .map(|(level, class, _)| xlqy_core::pk_mode::meets_feud_level(*level, *class))
        .collect();

    // Assert
    let expected: Vec<bool> = cases.iter().map(|(_, _, meets)| *meets).collect();
    assert_eq!(results, expected);
}

#[test]
fn team_members_are_never_attacked_even_in_mutual_duel() {
    // Arrange
    let (mut world, other) = hero_and_player(1, 1, 1);
    world.team.members.push(xlqy_core::TeamMember {
        name: "乙".into(),
        ..Default::default()
    });

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(!attack);
}

#[test]
fn peaceful_players_on_a_field_map_are_followed_not_attacked() {
    // Arrange
    let (world, other) = hero_and_player(1, 0, 1);

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(!attack);
}

#[test]
fn a_players_pet_is_judged_by_its_owner() {
    // Arrange
    let (world, _) = hero_and_player(1, 1, 0);
    let pet = xlqy_core::Entity {
        id: "entity/pet/1".into(),
        name: "小白".into(),
        kind: "pet".into(),
        owner_name: "乙".into(),
        ..Default::default()
    };

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &pet);

    // Assert
    assert!(attack);
}
