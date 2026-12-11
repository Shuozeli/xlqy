use super::*;
use xlqy3_shared::models::{SkillCommandKind, SkillEntry};

async fn fixture_with_key() -> NormalCommands {
    let mut port = fixture();
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let id = "道家/符术/001";
    let template = catalogue.get_by_id(id).expect("selected source skill");
    port.player.skills.push(SkillEntry {
        skill_id: id.into(),
        name: template.name.clone(),
        level: 1,
        exp: 0,
        cooldown_ticks: 0,
    });
    port.player.quick_skill_ids[0] = id.into();
    port.world.lease().await.data_mut().skills = catalogue;
    port
}

async fn manual_command(port: &mut NormalCommands, kind: SkillCommandKind, slot: u8) {
    let mut visibility = SessionVisibility::new(
        &port.player.name,
        &port.player.location.map,
        port.player.location.x,
        port.player.location.y,
        &[],
    );
    crate::session::world_job::publish(&port.world, &port.player).await;
    session::handle_msg_inner(
        C2sMsg::SkillCommand {
            kind,
            skill_id: "道家/符术/001".into(),
            slot,
        },
        session::CommandOrigin::Client,
        &mut port.player,
        &port.world,
        &mut port.response,
        &mut None,
        &mut visibility,
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &mut Vec::new(),
        &HashMap::new(),
        &HashSet::new(),
        &mut Vec::new(),
    )
    .await
    .unwrap();
}

#[tokio::test]
async fn real_client_quick_assignment_preserves_running_assistant_and_broadcasts_f10() {
    // Arrange
    let mut port = fixture_with_key().await;
    let revision = port.world.lease().await.assistant_runtimes[&port.player.name].revision;
    // Act
    manual_command(&mut port, SkillCommandKind::AssignQuick, 9).await;
    // Assert
    assert!(port.player.quick_skill_ids[0].is_empty());
    assert_eq!(port.player.quick_skill_ids[9], "道家/符术/001");
    let world = port.world.lease().await;
    let runtime = &world.assistant_runtimes[&port.player.name];
    assert_eq!(runtime.revision, revision);
    assert_ne!(runtime.phase, crate::assistant::Phase::Idle);
    let observed = crate::assistant::observe_world(&port.player, &world);
    assert_eq!(observed.player.quick_skill_ids, port.player.quick_skill_ids);
    assert!(messages(&port.response)
        .iter()
        .any(|message| matches!(message,
        S2cMsg::SkillList { quick_skill_ids, .. } if quick_skill_ids[9] == "道家/符术/001")));
}

#[tokio::test]
async fn real_client_quick_clear_does_not_stop_the_assistant() {
    // Arrange
    let mut port = fixture_with_key().await;
    let revision = port.world.lease().await.assistant_runtimes[&port.player.name].revision;
    // Act
    manual_command(&mut port, SkillCommandKind::ClearQuick, 0).await;
    // Assert
    assert!(port.player.quick_skill_ids.iter().all(String::is_empty));
    let world = port.world.lease().await;
    assert_eq!(
        world.assistant_runtimes[&port.player.name].revision,
        revision
    );
    assert_ne!(
        world.assistant_runtimes[&port.player.name].phase,
        crate::assistant::Phase::Idle
    );
}

#[test]
fn source_skill_upgrade_preserves_the_assistant() {
    // Arrange: the source right-click skill-point operation.
    let message = C2sMsg::SkillCommand {
        kind: SkillCommandKind::Upgrade,
        skill_id: "skill".into(),
        slot: 0,
    };
    // Act
    let takeover = crate::assistant::is_manual_override_command(&message);
    // Assert
    assert!(!takeover);
}

#[test]
fn malformed_skill_command_does_not_trigger_an_unproven_stop() {
    // Arrange: Unspecified is not a source action and will be rejected by the
    // command handler; it must not revoke a run before that validation.
    let message = C2sMsg::SkillCommand {
        kind: SkillCommandKind::Unspecified,
        skill_id: String::new(),
        slot: u8::MAX,
    };
    // Act
    let takeover = crate::assistant::is_manual_override_command(&message);
    // Assert
    assert!(!takeover);
}
