//! 离线托管 refusals keep the link and carry a typed rejection, so the
//! client clears its pending logout instead of disconnecting (SYS-01).

use super::*;

fn decode_frames(bytes: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(bytes)
}

fn trust_world(player: &PlayerState) -> SharedWorld {
    let mut world = crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(
        player.location.map.clone(),
        crate::world::MapInstance::new(player.location.map.clone()),
    );
    crate::world::share(world)
}

#[tokio::test]
async fn low_level_trust_request_is_refused_with_a_typed_rejection() {
    // Arrange
    let mut player = PlayerState {
        name: "托管新手".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 10,
            ..Default::default()
        },
        clocks: xlqy3_shared::models::PlayerClocks {
            manage_time_seconds: 3_600,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let world = trust_world(&player);
    let mut revision = 1;
    let mut writer = crate::session::Out::new();

    // Act
    request_trust_manage(
        "trust-account",
        &mut revision,
        &mut player,
        &world,
        "unused-storage",
        &mut writer,
    )
    .await
    .expect("refusal is not an error");

    // Assert
    let frames = decode_frames(&writer);
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::Chat { text, .. } if text == "等级不到20级不能离线托管"
    )));
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::ActionResult {
            kind: ActionKind::TrustManage,
            result: ActionResultKind::Rejected,
            reason,
            ..
        } if reason == TRUST_MANAGE_REFUSED
    )));
    assert!(!player.conn.trust_manage_requested);
    assert_eq!(revision, 1);
}

#[tokio::test]
async fn trust_request_without_time_is_refused_with_a_typed_rejection() {
    // Arrange
    let mut player = PlayerState {
        name: "无托管时间".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "杭州城".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 40,
            ..Default::default()
        },
        clocks: xlqy3_shared::models::PlayerClocks {
            manage_time_seconds: 0,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    let world = trust_world(&player);
    let mut revision = 1;
    let mut writer = crate::session::Out::new();

    // Act
    request_trust_manage(
        "trust-account",
        &mut revision,
        &mut player,
        &world,
        "unused-storage",
        &mut writer,
    )
    .await
    .expect("refusal is not an error");

    // Assert
    let frames = decode_frames(&writer);
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::ActionResult {
            kind: ActionKind::TrustManage,
            result: ActionResultKind::Rejected,
            ..
        }
    )));
    assert!(!player.conn.trust_manage_requested);
}
