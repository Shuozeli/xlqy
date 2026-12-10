use super::*;
use crate::assistant::{CombatPreparation, Config, Intent, StopReason};
use xlqy3_shared::models::{
    EntityInteraction, EntityKind, NpcTemplate, Profession, SkillEntry,
    StoredAssistantActivityConfig, StoredAssistantActivityKind, StoredAssistantConfig,
    StoredAssistantSkillSlot,
};

async fn configured_port() -> (NormalCommands, CombatPreparation) {
    let port = fixture();
    let mut world = port.world.lease().await;
    world.data_mut().npc_templates.insert(
        "preparation-enemy".into(),
        NpcTemplate {
            template_id: "preparation-enemy".into(),
            name: "准备流程测试怪".into(),
            entity_kind: EntityKind::Enemy,
            interaction: EntityInteraction::PassiveAttack,
            source_action: 1,
            life_max: 100,
            ..NpcTemplate::default()
        }
        .into(),
    );
    world.spawn_map(
        &port.player.location.map,
        &[("preparation-enemy".into(), 1, 110, 100)],
    );
    // Deliberately absent from the catalogue: after successful preparation it
    // reaches the source's pursuit fallback, not a fabricated successful cast.
    let stored = StoredAssistantConfig {
        activities: vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Combat,
            enabled: true,
            ..Default::default()
        }],
        attack_skills: vec![StoredAssistantSkillSlot {
            quick_slot: Some(0),
            min_interval_ms: 60_000,
            ..Default::default()
        }],
        ..Default::default()
    };
    world
        .assistant_runtimes
        .get_mut(&port.player.name)
        .unwrap()
        .update_config(Config::try_from(&stored).unwrap())
        .unwrap();
    let observation = crate::assistant::observe_world(&port.player, &world);
    assert_eq!(observation.targets.len(), 1);
    let now = world.simulation_clock.unix_time_ms();
    let intents = world
        .assistant_runtimes
        .get_mut(&port.player.name)
        .unwrap()
        .tick(
            now,
            &observation.player,
            &observation.targets,
            &observation.skills,
        );
    let [Intent::PrepareCombat { token }] = intents.as_slice() else {
        panic!("preparation must precede selection: {intents:?}")
    };
    let token = token.clone();
    drop(world);
    (port, token)
}

#[tokio::test]
async fn assistant_combat_bridge_stands_and_dismounts_before_attempting_skill_selection() {
    // Arrange
    let (mut port, token) = configured_port().await;
    let world = port.world.clone();
    // Act
    let followups = super::super::prepare_combat(&mut port, &world, &token)
        .await
        .unwrap();
    // Assert: real normal handlers succeed before the missing-key pursuit fallback.
    assert_eq!(port.commands, ["stand", "dismount"]);
    assert!(!port.player.is_mounted());
    assert!(super::super::is_ready(&port.player));
    assert!(matches!(
        followups.as_slice(),
        [Intent::NavigateToEntity {
            desired_range_x: 0,
            desired_range_y: 0,
            ..
        }]
    ));
    assert!(!world.lease().await.assistant_runtimes[&port.player.name]
        .accepts_combat_preparation(&token));
}

#[tokio::test]
async fn assistant_combat_bridge_preserves_normal_dismount_rejection_and_pursues() {
    // Arrange
    let (mut port, token) = configured_port().await;
    let world = port.world.clone();
    port.player.conn.last_mount_toggle = Some(world.lease().await.simulation_clock.now());
    // Act
    let followups = super::super::prepare_combat(&mut port, &world, &token)
        .await
        .unwrap();
    // Assert: do not report NoUsableSkill or spend its interval before dismount.
    assert_eq!(port.commands, ["stand", "dismount"]);
    assert!(port.player.is_mounted());
    assert!(matches!(
        followups.as_slice(),
        [Intent::NavigateToEntity {
            desired_range_x: 0,
            desired_range_y: 0,
            ..
        }]
    ));
    assert!(messages(&port.response)
        .iter()
        .any(|message| matches!(message,
        S2cMsg::Chat { text, .. } if text == "上下坐骑过于频繁")));
}

#[tokio::test]
async fn assistant_combat_bridge_does_not_execute_commands_for_a_stale_run() {
    // Arrange
    let (mut port, token) = configured_port().await;
    let world = port.world.clone();
    world
        .lease()
        .await
        .assistant_runtimes
        .get_mut(&port.player.name)
        .unwrap()
        .stop(StopReason::UserRequested);
    // Act
    let followups = super::super::prepare_combat(&mut port, &world, &token)
        .await
        .unwrap();
    // Assert
    assert!(followups.is_empty());
    assert!(port.commands.is_empty());
    assert!(port.player.is_mounted());
}

#[tokio::test]
async fn assistant_combat_bridge_map_change_releases_preparation_without_commands() {
    // Arrange
    let (mut port, token) = configured_port().await;
    let world = port.world.clone();
    port.player.location.map = "另一张地图".into();
    // Act
    let followups = super::super::prepare_combat(&mut port, &world, &token)
        .await
        .unwrap();
    // Assert
    assert!(followups.is_empty());
    assert!(port.commands.is_empty());
    let world = world.lease().await;
    let runtime = &world.assistant_runtimes[&port.player.name];
    assert!(runtime.target.is_none());
    assert!(!runtime.accepts_combat_preparation(&token));
}

