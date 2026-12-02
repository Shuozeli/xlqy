//! In-process ordinary command-handler tests. No sockets, storage or preview server.
mod combat_order {
    include!("combat_order_tests.rs");
}
mod quick_keys {
    include!("quick_key_handler_tests.rs");
}
use super::{preparation::Port, prepare};
use crate::{
    session,
    world::{SessionVisibility, SharedWorld, World},
};
use anyhow::Result;
use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};
use xlqy3_shared::{
    encode::decode_s2c,
    models::{C2sMsg, EntityState, ItemSlot, PlayerState, S2cMsg},
};

struct NormalCommands {
    player: PlayerState,
    world: SharedWorld,
    commands: Vec<&'static str>,
    response: Vec<u8>,
    reject_stand: bool,
    fail_on: Option<&'static str>,
}

impl Port for NormalCommands {
    fn player(&self) -> &PlayerState {
        &self.player
    }
    async fn execute(&mut self, command: C2sMsg) -> Result<()> {
        let label = match command {
            C2sMsg::Stand { .. } => "stand",
            C2sMsg::SetMount { mounted: false } => "dismount",
            _ => panic!("unexpected preparation command"),
        };
        self.commands.push(label);
        anyhow::ensure!(self.fail_on != Some(label), "injected command failure");
        if self.reject_stand && label == "stand" {
            return Ok(());
        }
        let mut visibility = SessionVisibility::new(
            &self.player.name,
            &self.player.map,
            self.player.x,
            self.player.y,
            &[],
        );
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

fn fixture() -> NormalCommands {
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mounts = crate::mounts::MountCatalogue::load(&data).unwrap();
    let mut player = PlayerState {
        name: "助手下坐骑测试".into(),
        map: "测试地图".into(),
        x: 100,
        y: 100,
        life: 100,
        life_max: 100,
        mount_active: true,
        entity_state: EntityState::MountedRun,
        move_running: true,
        ..PlayerState::default()
    };
    player.inventory.equip[8] = Some(ItemSlot {
        name: "浮云".into(),
        kind: 7,
        quantity: 1,
        ..ItemSlot::default()
    });
    assert!(mounts.synchronize_player(&mut player));
    assert!(player.is_mounted());
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map(&player.map, 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        mounts,
    );
    world.simulation_clock = crate::simulation_clock::controlled_clock_at(1_000_000);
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
                activities: vec![crate::assistant::ActivityConfig {
                    kind: crate::assistant::ActivityKind::Combat,
                    enabled: true,
                    filter: crate::assistant::TargetFilter::default(),
                }],
                attack_skills: Vec::new(),
                support_skills: Vec::new(),
            },
            1_000_000,
        )
        .unwrap();
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    NormalCommands {
        player,
        world: Arc::new(tokio::sync::Mutex::new(world)),
        commands: Vec::new(),
        response: Vec::new(),
        reject_stand: false,
        fail_on: None,
    }
}

fn messages(bytes: &[u8]) -> Vec<S2cMsg> {
    let mut cursor = 0;
    let mut result = Vec::new();
    while cursor < bytes.len() {
        let size = u32::from_le_bytes(bytes[cursor..cursor + 4].try_into().unwrap()) as usize;
        result.push(decode_s2c(&bytes[cursor..cursor + size + 4]).unwrap());
        cursor += size + 4;
    }
    result
}

#[tokio::test]
async fn assistant_stands_then_dismounts_through_normal_handlers_without_stopping_its_run() {
    // Arrange
    let mut port = fixture();
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(ready);
    assert_eq!(port.commands, ["stand", "dismount"]);
    assert!(!port.player.is_mounted());
    assert!(!port.player.move_running);
    assert_eq!(port.player.entity_state, EntityState::Stand);
    assert!(port.player.last_mount_toggle.is_some());
    let world = port.world.lock().await;
    assert!(!world.online[&port.player.name].is_mounted());
    assert_eq!(world.assistant_runtimes[&port.player.name].run_id, 7);
    assert_ne!(
        world.assistant_runtimes[&port.player.name].phase,
        crate::assistant::Phase::Idle
    );
    assert!(
        !messages(&port.response).is_empty(),
        "normal binary replies must be retained"
    );
}

