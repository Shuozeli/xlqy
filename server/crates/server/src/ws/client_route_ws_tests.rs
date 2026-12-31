//! A client asks for a route and plays on while a worker plans it, over a
//! real socket.

use std::time::Duration;

use xlqy3_shared::models::{C2sMsg, EntityState};
use xlqy3_shared::proto::wrapper::xlqy3::proto::{AnyS2c, S2cWrapper};

use super::loop_hooks_ws_tests::{next_frame, player, send, world, DesktopServer, Ws};

const NAME: &str = "寻路甲";

fn ask(request_id: u64) -> C2sMsg {
    let hero = player(NAME);
    C2sMsg::PathRequest {
        request_id,
        map: hero.map,
        start_x: hero.x,
        start_y: hero.y,
        end_x: hero.x + 320,
        end_y: hero.y,
        mounted: false,
        strict_source: true,
    }
}

/// The numbers of the next `count` questions that are answered.
async fn answered(ws: &mut Ws, count: usize) -> Vec<u64> {
    let mut ids = Vec::new();
    while ids.len() < count {
        let packet = tokio::time::timeout(Duration::from_secs(5), next_frame(ws))
            .await
            .expect("an answer")
            .expect("a packet");
        let mut rest = packet.as_slice();
        while let Some(prefix) = rest.first_chunk::<4>() {
            let (message, after) = rest.split_at(4 + u32::from_le_bytes(*prefix) as usize);
            let wrapper = flatbuffers::size_prefixed_root::<S2cWrapper>(message).unwrap();
            match wrapper.msg_type() {
                AnyS2c::S2cPathResponse => {
                    ids.push(wrapper.msg_as_s2c_path_response().unwrap().request_id());
                }
                AnyS2c::S2cResourceError => {
                    ids.push(wrapper.msg_as_s2c_resource_error().unwrap().request_id());
                }
                _ => (),
            }
            rest = after;
        }
    }
    ids
}

#[tokio::test]
async fn a_player_acts_while_a_route_is_planned() {
    // Arrange: every worker is busy.
    let server = DesktopServer::start(world()).await.unwrap();
    server.world.open().hold_workers();
    let mut ws = server
        .login_as("route", &player(NAME), Default::default())
        .await
        .unwrap();

    // Act
    send(&mut ws, ask(41)).await.unwrap();
    send(&mut ws, ask(42)).await.unwrap();
    send(&mut ws, C2sMsg::Sit).await.unwrap();
    let sits = tokio::time::timeout(Duration::from_secs(1), async {
        while server.world.open().online[NAME].entity_state != EntityState::Sit {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await;
    let still_planned = server.world.open().held_jobs();
    server.world.open().finish_held_jobs(None);
    let answers = answered(&mut ws, 2).await;

    // Assert
    assert!(sits.is_ok(), "sitting down waited for a route");
    assert_eq!(still_planned, 2);
    assert_eq!(answers, [41, 42]);
    drop(ws);
    server.stop().await.unwrap();
}

#[tokio::test]
async fn a_client_that_asks_too_much_is_refused_and_the_game_is_not() {
    // Arrange
    let server = DesktopServer::start(world()).await.unwrap();
    server.world.open().hold_workers();
    let mut ws = server
        .login_as("route", &player(NAME), Default::default())
        .await
        .unwrap();
    let limit = crate::workers::WorkerRules::default().client_queue_per_player as u64;

    // Act
    for id in 1..=limit + 1 {
        send(&mut ws, ask(id)).await.unwrap();
    }
    let refused = answered(&mut ws, 1).await;
    let asker = crate::world::worker_steps::Asker::Walk(NAME.into());
    let game = server
        .world
        .open()
        .ask_worker(asker, 0, || (), |_, _| ())
        .is_ok();

    // Assert
    assert_eq!(refused, [limit + 1]);
    assert!(game, "the game's own question found no room");
    drop(ws);
    server.stop().await.unwrap();
}
