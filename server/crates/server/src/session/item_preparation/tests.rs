use xlqy3_shared::models::{
    ItemContainer, ItemSlot, PendingItemUse, PlayerState, S2cMsg, SkillPresentationKind,
};

use super::{ItemPreparationWatch, SOURCE_ITEM_PREPARATION_MS};

fn preparing_player(ticks_remaining: u8) -> PlayerState {
    let mut player = PlayerState::default();
    player.name = "少侠".into();
    player.location.map = "杭州城".into();
    player.location.x = 1_200;
    player.location.y = 900;
    player.location.move_direction = 3;
    player.pending.pending_item_use = Some(PendingItemUse {
        container: ItemContainer::Bag,
        slot: 0,
        expected_item: ItemSlot {
            name: "土地符".into(),
            quantity: 1,
            ..ItemSlot::default()
        },
        script_file: "\\task\\物品\\土地符.txt".into(),
        ticks_remaining,
    });
    player
}

fn kind_and_cast(message: &S2cMsg) -> (SkillPresentationKind, String, String, u32) {
    let S2cMsg::SkillPresentation {
        kind,
        cast_id,
        skill_id,
        duration_ms,
        ..
    } = message
    else {
        panic!("expected a skill presentation: {message:?}");
    };
    (*kind, cast_id.clone(), skill_id.clone(), *duration_ms)
}

#[test]
fn starting_a_preparation_attaches_the_selected_gather_qi_effect_for_four_seconds() {
    // Arrange
    let mut watch = ItemPreparationWatch::default();
    let player = preparing_player(4);

    // Act
    let message = watch.observe(&player, false, 2).expect("effect start");

    // Assert
    let (kind, cast_id, skill_id, duration_ms) = kind_and_cast(&message);
    assert_eq!(kind, SkillPresentationKind::ActorEffect);
    assert!(cast_id.starts_with("item-prepare/少侠/"));
    assert_eq!(skill_id, "效果/聚气/002");
    assert_eq!(duration_ms, SOURCE_ITEM_PREPARATION_MS);
    let S2cMsg::SkillPresentation {
        actor_id,
        actor_x,
        actor_y,
        map_id,
        ..
    } = message
    else {
        unreachable!()
    };
    assert_eq!(
        (actor_id.as_str(), actor_x, actor_y, map_id.as_str()),
        ("entity/player/少侠", 1_200, 900, "杭州城")
    );
}

#[test]
fn an_interrupted_preparation_cancels_the_same_effect() {
    // Arrange
    let mut watch = ItemPreparationWatch::default();
    let mut player = preparing_player(4);
    let start = watch.observe(&player, false, 1).expect("effect start");
    player.pending.pending_item_use = None;

    // Act
    let cancel = watch.observe(&player, false, 1).expect("cancel");

    // Assert
    let (_, started_cast, started_skill, _) = kind_and_cast(&start);
    let (kind, cast_id, skill_id, _) = kind_and_cast(&cancel);
    assert_eq!(kind, SkillPresentationKind::Cancelled);
    assert_eq!((cast_id, skill_id), (started_cast, started_skill));
}

#[test]
fn completion_on_the_last_timer_tick_lets_the_effect_expire() {
    // Arrange
    let mut watch = ItemPreparationWatch::default();
    let mut player = preparing_player(4);
    watch.observe(&player, false, 3);
    player
        .pending
        .pending_item_use
        .as_mut()
        .unwrap()
        .ticks_remaining = 1;
    watch.observe(&player, true, 3);
    player.pending.pending_item_use = None;

    // Act
    let message = watch.observe(&player, true, 3);

    // Assert
    assert!(message.is_none());
}

#[test]
fn an_unchanged_preparation_publishes_nothing() {
    // Arrange
    let mut watch = ItemPreparationWatch::default();
    let player = preparing_player(4);
    watch.observe(&player, false, 1);

    // Act
    let message = watch.observe(&player, false, 1);

    // Assert
    assert!(message.is_none());
}

#[test]
fn every_preparation_gets_a_distinct_cast_identity() {
    // Arrange
    let mut watch = ItemPreparationWatch::default();
    let mut player = preparing_player(4);
    let first = watch.observe(&player, false, 1).unwrap();
    player.pending.pending_item_use = None;
    watch.observe(&player, false, 1);
    player = preparing_player(4);

    // Act
    let second = watch.observe(&player, false, 1).unwrap();

    // Assert
    assert_ne!(kind_and_cast(&first).1, kind_and_cast(&second).1);
}