#[tokio::test]
async fn mounted_due_support_dismount_refusal_pursues_enemy_in_the_same_callback() {
    // Arrange: a ready self-support key, a visible enemy, and a real mount
    // toggle cooldown. The source reaches AutoAttack after AutoSkill fails.
    let mut port = fixture();
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = crate::skills::SkillCatalogue::load_required(&data).unwrap();
    let support_id = "道家/剑术/003";
    let support = catalogue.get_by_id(support_id).unwrap();
    port.player.profile.profession = Profession::Taoist;
    port.player.progress.level = 80;
    port.player.pools.mana = 1_000;
    port.player.derived.mana_max = 1_000;
    port.player.skills.push(SkillEntry {
        skill_id: support_id.into(),
        name: support.name.clone(),
        level: 1,
        ..Default::default()
    });
    port.player.quick_skill_ids[0] = support_id.into();
    let (enemy_id, visible_npcs) = {
        let mut world = port.world.lease().await;
        world.data_mut().skills = catalogue;
        world.data_mut().npc_templates.insert(
            "support-fallthrough-enemy".into(),
            NpcTemplate {
                template_id: "support-fallthrough-enemy".into(),
                name: "辅助失败追击怪".into(),
                entity_kind: EntityKind::Enemy,
                interaction: EntityInteraction::PassiveAttack,
                source_action: 1,
                life_max: 100,
                ..NpcTemplate::default()
            }
            .into(),
        );
        world.spawn_map(
            &port.player.location.map,
            &[("support-fallthrough-enemy".into(), 1, 240, 100)],
        );
        world
            .assistant_runtimes
            .get_mut(&port.player.name)
            .unwrap()
            .update_config(
                Config::try_from(&StoredAssistantConfig {
                    activities: vec![StoredAssistantActivityConfig {
                        kind: StoredAssistantActivityKind::Combat,
                        enabled: true,
                        ..Default::default()
                    }],
                    support_skills: vec![StoredAssistantSkillSlot {
                        quick_slot: Some(0),
                        min_interval_ms: 0,
                        ..Default::default()
                    }],
                    ..Default::default()
                })
                .unwrap(),
            )
            .unwrap();
        world
            .online
            .insert(port.player.name.clone(), port.player.clone());
        let npcs = world.maps[&port.player.location.map].visible_npcs_in(&crate::world::ClientView::player_centred(port.player.location.x, port.player.location.y));
        (world.maps[&port.player.location.map].npcs[0].id.clone(), npcs)
    };
    let mut visibility = SessionVisibility::new(
        &port.player.name,
        &port.player.location.map,
        port.player.location.x,
        port.player.location.y,
        &visible_npcs,
    );
    let mut revision = 0;
    let mut response = crate::session::Out::new();
    {
        let world = port.world.lease().await;
        let observed = session::assistant_pickup::observe(&port.player, &world, &visibility);
        assert!(observed
            .targets
            .iter()
            .any(|target| target.entity_id == enemy_id));
        assert!(observed.skills.iter().any(|skill| {
            skill.skill_id == support_id
                && skill.active_castable
                && skill.ready
                && skill.resources_available
        }));
    }
    // Establish the connection's MainLoop epoch before the due callback.
    crate::session::world_job::publish(&port.world, &port.player).await;
    session::handle_assistant_tick(
        "support-fallthrough-test",
        &mut revision,
        &mut port.player,
        &port.world,
        "invalid://no-storage-in-this-test",
        &mut crate::session::Out::new(),
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();
    {
        let mut world = port.world.lease().await;
        world
            .simulation_clock
            .advance(std::time::Duration::from_secs(1))
            .unwrap();
        port.player.conn.last_mount_toggle = Some(world.simulation_clock.now());
        world
            .online
            .insert(port.player.name.clone(), port.player.clone());
    }

    // Act: execute one admitted MainLoop through the real session adapter.
    crate::session::world_job::publish(&port.world, &port.player).await;
    session::handle_assistant_tick(
        "support-fallthrough-test",
        &mut revision,
        &mut port.player,
        &port.world,
        "invalid://no-storage-in-this-test",
        &mut response,
        &mut None,
        &mut visibility,
    )
    .await
    .unwrap();

    // Assert: GetDownMount refused both attempts, but AutoAttack still drove
    // the visible enemy without waiting for another one-second callback.
    let replies = messages(&response);
    assert!(port.player.is_mounted());
    assert!(port.player.cast.pending_skill_cast.is_none());
    let world = port.world.lease().await;
    let runtime = &world.assistant_runtimes[&port.player.name];
    assert_eq!(
        runtime.target.as_ref().map(|target| &target.entity_id),
        Some(&enemy_id)
    );
    assert!(runtime.pending_action_id.is_none());
    assert!(
        runtime.pending_navigation_id.is_some(),
        "same callback must issue DoRun"
    );
    assert_eq!(runtime.phase, crate::assistant::Phase::Pursuing);
    assert!(world.assistant_navigations.contains_key(&port.player.name));
    assert_eq!(
        replies
            .iter()
            .filter(|message| matches!(message,
                S2cMsg::Chat { text, .. } if text == "上下坐骑过于频繁"))
            .count(),
        2,
        "AutoSkill and AutoAttack each attempt GetDownMount"
    );
}
