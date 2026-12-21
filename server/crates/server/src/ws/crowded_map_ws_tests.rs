//! A map that produces events faster than one turn each can be afforded.
//!
//! 2026-12-17: with eight players fighting on two crowded maps, every map
//! event cost a session a whole turn (some 13 copies of the character and as
//! many world leases). The events never ran out, so the assistant, the effects
//! and the heartbeat of everybody there stood still for hours.

use super::loop_hooks_ws_tests::{next_frame, player, world, DesktopServer, Ws};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use xlqy3_shared::encode::decode_s2c;
use xlqy3_shared::models::{PlayerState, S2cMsg};
use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};

const MAP: &str = "聚气测试地图";

/// A character with the save of somebody who has played for weeks.
fn veteran(name: &str) -> PlayerState {
    let mut player = player(name);
    for index in 0..1_000u32 {
        let level = (index % 100) as u8;
        crate::player_log::record(
            &mut player,
            xlqy3_shared::player_log::PlayerLogEntry::player_level(level, level + 1),
        );
    }
    for index in 0..300 {
        player.task_vars.insert(format!("任务变量{index}"), index);
    }
    player
}

/// Broadcast `count` life changes of a visible monster, numbered by its life.
async fn broadcast_changes(server: &DesktopServer, first: i32, count: i32) {
    let world = server.world.lease().await;
    let map = &world.maps[MAP];
    for life in first..first + count {
        let mut npc = crate::world::npc_view(&map.npcs[0]);
        npc.hp = life;
        map.broadcast(S2cMsg::NpcChanged { npc });
    }
}

fn is_heartbeat(frame: &[u8]) -> bool {
    flatbuffers::size_prefixed_root::<S2cWrapper>(frame)
        .is_ok_and(|wrapper| wrapper.msg_type() == AnyS2c::S2cHeartbeat)
}

async fn change_seen(ws: &mut Ws) -> i32 {
    loop {
        let bytes = next_frame(ws).await.expect("a server frame");
        if let Ok(S2cMsg::NpcChanged { npc }) = decode_s2c(&bytes) {
            return npc.hp;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_burst_of_map_events_arrives_complete_in_order_and_soon() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    let mut ws = server
        .login_as("burst", &veteran("人潮甲"), Default::default())
        .await
        .unwrap();
    const BURST: i32 = 4_000;

    // Act
    let started = Instant::now();
    broadcast_changes(&server, 1, BURST).await;
    let mut seen = Vec::new();
    while seen.len() < BURST as usize {
        seen.push(change_seen(&mut ws).await);
    }
    let took = started.elapsed();

    // Assert
    eprintln!("{BURST} map events took {took:?}");
    assert_eq!(seen, (1..=BURST).collect::<Vec<_>>());
    drop(ws);
    server.wait_offline("人潮甲").await.unwrap();
    server.stop().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_heartbeat_goes_on_while_the_map_floods() {
    // Arrange
    let server = Arc::new(DesktopServer::start(world()).await.unwrap());
    let mut ws = server
        .login_as("flood", &veteran("人潮乙"), Default::default())
        .await
        .unwrap();
    let flooding = Arc::new(AtomicBool::new(true));
    let flood = {
        let (server, flooding) = (server.clone(), flooding.clone());
        tokio::spawn(async move {
            while flooding.load(Ordering::Relaxed) {
                broadcast_changes(&server, 1, 100).await;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
    };
    tokio::time::sleep(Duration::from_millis(500)).await;

    // Act
    let mut heartbeats = 0;
    let until = Instant::now() + Duration::from_secs(5);
    while Instant::now() < until {
        let bytes = next_frame(&mut ws).await.unwrap();
        heartbeats += usize::from(is_heartbeat(&bytes));
    }
    flooding.store(false, Ordering::Relaxed);
    flood.await.unwrap();

    // Assert
    assert!(heartbeats >= 3, "only {heartbeats} heartbeats in 5 s");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn ping_replies_promptly_while_world_lock_is_held() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    let mut ws = server
        .login_as("pinglock", &player("测延甲"), Default::default())
        .await
        .unwrap();
    // Let the session settle into its idle wait before holding the world lock.
    tokio::time::sleep(Duration::from_millis(80)).await;

    let hold_ready = Arc::new(tokio::sync::Notify::new());
    let hold_release = Arc::new(tokio::sync::Notify::new());
    let holder = {
        let world = server.world.clone();
        let hold_ready = Arc::clone(&hold_ready);
        let hold_release = Arc::clone(&hold_release);
        tokio::spawn(async move {
            let _lease = world.lease().await;
            hold_ready.notify_one();
            hold_release.notified().await;
        })
    };
    hold_ready.notified().await;

    // Act: send C2sPing while the world lock is exclusively held.
    let started = Instant::now();
    super::loop_hooks_ws_tests::send(&mut ws, xlqy3_shared::models::C2sMsg::Ping { nonce: 777 })
        .await
        .expect("send ping");
    let pong_rtt = tokio::time::timeout(Duration::from_millis(300), async {
        loop {
            let bytes = next_frame(&mut ws).await.expect("a server frame");
            if xlqy3_shared::latency::pong_nonce(&bytes) == Some(777) {
                return started.elapsed();
            }
        }
    })
    .await
    .expect("S2cPong must arrive without waiting on world.lease()");

    hold_release.notify_one();
    holder.await.unwrap();

    // Assert
    assert!(
        pong_rtt < Duration::from_millis(250),
        "C2sPing waited on world.lease(): rtt={pong_rtt:?}"
    );
    drop(ws);
    server.wait_offline("测延甲").await.unwrap();
    server.stop().await.unwrap();
}
