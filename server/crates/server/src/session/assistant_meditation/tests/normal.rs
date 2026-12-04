//! Real ordinary handler integration, not production MainLoop/browser E2E.
use super::super::pose::{execute, Port, PoseRequest, ResultState};
use crate::{
    session,
    world::{SessionVisibility, SharedWorld, World},
};
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use xlqy3_shared::models::*;

struct NormalPort {
    player: PlayerState,
    world: SharedWorld,
    sent: Vec<C2sMsg>,
    response: crate::session::Out,
}

impl Port for NormalPort {
    fn player(&self) -> &PlayerState {
        &self.player
    }
    async fn execute(&mut self, command: C2sMsg) -> anyhow::Result<()> {
        self.sent.push(command.clone());
        let mut visibility = SessionVisibility::new(
            &self.player.name,
            &self.player.map,
            self.player.x,
            self.player.y,
            &[],
        );
        crate::session::world_job::publish(&self.world, &self.player).await;
        session::handle_msg_inner(
            command,
            session::CommandOrigin::Assistant,
            &mut self.player,
            &self.world,
            &mut self.response,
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
    }
}

fn fixture(mounted: bool) -> NormalPort {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mounts = crate::mounts::MountCatalogue::load(&data).unwrap();
    let mut player = PlayerState {
        name: "打坐动作测试".into(),
        map: "测试地图".into(),
        x: 100,
        y: 100,
        life: 10,
        life_max: 100,
        thew: 20,
        thew_max: 100,
        mana: 30,
        mana_max: 100,
        body: 50,
        strength: 50,
        soul: 50,
        mount_active: mounted,
        entity_state: EntityState::Stand,
        ..Default::default()
    };
    if mounted {
        player.inventory.equip[8] = Some(ItemSlot {
            name: "浮云".into(),
            kind: 7,
            quantity: 1,
            ..Default::default()
        });
        mounts.synchronize_player(&mut player);
        assert!(player.is_mounted());
    }
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(&player.map, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        mounts,
    );
    world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    world.simulation_clock.pause().unwrap();
    world.online.insert(player.name.clone(), player.clone());
    world.maps.insert(
        player.map.clone(),
        crate::world::MapInstance::new(player.map.clone()),
    );
    let mut runtime = crate::assistant::Runtime::default();
    runtime
        .start_at(
            7,
            0,
            crate::assistant::Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            1_000_000,
        )
        .unwrap();
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    NormalPort {
        player,
        world: Arc::new(tokio::sync::Mutex::new(world)),
        sent: vec![],
        response: crate::session::Out::new(),
    }
}

#[tokio::test]
async fn normal_sit_updates_player_and_online_pose_and_broadcasts_without_healing() {
    // Arrange
    let mut port = fixture(false);
    let mut receiver = port.world.lock().await.maps[&port.player.map].subscribe();
    let before = (port.player.life, port.player.thew, port.player.mana);
    // Act
    let result = execute(&mut port, PoseRequest::Sit).await.unwrap();
    // Assert
    assert_eq!(result, ResultState::Confirmed);
    assert_eq!(port.player.entity_state, EntityState::Sit);
    assert_eq!(
        (port.player.life, port.player.thew, port.player.mana),
        before
    );
    assert!(matches!(port.sent.as_slice(), [C2sMsg::Sit]));
    let world = port.world.lock().await;
    assert_eq!(
        world.online[&port.player.name].entity_state,
        EntityState::Sit
    );
    assert_ne!(
        world.assistant_runtimes[&port.player.name].phase,
        crate::assistant::Phase::Idle
    );
    let mut saw_sit = false;
    while let Ok(message) = receiver.try_recv() {
        if matches!(message, S2cMsg::PlayerSit { id } if id == crate::world::player_entity_id(&port.player.name))
        {
            saw_sit = true;
        }
    }
    assert!(
        saw_sit,
        "ordinary source PlayerSit broadcast must be preserved"
    );
}

#[tokio::test]
async fn source_recovery_runs_after_the_normal_sit_and_not_before() {
    // Arrange: ordinary Sit is part of arranging the recovery state.
    let mut port = fixture(false);
    execute(&mut port, PoseRequest::Sit).await.unwrap();
    let before = (port.player.life, port.player.thew, port.player.mana);
    // Act
    let result = crate::effects::tick_player_effects(
        &mut port.player,
        &crate::skills::SkillCatalogue::default(),
        1,
    );
    // Assert: 2% of each 100 maximum, no injected healing or rewritten pools.
    assert_eq!(
        (result.life_added, result.thew_added, result.mana_added),
        (2, 2, 2)
    );
    assert_eq!(
        (port.player.life, port.player.thew, port.player.mana),
        (before.0 + 2, before.1 + 2, before.2 + 2)
    );
}

#[tokio::test]
async fn normal_dismount_cooldown_rejection_preserves_mount_and_failure_message() {
    // Arrange
    let mut port = fixture(true);
    port.player.last_mount_toggle = Some(port.world.lock().await.simulation_clock.now());
    // Act
    let result = execute(&mut port, PoseRequest::Dismount).await.unwrap();
    // Assert
    assert_eq!(result, ResultState::NotConfirmed);
    assert!(port.player.is_mounted());
    assert!(matches!(
        port.sent.as_slice(),
        [C2sMsg::SetMount { mounted: false }]
    ));
    let saw_failure = crate::session::outgoing::game_messages(&port.response)
        .into_iter()
        .any(|message| matches!(message, S2cMsg::Chat { text, .. } if text == "上下坐骑过于频繁"));
    assert!(saw_failure);
}

#[tokio::test]
async fn real_dismount_does_not_collapse_confirmation_and_sit_into_one_request() {
    // Arrange
    let mut port = fixture(true);
    // Act
    let result = execute(&mut port, PoseRequest::Dismount).await.unwrap();
    // Assert
    assert_eq!(result, ResultState::Confirmed);
    assert!(!port.player.is_mounted());
    assert_ne!(port.player.entity_state, EntityState::Sit);
    assert!(matches!(
        port.sent.as_slice(),
        [C2sMsg::SetMount { mounted: false }]
    ));
    assert!(port.player.last_mount_toggle.is_some());
}

#[tokio::test]
async fn explicit_normal_stand_interrupts_sitting_recovery() {
    // Arrange
    let mut port = fixture(false);
    execute(&mut port, PoseRequest::Sit).await.unwrap();
    execute(&mut port, PoseRequest::Stand).await.unwrap();
    let before = (port.player.life, port.player.thew, port.player.mana);
    // Act
    let result = crate::effects::tick_player_effects(
        &mut port.player,
        &crate::skills::SkillCatalogue::default(),
        1,
    );
    // Assert
    assert_eq!(
        (result.life_added, result.thew_added, result.mana_added),
        (0, 0, 0)
    );
    assert_eq!(
        (port.player.life, port.player.thew, port.player.mana),
        before
    );
    assert_eq!(port.player.entity_state, EntityState::Stand);
}

#[tokio::test]
async fn source_policy_normal_handler_and_recovery_finish_without_forcing_stand() {
    use crate::assistant::meditation::{self, Command, State};
    // Arrange: explicit no-threat/no-escape fixture. This composes the source
    // policy and real handlers; it does NOT claim the production scheduler runs.
    let mut port = fixture(false);
    let mut config = xlqy3_shared::assistant_meditation::Config::default();
    config.enabled = true;
    config.life.enabled = true;
    config.life.threshold_percent = 20;
    let mut state = State::Normal;
    let mut entered_without_sit = false;
    let mut finished = false;
    // Act: successive admitted source callbacks; normal effects own all healing.
    for callback in 0..80 {
        let actor = {
            let world = port.world.lock().await;
            meditation::observe(
                &port.player,
                &world.data.items,
                &world.data.skills,
                &[],
                true,
                false,
            )
        };
        let outcome = meditation::step(state, &config, &actor);
        if callback == 0 {
            entered_without_sit = outcome.state == State::Sitting && outcome.commands.is_empty();
        }
        state = outcome.state;
        for command in outcome.commands {
            let request = match command {
                Command::Stand => PoseRequest::Stand,
                Command::Dismount => PoseRequest::Dismount,
                Command::Sit => PoseRequest::Sit,
                Command::RandomMove { .. } => panic!("fixture has no chasing NPC"),
            };
            execute(&mut port, request).await.unwrap();
        }
        if callback > 0 && state == State::Normal {
            finished = true;
            break;
        }
        crate::effects::tick_player_effects(
            &mut port.player,
            &crate::skills::SkillCatalogue::default(),
            1,
        );
    }
    // Assert
    assert!(entered_without_sit);
    assert!(
        finished,
        "must finish by actual source recovery, not fixture mutation"
    );
    assert_eq!(
        (port.player.life, port.player.thew, port.player.mana),
        (100, 100, 100)
    );
    assert_eq!(port.player.entity_state, EntityState::Sit);
    assert!(matches!(port.sent.as_slice(), [C2sMsg::Sit]));
}
