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
fn feud_below_level_thirty_is_refused_locally() {
    // Arrange
    let mut model = UiModel::default();
    model.pk.char_level = 29;

    // Act
    let actions = reduce(&mut model, UiEvent::Pk(PkUiEvent::Select(2)));

    // Assert
    assert!(actions.is_empty());
    assert_eq!(
        model.chat_notice.as_deref(),
        Some("30级以下无法开启仇杀PK模式")
    );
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
    reduce(&mut model, UiEvent::ExitChoice(ExitChoice::OfflineTrust));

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
    world.char.level = 40;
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
fn feud_spares_players_below_level_thirty() {
    // Arrange
    let (mut world, mut other) = hero_and_player(2, 0, 1);
    other.level = 29;
    world.entities[0].level = 29;

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(!attack);
}

#[test]
fn feud_attacks_an_ascended_target_below_level_thirty() {
    // Arrange: 一飞 reset the target's level to 1 (server rule 7a7169733).
    let (mut world, mut other) = hero_and_player(2, 0, 1);
    other.level = 1;
    other.asc_class = xlqy_core::AscensionClass::First;
    world.entities[0] = other.clone();

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(attack);
}

#[test]
fn an_ascended_hero_below_level_thirty_can_click_attack_in_feud() {
    // Arrange
    let (mut world, other) = hero_and_player(2, 0, 1);
    world.char.level = 1;
    world.char.asc_class = xlqy_core::AscensionClass::Second;

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(attack);
}

#[test]
fn a_mortal_hero_below_level_thirty_still_cannot_click_attack_in_feud() {
    // Arrange
    let (mut world, other) = hero_and_player(2, 0, 1);
    world.char.level = 29;
    world.char.asc_class = xlqy_core::AscensionClass::Mortal;

    // Act
    let attack = xlqy_core::pk_mode::can_pk(&world, &other);

    // Assert
    assert!(!attack);
}

#[test]
fn the_feud_floor_matches_the_server_rule() {
    // Arrange
    use xlqy_core::AscensionClass::{First, Fifth, Mortal, Unspecified};
    let cases = [(29, Mortal, false), (30, Mortal, true), (1, First, true), (1, Fifth, true), (29, Unspecified, false)];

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
