//! What a rider's client is told from the slow to its end, through the
//! shipped WebSocket transport (player report 2026-12-28).

use std::time::Duration;

use super::loop_hooks_ws_tests::{
    cast_on, player, receive_until, send, world, DesktopServer, Ws, MAP,
};
use crate::world::SharedWorld;
use xlqy3_shared::models::{C2sMsg, PlayerState, S2cMsg};

/// Three seconds, two speed points.
const SLOW: &str = "怪物/雪漫苍穹";

async fn world_with_mounts() -> SharedWorld {
    let world = world();
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let slow = crate::skills::SkillCatalogue::load_required(&data)
        .expect("skills")
        .get_by_id(SLOW)
        .expect("slow")
        .clone();
    {
        let mut world = world.lease().await;
        world.data_mut().mounts = crate::mounts::MountCatalogue::load(&data).expect("mounts");
        world.data_mut().skills.by_id.insert(SLOW.into(), slow);
        // Open ground: one gets off a mount only where one can stand.
        let ground = vec![0; 20 * 20];
        world.data_mut().passability.insert_test_map(MAP, 20, 20, ground);
    }
    world
}

async fn rider(world: &SharedWorld, name: &str) -> PlayerState {
    let mut player = player(name);
    let world = world.lease().await;
    player.inventory.equip[8] = world.data.items.new_slot("天灵焰", 1).ok();
    player.mount_active = true;
    world.data.mounts.synchronize_player(&mut player);
    assert!(player.is_mounted());
    assert_eq!(player.speed, 9);
    player
}

async fn second(server: &DesktopServer) {
    server.advance_clock(Duration::from_secs(1)).await.unwrap();
    tokio::time::sleep(Duration::from_millis(20)).await;
}

/// Until the client is told this speed: riding, icons, seconds of 减速 or 加速.
async fn told_speed(ws: &mut Ws, wanted: u8) -> (bool, usize, i32) {
    let state = receive_until(ws, |message| {
        matches!(message, S2cMsg::StateUpdate { speed, .. } if *speed == wanted)
    })
    .await
    .unwrap();
    let S2cMsg::StateUpdate {
        mounted,
        status_effects,
        control,
        ..
    } = state
    else {
        unreachable!()
    };
    let says = i32::from(control.speed_change);
    assert_eq!(says, if control.speed_seconds > 0 { -1 } else { 0 });
    (mounted, status_effects.len(), control.speed_seconds)
}

async fn toggle(ws: &mut Ws, mounted: bool) {
    send(ws, C2sMsg::SetMount { mounted }).await.unwrap();
}

