use xlqy_wire::proto::wrapper::xlqy3::proto as p;

use super::*;
use crate::testing::{map_digest, map_digest_blocking, move_result, path_reply, placed_world};
use crate::GameEvent;

#[test]
fn talk_to_a_nearby_npc_requests_the_in_band_path() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);

    // Act
    game(&mut client, GameEvent::TalkToNearby { index: 0 });
    let frames = drain(&mut client);

    // Assert
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[0]).unwrap();
    let request = wrapper.msg_as_c2s_path_request().expect("path request");
    assert_eq!(request.map(), Some(MAP));
    assert_eq!(
        (request.start().unwrap().x(), request.end().unwrap().x()),
        (1_000, 1_400)
    );
    assert!(!request.strict_source());
    assert_eq!(notices(&client), ["正在前往 药店老板（寻路中）…"]);
}

#[test]
fn walking_the_reply_runs_reports_stands_and_talks() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);
    game(&mut client, GameEvent::TalkToNearby { index: 0 });
    drain(&mut client);
    client.on_message(&path_reply(1, (1_400, 1_000), &[(1_208, 1_000)]));

    // Act
    let mut frames = Vec::new();
    for step in 1..=40 {
        client.tick(step * 40);
        frames.extend(drain(&mut client));
    }

    // Assert: Run, the periodic source position reports (NM_SPC_POS),
    // then DoStand and the talk.
    let kinds = kinds(&frames);
    assert_eq!(kinds.first(), Some(&p::AnyC2s::C2sRun));
    assert_eq!(
        &kinds[kinds.len() - 2..],
        [p::AnyC2s::C2sStand, p::AnyC2s::C2sTalkToNpc]
    );
    let moves = &kinds[1..kinds.len() - 2];
    assert!(
        !moves.is_empty() && moves.iter().all(|kind| *kind == p::AnyC2s::C2sMove),
        "{kinds:?}"
    );
    let talk = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frames.last().unwrap()).unwrap();
    assert_eq!(
        talk.msg_as_c2s_talk_to_npc().unwrap().npc_id(),
        Some("npc-1")
    );
    assert_eq!(
        notices(&client).last().map(String::as_str),
        Some("已到达 药店老板")
    );
}

#[test]
fn a_rejected_checkpoint_stands_and_says_so() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);
    game(&mut client, GameEvent::TalkToNearby { index: 0 });
    client.on_message(&path_reply(1, (1_400, 1_000), &[(1_208, 1_000)]));
    client.tick(40);
    drain(&mut client);

    // Act
    client.on_message(&move_result(1_000, 1_000, false));
    let frames = drain(&mut client);

    // Assert
    assert_eq!(kinds(&frames), [p::AnyC2s::C2sStand]);
    assert_eq!(
        notices(&client).last().map(String::as_str),
        Some("前往 药店老板 被打断")
    );
}

#[test]
fn a_portal_route_ends_on_the_new_map() {
    // Arrange
    let mut client = in_world(&[], &[PORTAL]);
    game(&mut client, GameEvent::TravelToPortal { index: 0 });
    client.on_message(&path_reply(1, (1_064, 1_000), &[(1_064, 1_000)]));
    for step in 1..=10 {
        client.tick(step * 40);
    }
    client.on_message(&move_result(1_064, 1_000, false));

    // Act
    client.on_message(&placed_world("苏州", (500, 600), &[], &[]));

    // Assert
    let view = crate::projection::project_app(&client).play.expect("play");
    assert_eq!(view.navigation.map, "苏州");
    assert_eq!(
        notices(&client).last().map(String::as_str),
        Some("已进入 苏州")
    );
}

#[test]
fn stop_stands_at_the_predicted_point() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);
    game(&mut client, GameEvent::TalkToNearby { index: 0 });
    client.on_message(&path_reply(1, (1_400, 1_000), &[(1_208, 1_000)]));
    client.tick(40);
    drain(&mut client);

    // Act
    game(&mut client, GameEvent::StopTravel);
    let frames = drain(&mut client);

    // Assert: the stop between waypoints is reported before the Stand, so
    // the server's position matches the standing prediction.
    assert_eq!(kinds(&frames), [p::AnyC2s::C2sMove, p::AnyC2s::C2sStand]);
    let view = crate::projection::project_app(&client).play.unwrap();
    assert!(!view.navigation.active);
    assert_eq!(view.navigation.status, "已停止前往 药店老板");
}

#[test]
fn the_map_table_lists_placements_and_talks_after_arrival() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);
    let wanted = crate::projection::project_app(&client)
        .play
        .unwrap()
        .map_asset;
    client.on_map_digest(&map_digest(MAP, &[NPC]));

    // Act
    game(
        &mut client,
        GameEvent::TravelToMapNpc {
            index: 0,
            talk: true,
        },
    );
    let frames = drain(&mut client);

    // Assert
    assert!(wanted.starts_with("nav/") && wanted.ends_with(".fbs"));
    let view = crate::projection::project_app(&client).play.unwrap();
    assert_eq!(view.map_asset, "");
    assert_eq!(view.navigation.map_npcs[0].name, "药店老板");
    assert_eq!(view.navigation.map_npcs[0].where_text, "10,15");
    assert_eq!(kinds(&frames), [p::AnyC2s::C2sPathRequest]);
}

