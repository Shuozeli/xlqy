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

/// The messages in one packet: the server sends a whole batch at once.
fn messages(packet: &[u8]) -> Vec<&[u8]> {
    let mut messages = Vec::new();
    let mut rest = packet;
    while let Some(prefix) = rest.first_chunk::<4>() {
        let (message, after) = rest.split_at(4 + u32::from_le_bytes(*prefix) as usize);
        messages.push(message);
        rest = after;
    }
    messages
}

/// The life changes in the next packet.
async fn changes_seen(ws: &mut Ws) -> Vec<i32> {
    let packet = tokio::time::timeout(Duration::from_secs(10), next_frame(ws))
        .await
        .expect("the events stopped coming")
        .expect("a server packet");
    messages(&packet)
        .into_iter()
        .filter_map(|message| match decode_s2c(message) {
            Ok(S2cMsg::NpcChanged { npc }) => Some(npc.hp),
            _ => None,
        })
        .collect()
}

#[tokio::test]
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
        seen.extend(changes_seen(&mut ws).await);
    }
    let took = started.elapsed();

    // Assert
    eprintln!("{BURST} map events took {took:?}");
    assert_eq!(seen, (1..=BURST).collect::<Vec<_>>());
    drop(ws);
    server.wait_offline("人潮甲").await.unwrap();
    server.stop().await.unwrap();
}

#[tokio::test]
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
        let packet = next_frame(&mut ws).await.unwrap();
        heartbeats += messages(&packet).into_iter().filter(|m| is_heartbeat(m)).count();
    }
    flooding.store(false, Ordering::Relaxed);
    flood.await.unwrap();

    // Assert
    assert!(heartbeats >= 3, "only {heartbeats} heartbeats in 5 s");
}
