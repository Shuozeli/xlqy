use super::*;
use crate::assistant::{Phase, Runtime};
use crate::world::{ActiveCharacterSession, World};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::Mutex;
use xlqy3_shared::models::AssistantNamedCount;

fn world() -> World {
    World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    )
}

fn player() -> PlayerState {
    let mut player = PlayerState {
        name: "持久统计".into(),
        ..Default::default()
    };
    player.assistant_profile.config_revision = 4;
    let saved = &mut player.assistant_profile.statistics.counters;
    saved.sequence = 9;
    saved.running_ms = 81_000;
    saved.kills = 3;
    saved.experience = 48;
    saved.named_items = vec![AssistantNamedCount {
        name: "试炼石".into(),
        amount: 2,
    }];
    player
}

#[test]
fn assistant_disconnect_save_captures_live_counters_not_stale_presentation() {
    // Arrange
    let mut world = world();
    let player = player();
    let mut runtime = restored_assistant_runtime(&player);
    runtime.statistics.kills = 8;
    runtime.statistics.running_ms = 91_000;
    runtime.phase = Phase::Searching;
    runtime.run_id = 33;
    runtime.pending_action_id = Some(4);
    assert_eq!(runtime.presented_statistics().kills, 3);
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    // Act
    let saved = player_for_disconnect_save(&world, &player);
    // Assert
    assert_eq!(saved.assistant_profile.statistics.counters.kills, 8);
    assert_eq!(
        saved.assistant_profile.statistics.counters.running_ms,
        91_000
    );
    assert_eq!(saved.assistant_profile.config_revision, 4);
    assert_eq!(player.assistant_profile.statistics.counters.kills, 3);
    assert_eq!(world.assistant_runtimes[&player.name].run_id, 33);
    assert_eq!(
        world.assistant_runtimes[&player.name].pending_action_id,
        Some(4)
    );
}

#[test]
fn assistant_relogin_restores_only_counters_into_idle_runtime() {
    // Arrange
    let player = player();
    // Act
    let runtime = restored_assistant_runtime(&player);
    // Assert
    assert_eq!(runtime.phase, Phase::Idle);
    assert_eq!(runtime.run_id, 0);
    assert_eq!(runtime.revision, 0);
    assert!(runtime.target.is_none());
    assert!(runtime.pending_navigation_id.is_none());
    assert!(runtime.pending_action_id.is_none());
    assert_eq!(
        runtime.export_statistics(),
        player.assistant_profile.statistics.counters
    );
    assert_eq!(
        runtime.presented_statistics(),
        &player.assistant_profile.statistics.counters
    );
}

#[test]
fn assistant_snapshot_without_live_runtime_preserves_durable_counters() {
    // Arrange
    let world = world();
    let player = player();
    // Act
    let saved = world.player_with_assistant_statistics(&player);
    // Assert
    assert_eq!(saved.assistant_profile, player.assistant_profile);
}

#[test]
fn stale_or_wrong_account_disconnect_is_rejected_before_storage_access() {
    for (account, token) in [("owner", "stale"), ("other", "current")] {
        // Arrange
        let mut world = world();
        let player = player();
        world.character_sessions.insert(
            player.name.clone(),
            ActiveCharacterSession {
                account: "owner".into(),
                token: "current".into(),
                screen_fade: Default::default(),
                dialogue_selection: 0,
                takeover: Default::default(),
                locale: Default::default(),
            },
        );
        let mut current = Runtime::default();
        current.statistics.kills = 77;
        let mut online = player.clone();
        crate::inventory::record_source_item_receipt(&mut online.inventory, "试炼石", 7);
        world.online.insert(player.name.clone(), online);
        world
            .assistant_runtimes
            .insert(player.name.clone(), current);
        // Act: invalid URI makes accidental database access detectable.
        let result = save_connected_player_on_disconnect(
            &mut world,
            "not-a-storage-uri",
            account,
            token,
            0,
            &player,
        );
        // Assert
        assert_eq!(
            result.unwrap_err().to_string(),
            "disconnect save session owner mismatch"
        );
        assert_eq!(world.assistant_runtimes[&player.name].statistics.kills, 77);
        assert_eq!(world.character_sessions[&player.name].token, "current");
        assert_eq!(
            world.online[&player.name]
                .inventory
                .source_item_receipts
                .len(),
            1
        );
    }
}