#[test]
fn a_map_frame_for_another_map_is_ignored() {
    // Arrange
    let mut client = in_world(&[], &[]);

    // Act
    client.on_map_digest(&map_digest("苏州", &[NPC]));
    client.on_map_digest(&[1, 2, 3]);

    // Assert
    assert!(client.game().map().is_none());
    assert_eq!(client.rejected_frames(), 1);
}

#[test]
fn travel_is_refused_while_the_assistant_runs() {
    // Arrange
    let mut client = in_world(&[NPC], &[]);
    client.on_message(&crate::testing::assistant_snapshot(true));

    // Act
    game(&mut client, GameEvent::TalkToNearby { index: 0 });

    // Assert
    assert!(drain(&mut client).is_empty());
    assert_eq!(notices(&client), ["挂机中，请先停止挂机再前往"]);
}

/// Walk into the 苏州 portal until its checkpoint is rejected by the trap.
fn rejected_at_the_portal() -> WebClient {
    let mut client = in_world(&[], &[PORTAL]);
    game(&mut client, GameEvent::TravelToPortal { index: 0 });
    client.on_message(&path_reply(1, (1_064, 1_000), &[(1_032, 1_000)]));
    client.tick(40);
    client.on_message(&move_result(1_000, 1_000, false));
    client
}

#[test]
fn entering_a_portal_never_reports_the_expected_rejection() {
    // Arrange
    let mut client = rejected_at_the_portal();
    let waiting = crate::projection::project_app(&client).play.unwrap();

    // Act
    client.on_message(&placed_world("苏州", (500, 600), &[], &[]));
    client.tick(10_000);

    // Assert
    assert_eq!(waiting.navigation.status, "正在进入 苏州 …");
    assert!(notices(&client).iter().all(|text| !text.contains("被打断")));
    assert_eq!(
        notices(&client).last().map(String::as_str),
        Some("已进入 苏州")
    );
}

#[test]
fn a_portal_rejection_without_a_map_change_is_reported_after_the_grace() {
    // Arrange
    let mut client = rejected_at_the_portal();

    // Act
    client.tick(40 + crate::game::PORTAL_ENTRY_GRACE_MS - 1);
    let early = notices(&client);
    client.tick(40 + crate::game::PORTAL_ENTRY_GRACE_MS);

    // Assert
    assert!(early.iter().all(|text| !text.contains("被打断")));
    assert_eq!(
        notices(&client).last().map(String::as_str),
        Some("前往 苏州 被打断")
    );
}

/// The retry path request after an empty reply for a talk, with `blocked`
/// cells in the current map's navigation file.
fn retry_end(blocked: &[(i32, i32)]) -> (i32, i32) {
    let mut client = in_world(&[NPC], &[]);
    client.on_map_digest(&map_digest_blocking(MAP, &[], blocked));
    game(&mut client, GameEvent::TalkToNearby { index: 0 });
    drain(&mut client);
    client.on_message(&path_reply(1, (1_400, 1_000), &[]));
    let frames = drain(&mut client);
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[0]).unwrap();
    let end = wrapper.msg_as_c2s_path_request().unwrap().end().unwrap();
    (end.x(), end.y())
}

#[test]
fn the_navigation_grid_steers_a_talk_retry_off_blocked_cells() {
    // Arrange
    let open = retry_end(&[]);
    let cell = (open.0.div_euclid(64), open.1.div_euclid(32));

    // Act
    let steered = retry_end(&[cell]);

    // Assert
    assert_ne!(steered, open);
    assert_ne!((steered.0.div_euclid(64), steered.1.div_euclid(32)), cell);
}

#[test]
fn the_packaged_hangzhou_table_walks_to_the_live_ambassador() {
    // Arrange: the shipped 杭州城 navigation file and the live 活动大使 (the
    // renamed 游戏推广员) the server shows. Its placement name must match the
    // live NPC, or 前往并对话 ends with 附近没有看到游戏推广员.
    const AMBASSADOR: Placed = Placed {
        id: "entity/npc-spawn/华东/杭州城/370",
        name: "活动大使",
        x: 10_139,
        y: 10_201,
    };
    let mut client = in_world(&[AMBASSADOR], &[]);
    let file = crate::game::map_files::map_asset_path(MAP).expect("packaged 杭州城");
    let digest = std::fs::read(std::path::Path::new(env!("OUT_DIR")).join(file))
        .expect("read the built navigation file");
    client.on_map_digest(&digest);
    let rows = crate::projection::project_app(&client)
        .play
        .unwrap()
        .navigation
        .map_npcs;
    let index = rows
        .iter()
        .position(|row| row.name == "活动大使")
        .expect("查找NPC lists 活动大使");

    // Act
    game(
        &mut client,
        GameEvent::TravelToMapNpc {
            index: index as u32,
            talk: true,
        },
    );
    let frames = drain(&mut client);

    // Assert
    assert!(rows.iter().all(|row| row.name != "游戏推广员"));
    let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frames[0]).unwrap();
    let request = wrapper.msg_as_c2s_path_request().expect("path request");
    assert_eq!(
        (request.end().unwrap().x(), request.end().unwrap().y()),
        (10_139, 10_201)
    );
    assert_eq!(notices(&client), ["正在前往 活动大使（寻路中）…"]);
}

