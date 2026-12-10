use xlqy3_shared::models::{
    ItemContainer, ItemSlot, PendingItemUse, PlayerState, S2cMsg, SkillPresentationKind,
};

use super::{advance_timer, ItemPreparationWatch};

fn preparing_player(ticks_remaining: u8) -> PlayerState {
    let mut player = PlayerState::default();
    player.name = "少侠".into();
    player.location.map = "杭州城".into();
    player.location.x = 1_200;
    player.location.y = 900;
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

/// A watch that has already published the 聚气 start for `player`.
fn started(player: &PlayerState) -> (ItemPreparationWatch, String) {
    let mut watch = ItemPreparationWatch::default();
    let start = watch.observe(player, false, 1).expect("effect start");
    (watch, cast_id(&start))
}

fn cast_id(message: &S2cMsg) -> String {
    let S2cMsg::SkillPresentation { cast_id, .. } = message else {
        panic!("expected a skill presentation: {message:?}");
    };
    cast_id.clone()
}

fn cancelled_on(message: &S2cMsg) -> (String, String, u16, u16) {
    let S2cMsg::SkillPresentation {
        kind,
        cast_id,
        map_id,
        actor_x,
        actor_y,
        ..
    } = message
    else {
        panic!("expected a skill presentation: {message:?}");
    };
    assert_eq!(*kind, SkillPresentationKind::Cancelled);
    (cast_id.clone(), map_id.clone(), *actor_x, *actor_y)
}

#[test]
fn death_during_preparation_cancels_the_timer_and_the_gather_qi_effect() {
    // Arrange
    let mut player = preparing_player(3);
    let (mut watch, started_cast) = started(&player);
    player.actor.dead = true;

    // Act
    let interrupted = watch.interrupt_orphaned(&mut player);
    let message = watch.observe(&player, false, 1).expect("cancel");

    // Assert
    assert!(interrupted);
    assert!(player.pending.pending_item_use.is_none());
    assert_eq!(
        cancelled_on(&message),
        (started_cast, "杭州城".into(), 1_200, 900)
    );
}

#[test]
fn a_lethal_effect_in_the_last_timer_tick_never_uses_the_item() {
    // Arrange
    let mut player = preparing_player(1);
    let (mut watch, started_cast) = started(&player);
    player.actor.dead = true;

    // Act
    let ready = advance_timer(&mut player);
    let message = watch.observe(&player, true, 1).expect("cancel");

    // Assert
    assert!(!ready);
    assert!(player.pending.pending_item_use.is_none());
    assert_eq!(cancelled_on(&message).0, started_cast);
}

#[test]
fn a_living_player_still_reaches_the_item_use_on_the_last_tick() {
    // Arrange
    let mut player = preparing_player(1);

    // Act
    let ready = advance_timer(&mut player);

    // Assert
    assert!(ready);
    assert_eq!(player.pending.pending_item_use.unwrap().ticks_remaining, 0);
}

#[test]
fn a_map_change_cancels_the_effect_on_the_map_where_it_started() {
    // Arrange
    let mut player = preparing_player(3);
    let (mut watch, started_cast) = started(&player);
    player.location.map = "长安城".into();
    player.location.x = 10;
    player.location.y = 20;

    // Act
    let interrupted = watch.interrupt_orphaned(&mut player);
    let message = watch.observe(&player, false, 1).expect("cancel");

    // Assert
    assert!(interrupted);
    assert!(player.pending.pending_item_use.is_none());
    assert_eq!(
        cancelled_on(&message),
        (started_cast, "杭州城".into(), 1_200, 900)
    );
}

#[test]
fn a_disconnect_cancels_the_running_preparation() {
    // Arrange
    let mut player = preparing_player(3);
    let (mut watch, started_cast) = started(&player);

    // Act
    let message = watch.retire_on_disconnect(&mut player).expect("cancel");

    // Assert
    assert!(player.pending.pending_item_use.is_none());
    assert_eq!(cancelled_on(&message).0, started_cast);
}

#[test]
fn a_living_player_on_the_same_map_keeps_the_preparation() {
    // Arrange
    let mut player = preparing_player(3);
    let (watch, _) = started(&player);

    // Act
    let interrupted = watch.interrupt_orphaned(&mut player);

    // Assert
    assert!(!interrupted);
    assert!(player.pending.pending_item_use.is_some());
}

#[test]
fn a_disconnect_without_a_preparation_publishes_nothing() {
    // Arrange
    let mut watch = ItemPreparationWatch::default();
    let mut player = PlayerState::default();

    // Act
    let message = watch.retire_on_disconnect(&mut player);

    // Assert
    assert!(message.is_none());
}
