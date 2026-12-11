#![cfg(test)]
use super::*;
use crate::effects::{TIMER_FAINT, TIMER_FIXUP};

async fn check_guard(
    state: EntityState,
    effect: Option<usize>,
    dead: bool,
    remove: bool,
    moves: bool,
) {
    // Arrange: a reachable item, initialized real callback clock, no pending
    // action object. Source OnNormal also gates by the visible action state.
    let (mut player, world, mut visibility, item) = fixture().await;
    {
        let mut world = world.lease().await;
        world
            .data_mut()
            .passability
            .insert_test_map("test", 64, 64, vec![0; 4096]);
        assert!(world
            .data
            .passability
            .find_source_path("test", 96, 48, item.x, item.y, false)
            .is_some());
    }
    player.actor.entity_state = state;
    player.actor.dead = dead;
    if let Some(timer) = effect {
        player.effects.timers[timer] = 10;
    }
    crate::session::world_job::publish(&world, &player).await;
    let before = serde_json::to_value(&player.inventory).unwrap();
    // Act
    let frames = tick(&mut player, &world, &mut visibility).await;
    // Assert
    assert_eq!(
        frames
            .iter()
            .any(|frame| matches!(frame, S2cMsg::ActorMotionPlan { .. })),
        moves,
        "{frames:?}"
    );
    assert_eq!(frames.iter().any(|frame| matches!(frame, S2cMsg::FloorItem {item: removed, appeared:false} if removed.id==item.id)), remove, "{frames:?}");
    assert_eq!(
        visibility.source_floor_items("test").len(),
        usize::from(!remove)
    );
    assert_eq!((player.location.x, player.location.y), (96, 48));
    assert_eq!(serde_json::to_value(&player.inventory).unwrap(), before);
    let world = world.lease().await;
    assert_eq!(world.maps["test"].floor_items.len(), 1);
    assert_eq!(
        world.assistant_navigations.contains_key(&player.name),
        moves
    );
}

#[tokio::test]
async fn rooted_player_cannot_start_chasing_a_reachable_drop() {
    check_guard(EntityState::Stand, Some(TIMER_FIXUP), false, true, false).await;
}
#[tokio::test]
async fn faint_player_cannot_start_chasing_a_reachable_drop() {
    check_guard(EntityState::Stand, Some(TIMER_FAINT), false, true, false).await;
}
#[tokio::test]
async fn jumping_player_cannot_start_chasing_a_reachable_drop() {
    check_guard(EntityState::Jump, None, false, true, false).await;
}
#[tokio::test]
async fn magic_pose_defers_pickup_without_deleting_the_item() {
    check_guard(EntityState::Magic, None, false, false, false).await;
}
#[tokio::test]
async fn gather_pose_defers_pickup_even_without_a_pending_action_object() {
    check_guard(EntityState::Gather, None, false, false, false).await;
}
#[tokio::test]
async fn dig_pose_defers_pickup_even_without_a_pending_action_object() {
    check_guard(EntityState::Dig, None, false, false, false).await;
}
#[tokio::test]
async fn death_defers_pickup_without_destroying_the_drop() {
    check_guard(EntityState::Dead, None, true, false, false).await;
}
#[tokio::test]
async fn healthy_standing_player_can_still_chase_the_drop() {
    check_guard(EntityState::Stand, None, false, false, true).await;
}

async fn check_moving_interrupt(timer: usize) {
    // Arrange: start and advance the actual route, not a fabricated Run pose.
    let (mut player, world, mut visibility, item) = fixture().await;
    world
        .lease()
        .await
        .data_mut()
        .passability
        .insert_test_map("test", 64, 64, vec![0; 4096]);
    let planned = tick(&mut player, &world, &mut visibility).await;
    assert!(planned
        .iter()
        .any(|frame| matches!(frame, S2cMsg::ActorMotionPlan { .. })));
    tick_after(
        &mut player,
        &world,
        &mut visibility,
        Duration::from_millis(80),
    )
    .await;
    assert_ne!((player.location.x, player.location.y), (96, 48));
    assert_eq!(player.actor.entity_state, EntityState::Run);
    assert!(player.motion.move_running);
    assert!(world
        .lease()
        .await
        .assistant_navigations
        .contains_key(&player.name));
    let position = (player.location.x, player.location.y);
    let inventory = serde_json::to_value(&player.inventory).unwrap();
    player.effects.timers[timer] = 10;

    // Act: the next real callback sees the new movement-preventing effect.
    let frames = tick(&mut player, &world, &mut visibility).await;

    // Assert: OnRun stops before advancing; AutoPickItem cannot restart DoRun.
    assert_eq!((player.location.x, player.location.y), position);
    assert_eq!(player.actor.entity_state, EntityState::Stand);
    assert!(!player.motion.move_running);
    assert!(
        frames
            .iter()
            .any(|frame| matches!(frame, S2cMsg::ActorMotionStopped { .. })),
        "{frames:?}"
    );
    assert!(
        !frames
            .iter()
            .any(|frame| matches!(frame, S2cMsg::ActorMotionPlan { .. })),
        "{frames:?}"
    );
    assert_eq!(serde_json::to_value(&player.inventory).unwrap(), inventory);
    let world = world.lease().await;
    assert!(!world.assistant_navigations.contains_key(&player.name));
    assert_eq!(world.maps["test"].floor_items.len(), 1);
    assert_eq!(world.maps["test"].floor_items[0].id, item.id);
}