const FAR: Placed = Placed {
    id: "npc-2",
    name: "杂货商",
    x: 2_400,
    y: 1_000,
};

/// Walk to the shop keeper with every checkpoint accepted; the world
/// placement stays at the spawn point (1000, 1000). Returns the last
/// reported checkpoint x.
fn walked_with_accepted_checkpoints(client: &mut WebClient) -> u16 {
    game(client, GameEvent::TalkToNearby { index: 0 });
    drain(client);
    client.on_message(&path_reply(1, (1_400, 1_000), &[(1_208, 1_000)]));
    let mut last_move = None;
    for step in 1..=40 {
        client.tick(step * 40);
        for frame in drain(client) {
            let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(&frame).unwrap();
            if let Some(step) = wrapper.msg_as_c2s_move() {
                last_move = Some((step.dest_x(), step.dest_y()));
                client.on_message(&move_result(step.dest_x(), step.dest_y(), true));
            }
        }
    }
    let (end_x, _) = last_move.expect("the walk reported a checkpoint");
    assert!(end_x > 1_100, "walk ended at {end_x}");
    end_x
}

fn next_path_start(client: &mut WebClient) -> i32 {
    game(client, GameEvent::TalkToNearby { index: 1 });
    drain(client)
        .iter()
        .find_map(|frame| {
            let wrapper = flatbuffers::size_prefixed_root::<p::C2sWrapper>(frame).unwrap();
            wrapper
                .msg_as_c2s_path_request()
                .map(|request| request.start().unwrap().x())
        })
        .expect("path request for the second NPC")
}

#[test]
fn a_walk_with_accepted_checkpoints_is_not_snapped_back_by_later_frames() {
    // Arrange
    let mut client = in_world(&[NPC, FAR], &[]);
    let end_x = walked_with_accepted_checkpoints(&mut client);
    // An unrelated world frame re-runs the placement observation.
    client.on_message(&crate::testing::chat(p::Channel::System, "", "公告"));
    drain(&mut client);

    // Act
    let start = next_path_start(&mut client);

    // Assert: the next route starts where the accepted walk ended.
    assert_eq!(start, i32::from(end_x));
}

#[test]
fn an_enter_map_back_to_the_walk_start_is_adopted() {
    // Arrange
    let mut client = in_world(&[NPC, FAR], &[]);
    walked_with_accepted_checkpoints(&mut client);

    // Act: a same-map teleport lands exactly on the stale world point.
    client.on_message(&crate::testing::enter_map(MAP, 1_000, 1_000));
    drain(&mut client);

    // Assert
    assert_eq!(client.game.navigator.position(), (1_000.0, 1_000.0));
}

#[test]
fn blocked_navigation_publishes_the_reason_immediately() {
    let mut client = in_world(&[NPC], &[]);
    client.on_message(&crate::testing::assistant_snapshot(true));
    let before = client.revision();
    game(&mut client, GameEvent::TalkToNearby { index: 0 });
    assert_eq!(notices(&client), ["挂机中，请先停止挂机再前往"]);
    assert_ne!(before, client.revision());
}

#[test]
fn skill_resync_replaces_prediction_only_on_its_own_map() {
    use xlqy_wire::{MoveAck, MoveAckKind, MovePoint, MoveRejectReason, S2cKind};
    let mut client = in_world(&[NPC, FAR], &[]);
    let end = walked_with_accepted_checkpoints(&mut client);
    let placement = |map: &str| S2cKind::MoveAck(MoveAck {
        acked_client_move_seq: 0,
        server_move_seq: 0,
        server_time_ms: 123,
        map_id: map.into(),
        kind: MoveAckKind::Resync,
        reason: MoveRejectReason::None,
        position: MovePoint { x: 1000, y: 1000 },
        direction: 0,
        speed: 4,
    });
    client.receive_frame(placement("旧地图"));
    assert_eq!(client.game.navigator.position().0, f32::from(end));
    client.receive_frame(placement(MAP));
    assert_eq!(client.game.navigator.position(), (1000.0, 1000.0));
}