#[tokio::test]
async fn all_transport_shared_admission_restores_saved_assistant_statistics() {
    // Arrange
    let world = Arc::new(Mutex::new(world()));
    let player = player();
    // Act
    let token = crate::session::register_online_player(&world, "owner", &player)
        .await
        .unwrap();
    // Assert
    let world = world.lock().await;
    let runtime = &world.assistant_runtimes[&player.name];
    assert_eq!(runtime.phase, Phase::Idle);
    assert_eq!(
        runtime.export_statistics(),
        player.assistant_profile.statistics.counters
    );
    assert_eq!(world.character_sessions[&player.name].token, token);
}

#[tokio::test]
async fn rejected_duplicate_admission_cannot_reset_current_statistics() {
    // Arrange
    let world = Arc::new(Mutex::new(world()));
    let player = player();
    crate::session::register_online_player(&world, "owner", &player)
        .await
        .unwrap();
    world
        .lock()
        .await
        .assistant_runtimes
        .get_mut(&player.name)
        .unwrap()
        .statistics
        .kills = 77;
    // Act
    let result = crate::session::register_online_player(&world, "owner", &player).await;
    // Assert
    assert!(result.is_err());
    assert_eq!(
        world.lock().await.assistant_runtimes[&player.name]
            .statistics
            .kills,
        77
    );
}

#[tokio::test]
async fn failed_disconnect_save_still_releases_admission_for_immediate_reconnect() {
    // Arrange
    let world = Arc::new(Mutex::new(world()));
    let player = player();
    let first_token = crate::session::register_online_player(&world, "owner", &player)
        .await
        .unwrap();

    // Act
    let save_result = crate::session::save_and_unregister_online_player(
        &world,
        "not-a-storage-uri",
        "owner",
        &first_token,
        0,
        &player,
    )
    .await;
    let second_token = crate::session::register_online_player(&world, "owner", &player)
        .await
        .unwrap();

    // Assert
    assert!(save_result.is_err());
    assert_ne!(first_token, second_token);
    let world = world.lock().await;
    assert_eq!(world.character_sessions[&player.name].token, second_token);
    assert_eq!(world.character_sessions[&player.name].account, "owner");
}

#[test]
fn login_reads_the_level_rank_table_and_unranked_players_get_zero() {
    // Arrange
    let mut world = world();
    world.source_level_ranks.insert("持久统计".into(), 3);
    let mut ranked = player();
    ranked.rank = 0;
    let mut unranked = PlayerState {
        name: "无名".into(),
        rank: 42,
        ..Default::default()
    };
    let now = world.simulation_clock.now();

    // Act
    restore_player_for_session(&world, &mut ranked, now);
    restore_player_for_session(&world, &mut unranked, now);

    // Assert
    assert_eq!((ranked.rank, unranked.rank), (3, 0));
}

#[test]
fn login_repairs_a_living_character_saved_with_zero_life() {
    // Arrange: a save left alive at 0 life by the source return-to-city quirk.
    let world = world();
    let mut stuck = player();
    stuck.dead = false;
    stuck.life = 0;
    let now = world.simulation_clock.now();

    // Act
    restore_player_for_session(&world, &mut stuck, now);

    // Assert
    let life_max = crate::effects::effective_player_stats(&stuck, &world.skills).life_max;
    assert!(stuck.life > 0);
    assert_eq!(stuck.life, crate::death::revive_life_floor(life_max));
}

#[test]
fn login_keeps_positive_life_unchanged() {
    // Arrange
    let world = world();
    let mut hurt = player();
    hurt.life = 1;
    let now = world.simulation_clock.now();

    // Act
    restore_player_for_session(&world, &mut hurt, now);

    // Assert
    assert_eq!(hurt.life, 1);
}