#[tokio::test]
async fn dismount_cooldown_failure_cannot_be_mistaken_for_cast_readiness() {
    // Arrange
    let mut port = fixture();
    port.player.last_mount_toggle = Some(port.world.lock().await.simulation_clock.now());
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(!ready);
    assert_eq!(port.commands, ["stand", "dismount"]);
    assert!(port.player.is_mounted());
    assert!(messages(&port.response).iter().any(|msg| matches!(msg,
        S2cMsg::Chat { text, .. } if text == "上下坐骑过于频繁")));
}

#[tokio::test]
async fn low_obstacle_keeps_the_mount_and_preserves_the_normal_failure_prompt() {
    // Arrange
    let mut port = fixture();
    port.world.lock().await.passability.insert_test_map(
        &port.player.map,
        64,
        64,
        vec![crate::passability::LOW_OBST; 64 * 64],
    );
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(!ready);
    assert!(port.player.is_mounted());
    assert!(messages(&port.response).iter().any(|msg| matches!(msg,
        S2cMsg::Chat { text, .. } if text == "不能在这里下坐骑")));
}

#[tokio::test]
async fn standing_unmounted_actor_needs_no_preparation_commands() {
    // Arrange
    let mut port = fixture();
    port.player.mount_active = false;
    port.player.entity_state = EntityState::Stand;
    port.player.move_running = false;
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(ready);
    assert!(port.commands.is_empty());
}

#[tokio::test]
async fn rejected_stand_does_not_proceed_to_dismount() {
    // Arrange
    let mut port = fixture();
    port.reject_stand = true;
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(!ready);
    assert_eq!(port.commands, ["stand"]);
    assert!(port.player.is_mounted());
}

#[tokio::test]
async fn command_failures_propagate_without_attempting_later_steps() {
    for (failure, expected) in [
        ("stand", vec!["stand"]),
        ("dismount", vec!["stand", "dismount"]),
    ] {
        // Arrange
        let mut port = fixture();
        port.fail_on = Some(failure);
        // Act
        let result = prepare(&mut port).await;
        // Assert
        assert!(result.is_err());
        assert_eq!(port.commands, expected);
        assert!(port.player.mount_active);
    }
}

#[tokio::test]
async fn dead_actor_cannot_be_stood_up_or_dismounted_by_preparation() {
    // Arrange
    let mut port = fixture();
    port.player.dead = true;
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(!ready);
    assert!(port.commands.is_empty());
}

#[tokio::test]
async fn in_progress_resource_action_is_preserved_without_sending_stand() {
    // Arrange
    let mut port = fixture();
    let resource = xlqy3_shared::models::PendingResourceAction {
        treasure: false,
        interaction: xlqy3_shared::models::EntityInteraction::Gather,
        npc_id: "herb".into(),
        map_id: port.player.map.clone(),
        resource_name: "药草".into(),
        skill_id: "生活/采集".into(),
        target_x: 100,
        target_y: 100,
        ticks_remaining: 5,
    };
    port.player.pending_resource_action = Some(resource.clone());
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(!ready);
    assert!(port.commands.is_empty());
    assert_eq!(port.player.pending_resource_action, Some(resource));
}

#[tokio::test]
async fn cooldown_expiry_allows_later_dismount_using_the_controlled_clock() {
    // Arrange
    let mut port = fixture();
    let clock = port.world.lock().await.simulation_clock.clone();
    port.player.last_mount_toggle = Some(clock.now());
    assert!(!prepare(&mut port).await.unwrap());
    clock.advance(std::time::Duration::from_secs(1)).unwrap();
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(ready);
    assert_eq!(port.commands, ["stand", "dismount", "dismount"]);
    assert!(!port.player.is_mounted());
}

#[tokio::test]
async fn unmounted_basic_attack_is_stopped_without_a_mount_command() {
    // Arrange
    let mut port = fixture();
    port.player.mount_active = false;
    port.player.entity_state = EntityState::Stand;
    port.player.move_running = false;
    port.player.basic_attack_phase = 1;
    // Act
    let ready = prepare(&mut port).await.unwrap();
    // Assert
    assert!(ready);
    assert_eq!(port.commands, ["stand"]);
    assert_eq!(port.player.basic_attack_phase, session::BASIC_ATTACK_IDLE);
}
