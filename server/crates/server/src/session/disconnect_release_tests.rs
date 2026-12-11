//! A disconnected session releases its transient per-player world state.
//!
//! Long uptimes see thousands of login/logout cycles; anything a session
//! registers and the release path forgets grows for the life of the process.

use crate::world::{MapInstance, SharedWorld, World};
use std::collections::HashMap;
use xlqy3_shared::models::PlayerState;

fn world() -> SharedWorld {
    let mut passability = crate::passability::PassabilityMap::new();
    passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        crate::mounts::MountCatalogue::default(),
    );
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    crate::world::share(world)
}

fn player(index: usize) -> PlayerState {
    PlayerState {
        name: format!("断线释放{index:04}"),
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试地图".into(),
            x: 100,
            y: 100,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            ..Default::default()
        },
        ..PlayerState::default()
    }
}

fn pending_refine() -> crate::equipment_progression::refine::PendingRefine {
    crate::equipment_progression::refine::PendingRefine {
        item_id: 7,
        item_name: "虎影刀".into(),
        base_lines: Vec::new(),
        candidate: Vec::new(),
        lock_mask: 0,
    }
}

/// Sizes of every per-player map the session lifecycle touches.
fn per_player_sizes(world: &World) -> Vec<(&'static str, usize)> {
    vec![
        ("character_sessions", world.owners.linked.len()),
        ("online", world.online.len()),
        ("mailboxes.npc_hits", world.mailboxes.npc_hits.open_count()),
        ("mailboxes.combat", world.mailboxes.combat.open_count()),
        (
            "mailboxes.gold_updates",
            world.mailboxes.gold_updates.open_count(),
        ),
        (
            "mailboxes.remote_recall",
            world.mailboxes.remote_recall.open_count(),
        ),
        (
            "mailboxes.friend_list",
            world.mailboxes.friend_list.open_count(),
        ),
        ("mailboxes.messages", world.mailboxes.messages.open_count()),
        ("assistant_runtimes", world.assistant_runtimes.len()),
        ("task_dialogues", world.task_dialogues.len()),
        (
            "client_script_variables",
            world.client_script_variables.len(),
        ),
        (
            "equipment_upgrade_windows",
            world.equipment_upgrade_windows.len(),
        ),
        (
            "equipment_refine_pending",
            world.equipment_refine_pending.len(),
        ),
    ]
}

#[tokio::test]
async fn a_disconnect_drops_the_open_upgrade_window_and_its_refine_roll() {
    // Arrange: a session that opened 欧冶子's window and rolled a 洗练.
    let world = world();
    let player = player(0);
    let token = crate::session::register_online_player(&world, "release-test", &player)
        .await
        .unwrap();
    {
        let mut world = world.lease().await;
        world
            .equipment_upgrade_windows
            .insert(player.name.clone(), player.location.map.clone());
        world
            .equipment_refine_pending
            .insert(player.name.clone(), pending_refine());
    }

    // Act
    let released =
        crate::session::unregister_online_player(&world, "release-test", &player, &token).await;

    // Assert: the world.rs contract ("a disconnect drops them").
    assert!(released);
    let world = world.lease().await;
    assert!(!world.equipment_upgrade_windows.contains_key(&player.name));
    assert!(!world.equipment_refine_pending.contains_key(&player.name));
}

#[tokio::test]
async fn many_login_logout_cycles_leave_no_per_player_state_behind() {
    // Arrange
    let world = world();

    // Act: 300 distinct sessions log in, open the upgrade window and leave.
    for index in 0..300 {
        let player = player(index);
        let token = crate::session::register_online_player(&world, "release-test", &player)
            .await
            .unwrap();
        world
            .lease()
            .await
            .equipment_upgrade_windows
            .insert(player.name.clone(), player.location.map.clone());
        assert!(
            crate::session::unregister_online_player(&world, "release-test", &player, &token).await
        );
    }

    // Assert
    let world = world.lease().await;
    let leftovers = per_player_sizes(&world)
        .into_iter()
        .filter(|(_, size)| *size > 0)
        .collect::<Vec<_>>();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}
