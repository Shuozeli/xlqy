use super::handle;
use crate::world::companion_control::{test_scene, Order};
use std::time::{Duration, Instant};
use xlqy3_shared::models::{C2sMsg, PendingResourceAction, PendingSkillCast};

#[tokio::test]
async fn dispatch_clears_owner_combat_object_without_owner_movement() {
    // Arrange
    let (world, mut player, target) = test_scene();
    let world = crate::world::share(world);
    player.attack.basic_attack_target = "previous".into();
    let mut writer = crate::session::Out::new();
    // Act
    handle(
        &mut player,
        &world,
        "test",
        Order::Attack(&target),
        Instant::now(),
        &mut writer,
    )
    .await
    .unwrap();
    // Assert
    assert!(player.attack.basic_attack_target.is_empty());
    assert_eq!(
        (player.location.x, player.location.y, player.pools.life),
        (160, 80, 100)
    );
    assert_eq!(
        world.lease().await.maps["test"]
            .find_npc("pet")
            .unwrap()
            .owned_target_id,
        target
    );
    assert!(!writer.is_empty());
}

#[tokio::test]
async fn first_companion_click_cancels_resource_action_without_sending_pet() {
    // Arrange
    let (world, mut player, _) = test_scene();
    let world = crate::world::share(world);
    player.pending.pending_resource_action = Some(PendingResourceAction {
        npc_id: "ore".into(),
        map_id: "test".into(),
        ..Default::default()
    });
    // Act
    handle(
        &mut player,
        &world,
        "test",
        Order::Move(224, 80),
        Instant::now(),
        &mut crate::session::Out::new(),
    )
    .await
    .unwrap();
    // Assert
    assert!(player.pending.pending_resource_action.is_none());
    let world = world.lease().await;
    assert_eq!(
        world.maps["test"].find_npc("pet").unwrap().owned_target_id,
        "old-target"
    );
    assert!(world.maps["test"].npc_motion_plan("pet").is_none());
}

#[tokio::test]
async fn stale_map_cannot_cancel_current_resource_work() {
    // Arrange
    let (world, mut player, _) = test_scene();
    let world = crate::world::share(world);
    player.pending.pending_resource_action = Some(PendingResourceAction::default());
    // Act
    handle(
        &mut player,
        &world,
        "previous-map",
        Order::Move(224, 80),
        Instant::now(),
        &mut crate::session::Out::new(),
    )
    .await
    .unwrap();
    // Assert
    assert!(player.pending.pending_resource_action.is_some());
    assert_eq!(
        world.lease().await.maps["test"]
            .find_npc("pet")
            .unwrap()
            .owned_target_id,
        "old-target"
    );
}

#[tokio::test]
async fn final_cast_second_blocks_click_while_earlier_companion_order_does_not_cancel_cast() {
    for delay in [0, 999, 1000, 1001, 2000] {
        // Arrange
        let (world, mut player, target) = test_scene();
        let world = crate::world::share(world);
        let now = Instant::now();
        let cast = PendingSkillCast {
            skill_id: "skill".into(),
            client_action_id: 1,
            learned_level: 1,
            target_type: 0,
            target_id: target.clone(),
            target_x: 352,
            target_y: 80,
            map_id: "test".into(),
            actor_x: 160,
            actor_y: 80,
            direction: 6,
            geometry_seed: 0,
            ready_at: now + Duration::from_millis(delay),
        };
        player.cast.pending_skill_cast = Some(cast.clone());
        // Act
        handle(
            &mut player,
            &world,
            "test",
            Order::Attack(&target),
            now,
            &mut crate::session::Out::new(),
        )
        .await
        .unwrap();
        // Assert
        assert_eq!(player.cast.pending_skill_cast, Some(cast));
        assert_eq!(
            world.lease().await.maps["test"]
                .find_npc("pet")
                .unwrap()
                .owned_target_id,
            if delay <= 1000 { "old-target" } else { &target }
        );
    }
}

#[test]
fn companion_orders_are_not_owner_movement_or_assistant_stop_commands() {
    // Arrange
    let commands = [
        C2sMsg::CompanionAttack {
            map_id: "map".into(),
            target_id: "enemy".into(),
        },
        C2sMsg::CompanionMove {
            map_id: "map".into(),
            x: 32,
            y: 16,
        },
    ];
    // Act / Assert
    for command in commands {
        assert!(!crate::assistant::is_manual_override_command(&command));
    }
}

#[tokio::test]
async fn shift_order_drops_a_plain_click_combat_object() {
    // Arrange: GameMain.cpp:700 leaves `m_Spc.m_Object` NULL after Shift.
    let (world, mut player, target) = test_scene();
    let world = crate::world::share(world);
    world
        .lease()
        .await
        .online
        .insert(player.name.clone(), player.clone());
    super::select_combat_object(&mut player, &world, "test", &target).await;
    assert_eq!(player.attack.combat_object, target);
    // Act
    handle(
        &mut player,
        &world,
        "test",
        Order::Move(224, 80),
        Instant::now(),
        &mut crate::session::Out::new(),
    )
    .await
    .unwrap();
    // Assert
    assert!(player.attack.combat_object.is_empty());
    assert!(world.lease().await.online["owner"]
        .attack
        .combat_object
        .is_empty());
}
