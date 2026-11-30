//! 离线托管 refusals keep the link and carry a typed rejection, so the
//! client clears its pending logout instead of disconnecting (SYS-01).

use super::*;
use std::sync::Arc;
use tokio::sync::Mutex;

fn decode_frames(bytes: &[u8]) -> Vec<S2cMsg> {
    let mut frames = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let size = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize + 4;
        frames.push(decode_s2c(&bytes[offset..offset + size]).expect("typed frame"));
        offset += size;
    }
    frames
}

fn trust_world(player: &PlayerState) -> SharedWorld {
    let mut world = crate::world::World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.maps.insert(
        player.map.clone(),
        crate::world::MapInstance::new(player.map.clone()),
    );
    Arc::new(Mutex::new(world))
}

#[tokio::test]
async fn low_level_trust_request_is_refused_with_a_typed_rejection() {
    // Arrange
    let mut player = PlayerState {
        name: "托管新手".into(),
        map: "杭州城".into(),
        level: 10,
        manage_time_seconds: 3_600,
        ..PlayerState::default()
    };
    let world = trust_world(&player);
    let mut revision = 1;
    let mut writer = Vec::new();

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
    assert!(!player.trust_manage_requested);
    assert_eq!(revision, 1);
}

#[tokio::test]
async fn trust_request_without_time_is_refused_with_a_typed_rejection() {
    // Arrange
    let mut player = PlayerState {
        name: "无托管时间".into(),
        map: "杭州城".into(),
        level: 40,
        manage_time_seconds: 0,
        ..PlayerState::default()
    };
    let world = trust_world(&player);
    let mut revision = 1;
    let mut writer = Vec::new();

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
    assert!(!player.trust_manage_requested);
}