#[tokio::test]
async fn ws_a_riders_client_is_told_that_the_slow_is_over() {
    // Arrange
    let world = world_with_mounts().await;
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let hero = rider(&world, "骑乘减速").await;
    let mut ws = server.login("slowrider", &hero).await.unwrap();

    // Act
    cast_on(&world, &hero.name, SLOW).await;
    let slowed = told_speed(&mut ws, 7).await;
    for _ in 0..3 {
        second(&server).await;
    }
    let over = told_speed(&mut ws, 9).await;
    toggle(&mut ws, false).await;
    let on_foot = told_speed(&mut ws, 4).await;
    second(&server).await;
    second(&server).await;
    toggle(&mut ws, true).await;
    let riding_again = told_speed(&mut ws, 9).await;

    // Assert
    assert_eq!(slowed, (true, 1, 3));
    assert_eq!(over, (true, 0, 0));
    assert_eq!(on_foot, (false, 0, 0));
    assert_eq!(riding_again, (true, 0, 0));
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn ws_a_slowed_rider_gets_off_but_not_on_again() {
    // Arrange
    let world = world_with_mounts().await;
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let hero = rider(&world, "减速下坐骑").await;
    let mut ws = server.login("slowdismount", &hero).await.unwrap();
    cast_on(&world, &hero.name, SLOW).await;
    let slowed = told_speed(&mut ws, 7).await;

    // Act
    toggle(&mut ws, false).await;
    let off = told_speed(&mut ws, 2).await;
    second(&server).await;
    toggle(&mut ws, true).await;
    let refused = receive_until(&mut ws, |message| {
        matches!(message, S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } if text.contains("减速时不能上坐骑"))
    })
    .await;
    for _ in 0..2 {
        second(&server).await;
    }
    let over = told_speed(&mut ws, 4).await;
    toggle(&mut ws, true).await;
    let riding_again = told_speed(&mut ws, 9).await;

    // Assert
    assert_eq!(slowed, (true, 1, 3));
    assert_eq!(off, (false, 1, 3));
    assert!(refused.is_ok(), "{refused:?}");
    assert_eq!(over, (false, 0, 0));
    assert_eq!(riding_again, (true, 0, 0));
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn ws_a_hit_right_after_a_slow_shows_no_slow() {
    // Arrange: on foot, or the hit could throw the rider off.
    let world = world_with_mounts().await;
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let hero = player("减速图标");
    let mut ws = server.login("slowicon", &hero).await.unwrap();
    cast_on(&world, &hero.name, SLOW).await;
    let slowed = told_speed(&mut ws, 2).await;
    for _ in 0..3 {
        second(&server).await;
    }
    let over = told_speed(&mut ws, 4).await;

    // Act: the next hit falls into the four seconds of immunity.
    cast_on(&world, &hero.name, SLOW).await;
    receive_until(&mut ws, |message| matches!(message, S2cMsg::PlayerHit { .. }))
        .await
        .unwrap();
    let hit_again = told_speed(&mut ws, 4).await;

    // Assert
    assert_eq!(slowed, (false, 1, 3));
    assert_eq!(over, (false, 0, 0));
    assert_eq!(hit_again, (false, 0, 0));
    drop(ws);
    server.stop().await.unwrap();
}

/// The last speed the client heard, up to the answer to getting off.
async fn heard_until_getting_off(ws: &mut Ws) -> Option<u8> {
    toggle(ws, false).await;
    let mut heard = None;
    receive_until(ws, |message| {
        if let S2cMsg::StateUpdate { speed, .. } = message {
            heard = Some(*speed);
        }
        matches!(message, S2cMsg::MountAppearance { .. })
    })
    .await
    .unwrap();
    heard
}

#[tokio::test]
async fn ws_a_rider_with_an_enchanted_piece_stays_fast_after_a_slow() {
    // Arrange: a piece with an enchantment of 24 hours.
    let world = world_with_mounts().await;
    let server = DesktopServer::start(world.clone()).await.unwrap();
    let mut hero = rider(&world, "附魔骑乘").await;
    {
        let world = world.lease().await;
        let mut helmet = world.data.items.new_slot("屠神战盔", 1).unwrap();
        helmet.v3_enchant_id = "breaker".into();
        helmet.v3_enchant_value = 1;
        helmet.v3_enchant_remaining_secs = 86_400;
        helmet.v3_enchant_expires_ms = world.simulation_clock.unix_time_ms() + 86_400_000;
        hero.inventory.equip[0] = Some(helmet);
    }
    let mut ws = server.login("enchantrider", &hero).await.unwrap();
    cast_on(&world, &hero.name, SLOW).await;
    assert_eq!(told_speed(&mut ws, 7).await, (true, 1, 3));

    // Act: the slow ends after 3 s, the minute of the enchantment comes.
    for _ in 0..70 {
        second(&server).await;
    }
    let heard = heard_until_getting_off(&mut ws).await;
    let on_foot = told_speed(&mut ws, 4).await;
    second(&server).await;
    second(&server).await;
    toggle(&mut ws, true).await;
    let riding_again = told_speed(&mut ws, 9).await;

    // Assert: the rider was as fast before as after.
    assert_eq!(on_foot, (false, 0, 0));
    assert_eq!(riding_again, (true, 0, 0));
    assert_eq!(heard, Some(9));
    drop(ws);
    server.stop().await.unwrap();
}