#[tokio::test]
async fn root_interrupts_an_actually_moving_pickup_route_without_restarting_it() {
    check_moving_interrupt(TIMER_FIXUP).await;
}

#[tokio::test]
async fn faint_interrupts_an_actually_moving_pickup_route_without_restarting_it() {
    check_moving_interrupt(TIMER_FAINT).await;
}

async fn check_attack_to_pickup(reachable: bool) {
    // Arrange: source OnNormal permits pickup during Attack, but FindPath
    // failure must leave the old action untouched rather than starting Run.
    let (mut player, world, mut visibility, item) = fixture().await;
    player.actor.entity_state = EntityState::Attack;
    player.attack.basic_attack_target = "npc/previous-target".into();
    player.attack.basic_attack_phase = BASIC_ATTACK_WINDING_UP;
    player.attack.basic_attack_action = 1;
    let now = world.lease().await.simulation_clock.now();
    player.attack.basic_attack_cycle_started = Some(now);
    player.attack.basic_attack_action_until = Some(now + BASIC_ATTACK_ANIMATION);
    player.attack.basic_attack_deadline = Some(now + BASIC_ATTACK_WIND_UP);
    let (identity, mut broadcasts) = {
        let mut w = world.lease().await;
        if reachable {
            w.data_mut()
                .passability
                .insert_test_map("test", 64, 64, vec![0; 4096]);
        }
        w.online.insert(player.name.clone(), player.clone());
        let runtime = &w.assistant_runtimes[&player.name];
        ((runtime.run_id, runtime.revision), w.maps["test"].observe())
    };
    let before = serde_json::to_value(&player.inventory).unwrap();

    // Act: plan/start at this callback, with no later navigation advancement.
    let frames = tick(&mut player, &world, &mut visibility).await;

    // Assert: accepted DoRun changes action immediately, never coordinates.
    assert_eq!((player.location.x, player.location.y), (96, 48));
    assert_eq!(
        player.actor.entity_state,
        if reachable {
            EntityState::Run
        } else {
            EntityState::Attack
        }
    );
    assert_eq!(player.motion.move_running, reachable);
    assert_eq!(
        player.attack.basic_attack_phase,
        if reachable {
            BASIC_ATTACK_IDLE
        } else {
            BASIC_ATTACK_WINDING_UP
        }
    );
    assert_eq!(player.attack.basic_attack_target.is_empty(), reachable);
    assert_eq!(
        player.attack.basic_attack_cycle_started.is_none(),
        reachable
    );
    assert_eq!(player.attack.basic_attack_action_until.is_none(), reachable);
    assert_eq!(player.attack.basic_attack_deadline.is_none(), reachable);
    assert_eq!(
        frames
            .iter()
            .filter(|frame| matches!(frame, S2cMsg::ActorMotionPlan { .. }))
            .count(),
        usize::from(reachable)
    );
    assert!(!frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::PlayerRun { .. })));
    while let Ok(frame) = broadcasts.try_recv() {
        assert!(
            !matches!(frame, S2cMsg::PlayerRun { .. }),
            "Do not send a second straight-line movement: {frame:?}"
        );
    }
    assert_eq!(serde_json::to_value(&player.inventory).unwrap(), before);
    let w = world.lease().await;
    let runtime = &w.assistant_runtimes[&player.name];
    assert_eq!((runtime.run_id, runtime.revision), identity);
    assert_ne!(
        runtime.phase,
        assistant::Phase::Idle,
        "assistant Run is not manual override"
    );
    assert_eq!(
        w.assistant_navigations.contains_key(&player.name),
        reachable
    );
    assert_eq!(
        w.online[&player.name].actor.entity_state,
        player.actor.entity_state
    );
    assert_eq!(
        w.online[&player.name].motion.move_running,
        player.motion.move_running
    );
    assert_eq!(w.maps["test"].floor_items[0].id, item.id);
}

#[tokio::test]
async fn pickup_starts_run_and_cancels_basic_attack_in_the_plan_callback() {
    check_attack_to_pickup(true).await;
}

#[tokio::test]
async fn failed_pickup_path_does_not_cancel_the_existing_attack() {
    check_attack_to_pickup(false).await;
}
