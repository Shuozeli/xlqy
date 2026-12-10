//! Actual session callbacks: local item deletion must not destroy shared loot.
#![cfg(test)]
use super::*;
use crate::{
    assistant,
    passability::MAP_OBST,
    world::{floor_item_view, MapInstance, World},
};
use xlqy3_shared::models::{FloorItemView, ItemSlot};

#[path = "assistant_pickup_guard_tests.rs"]
mod source_guards;

#[path = "assistant_pickup_multiplayer_tests.rs"]
mod multiplayer;

async fn fixture() -> (PlayerState, SharedWorld, SessionVisibility, FloorItemView) {
    let mut player = PlayerState {
        name: "ArtLocal".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "test".into(),
            x: 96,
            y: 48,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: 100,
            ..Default::default()
        },
        derived: xlqy3_shared::models::DerivedStats {
            life_max: 100,
            speed: 4,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut passability = passability::PassabilityMap::new();
    let mut cells = vec![MAP_OBST; 4096];
    cells[65] = 0; // Enclosed source cell; no path can leave its centre.
    passability.insert_test_map("test", 64, 64, cells);
    let mut world = World::new(
        HashMap::new(),
        Default::default(),
        passability,
        Default::default(),
    );
    world.simulation_clock = engine_clock::controlled_clock_at(1_000_000);
    world.simulation_clock.pause().unwrap();
    let mut map = MapInstance::new("test".into());
    map.drop_item(
        ItemSlot {
            name: "铁矿石".into(),
            quantity: 2,
            ..Default::default()
        },
        396,
        48,
        String::new(),
    );
    let item = floor_item_view(&map.floor_items[0]);
    world.maps.insert("test".into(), map);
    world.online.insert(player.name.clone(), player.clone());
    let mut runtime = assistant::Runtime::default();
    runtime
        .start(
            1,
            0,
            assistant::Config {
                activities: vec![assistant::ActivityConfig {
                    kind: assistant::ActivityKind::Pickup,
                    enabled: true,
                    filter: Default::default(),
                }],
                attack_skills: vec![],
                support_skills: vec![],
            },
        )
        .unwrap();
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    let mut visibility = SessionVisibility::new_with_items(
        &player.name,
        "test",
        crate::world::ClientView::player_centred(player.location.x, player.location.y),
        &[],
        std::slice::from_ref(&item),
    );
    let world = crate::world::share(world);
    // The first session observation initializes the source callback clock;
    // the Act below must run at a subsequent admitted one-second callback.
    let initialized = tick(&mut player, &world, &mut visibility).await;
    assert!(initialized
        .iter()
        .all(|message| matches!(message, S2cMsg::AssistantSnapshot { .. })));
    (player, world, visibility, item)
}

async fn tick(
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &mut SessionVisibility,
) -> Vec<S2cMsg> {
    tick_after(player, world, visibility, Duration::from_secs(1)).await
}

async fn tick_after(
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &mut SessionVisibility,
    elapsed: Duration,
) -> Vec<S2cMsg> {
    crate::session::world_job::publish(world, player).await;
    world
        .lease()
        .await
        .simulation_clock
        .advance(elapsed)
        .unwrap();
    let mut bytes = crate::session::Out::new();
    handle_assistant_tick(
        "art-local",
        &mut 0,
        player,
        world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        visibility,
    )
    .await
    .unwrap();
    crate::session::outgoing::game_messages(&bytes)
}

#[tokio::test]
async fn unreachable_pickup_is_removed_only_from_the_requesting_connection() {
    // Arrange
    let (mut player, world, mut visibility, item) = fixture().await;
    let mut other = SessionVisibility::new_with_items(
        "Other",
        "test",
        crate::world::ClientView::player_centred(player.location.x, player.location.y),
        &[],
        std::slice::from_ref(&item),
    );
    let before = serde_json::to_value(&player.inventory).unwrap();
    let mut broadcasts = world.lease().await.maps["test"].observe();
    // Act
    let frames = tick(&mut player, &world, &mut visibility).await;
    // Assert
    assert!(frames.iter().any(|f| matches!(f, S2cMsg::FloorItem {item: removed, appeared: false} if removed.id == item.id)), "{frames:?}");
    assert_eq!(serde_json::to_value(&player.inventory).unwrap(), before);
    let state = world.lease().await;
    assert_eq!(state.maps["test"].floor_items.len(), 1);
    assert_eq!(state.maps["test"].floor_items[0].item.quantity, 2);
    assert!(
        broadcasts.try_recv().is_err(),
        "local deletion must not broadcast"
    );
    let removed = S2cMsg::FloorItem {
        item,
        appeared: false,
    };
    assert!(visibility
        .filter_map_event(removed.clone(), "test", 96, 48)
        .is_none());
    assert!(other.filter_map_event(removed, "test", 96, 48).is_some());
}

#[tokio::test]
async fn a_locally_deleted_drop_is_not_retried_until_a_new_visibility_introduction() {
    // Arrange
    let (mut player, world, mut visibility, item) = fixture().await;
    tick(&mut player, &world, &mut visibility).await;
    world
        .lease()
        .await
        .data_mut()
        .passability
        .insert_test_map("test", 64, 64, vec![0; 4096]);
    // Act
    let frames = tick(&mut player, &world, &mut visibility).await;
    // Assert
    let state = world.lease().await;
    assert!(state.assistant_runtimes[&player.name]
        .target
        .as_ref()
        .is_none_or(|t| t.entity_id != item.id));
    assert!(!frames.iter().any(|f| matches!(
        f,
        S2cMsg::FloorItem {
            appeared: false,
            ..
        }
    )));
}

#[tokio::test]
async fn owner_protection_does_not_hide_a_source_visible_pickup_candidate() {
    // Arrange: SendMapItem introduces nearby drops regardless of owner; PickUpItem rejects later.
    let (player, world, _, item) = fixture().await;
    let mut world = world.lease().await;
    world.maps.get_mut("test").unwrap().floor_items[0].owner = "Other".into();
    // Act
    let observed = assistant::observe_world(&player, &world);
    // Assert
    assert!(observed.targets.iter().any(|t| t.entity_id == item.id));
}

#[tokio::test]
async fn a_new_item_introduction_restores_the_locally_deleted_candidate() {
    // Arrange
    let (mut player, world, mut visibility, item) = fixture().await;
    tick(&mut player, &world, &mut visibility).await;
    world
        .lease()
        .await
        .data_mut()
        .passability
        .insert_test_map("test", 64, 64, vec![0; 4096]);
    // Act: a real introduction, not an assistant restart, repopulates the client list.
    visibility.filter_map_event(
        S2cMsg::FloorItem {
            item: item.clone(),
            appeared: true,
        },
        "test",
        96,
        48,
    );
    // Assert
    let world = world.lease().await;
    let observed = super::assistant_pickup::observe(&player, &world, &visibility);
    assert!(observed
        .targets
        .iter()
        .any(|target| target.entity_id == item.id));
}

#[tokio::test]
async fn reintroduction_appends_after_existing_items_instead_of_world_birth_order() {
    // Arrange
    let (player, world, mut visibility, first) = fixture().await;
    let mut world = world.lease().await;
    let map = world.maps.get_mut("test").unwrap();
    map.drop_item(
        ItemSlot {
            name: "孔雀石".into(),
            quantity: 3,
            ..Default::default()
        },
        380,
        48,
        String::new(),
    );
    let second = floor_item_view(&map.floor_items[1]);
    visibility.filter_map_event(
        S2cMsg::FloorItem {
            item: second.clone(),
            appeared: true,
        },
        "test",
        96,
        48,
    );
    visibility.forget_floor_item("test", &first.id);
    // Act
    visibility.filter_map_event(
        S2cMsg::FloorItem {
            item: first.clone(),
            appeared: true,
        },
        "test",
        96,
        48,
    );
    let observed = super::assistant_pickup::observe(&player, &world, &visibility);
    // Assert
    assert_eq!(
        observed
            .targets
            .iter()
            .map(|t| t.entity_id.as_str())
            .collect::<Vec<_>>(),
        [second.id.as_str(), first.id.as_str()]
    );
    assert_eq!(world.maps["test"].floor_items[0].id, first.id);
}

#[tokio::test]
async fn duplicate_introduction_does_not_duplicate_or_reorder_the_client_list() {
    // Arrange
    let (player, world, mut visibility, item) = fixture().await;
    let mut duplicate = item.clone();
    duplicate.name = "wrong replacement".into();
    // Act
    let delivered = visibility.filter_map_event(
        S2cMsg::FloorItem {
            item: duplicate,
            appeared: true,
        },
        "test",
        96,
        48,
    );
    // Assert
    assert!(delivered.is_none());
    assert_eq!(visibility.source_floor_items("test")[0].name, "铁矿石");
    let world = world.lease().await;
    let observed = super::assistant_pickup::observe(&player, &world, &visibility);
    assert_eq!(observed.targets.len(), 1);
    assert_eq!(observed.targets[0].entity_id, item.id);
}

#[tokio::test]
async fn first_colliding_world_id_matches_the_original_pickup_lookup() {
    // Arrange
    let (player, world, visibility, _) = fixture().await;
    let mut world = world.lease().await;
    let map = world.maps.get_mut("test").unwrap();
    let mut duplicate = map.floor_items[0].clone();
    duplicate.item.name = "孔雀石".into();
    map.floor_items.push(duplicate);
    // Act
    let observed = super::assistant_pickup::observe(&player, &world, &visibility);
    // Assert
    assert_eq!(observed.targets.len(), 1);
    assert_eq!(observed.targets[0].display_name, "铁矿石");
}

#[tokio::test]
async fn full_visibility_replacement_preserves_the_first_duplicate_identity() {
    // Arrange
    let (_, _, mut visibility, first) = fixture().await;
    let mut duplicate = first.clone();
    duplicate.name = "孔雀石".into();
    // Act
    let message = visibility.replace_with_items(
        "test",
        crate::world::ClientView::player_centred(96, 48),
        &[],
        &[first, duplicate],
    );
    // Assert
    let S2cMsg::NpcVisibility { items, .. } = message else {
        panic!("wrong visibility message")
    };
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "铁矿石");
    assert_eq!(visibility.source_floor_items("test").len(), 1);
}

#[tokio::test]
async fn a_stale_plan_cannot_delete_another_map_or_current_pickup() {
    for fault in [
        "run",
        "revision",
        "navigation",
        "target-lost",
        "map",
        "running",
    ] {
        // Arrange
        let (mut player, world, mut visibility, item) = fixture().await;
        let mut world = world.lease().await;
        let runtime = world.assistant_runtimes.get_mut(&player.name).unwrap();
        runtime.pending_navigation_id = Some(7);
        runtime.target = Some(assistant::TargetLease {
            entity_id: item.id.clone(),
            activity: assistant::ActivityKind::Pickup,
            acquired_at_ms: 0,
            last_observed_at_ms: 0,
        });
        let intent = assistant::Intent::NavigateToEntity {
            run_id: runtime.run_id + u64::from(fault == "run"),
            revision: runtime.revision + u64::from(fault == "revision"),
            navigation_id: if fault == "navigation" { 8 } else { 7 },
            activity: assistant::ActivityKind::Pickup,
            target_entity_id: item.id.clone(),
            desired_range_x: 200,
            desired_range_y: 100,
            desired_distance: Some(200),
        };
        if fault == "map" {
            player.location.map = "another-map".into();
        }
        if fault == "running" {
            player.actor.entity_state = EntityState::Run;
        }
        let error = if fault == "target-lost" {
            "target-lost"
        } else {
            "navigation-unreachable"
        };
        // Act
        let message = super::assistant_pickup::reject_plan(
            &mut world,
            &player,
            &mut visibility,
            &intent,
            error,
        );
        // Assert
        assert!(message.is_none(), "{fault}");
        assert_eq!(visibility.source_floor_items("test").len(), 1, "{fault}");
        assert_eq!(world.maps["test"].floor_items.len(), 1);
    }
}

async fn npc_visibility_fixture() -> (
    PlayerState,
    SharedWorld,
    SessionVisibility,
    String,
    xlqy3_shared::models::NpcView,
) {
    let (player, world, visibility, _) = fixture().await;
    let (id, view) = {
        let mut world = world.lease().await;
        world
            .data_mut()
            .passability
            .insert_test_map("test", 64, 64, vec![0; 64 * 64]);
        world.data_mut().npc_templates.insert(
            "test-enemy".into(),
            xlqy3_shared::models::NpcTemplate {
                template_id: "test-enemy".into(),
                name: "野兽".into(),
                entity_kind: xlqy3_shared::models::EntityKind::Enemy,
                interaction: xlqy3_shared::models::EntityInteraction::PassiveAttack,
                source_action: 1,
                source_class: 1,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
        world.spawn_map("test", &[("test-enemy".into(), 1, 160, 48)]);
        let view = crate::world::npc_view(&world.maps["test"].npcs[0]);
        (view.id.clone(), view)
    };
    (player, world, visibility, id, view)
}

#[tokio::test]
async fn assistant_ignores_world_npc_without_session_introduction() {
    // Arrange: the world holds the NPC, but this connection has not received
    // its introduction and still has an empty source client `m_NpcList`.
    let (player, world, visibility, id, _) = npc_visibility_fixture().await;

    // Act
    let observed = super::assistant_pickup::observe(&player, &*world.lease().await, &visibility);

    // Assert
    assert!(!observed.targets.iter().any(|target| target.entity_id == id));
    assert_eq!(observed.player.protection.escape.within_700, [false; 4]);
}

#[tokio::test]
async fn assistant_uses_introduced_npc_for_target_and_escape_scans() {
    // Arrange
    let (player, world, mut visibility, id, view) = npc_visibility_fixture().await;
    visibility.filter_map_event(
        S2cMsg::NpcSpawned { npc: view },
        "test",
        player.location.x,
        player.location.y,
    );

    // Act
    let observed = super::assistant_pickup::observe(&player, &*world.lease().await, &visibility);

    // Assert
    assert!(observed
        .targets
        .iter()
        .any(|target| target.entity_id == id && target.source_attack_eligible));
    assert!(observed.player.protection.escape.within_700[0]);
}

#[tokio::test]
async fn assistant_forgets_departed_npc_even_while_world_retains_it() {
    // Arrange
    let (player, world, mut visibility, id, view) = npc_visibility_fixture().await;
    visibility.filter_map_event(
        S2cMsg::NpcSpawned { npc: view },
        "test",
        player.location.x,
        player.location.y,
    );
    visibility.filter_map_event(
        S2cMsg::NpcDespawned { id: id.clone() },
        "test",
        player.location.x,
        player.location.y,
    );

    // Act
    let observed = super::assistant_pickup::observe(&player, &*world.lease().await, &visibility);

    // Assert
    assert!(!observed.targets.iter().any(|target| target.entity_id == id));
    assert_eq!(observed.player.protection.escape.within_700, [false; 4]);
    assert!(world.lease().await.maps["test"].find_npc(&id).is_some());
}

#[tokio::test]
async fn assistant_npc_admission_respects_strict_source_view_boundaries() {
    // Arrange: exactly 1024 horizontal and 768 vertical units are excluded.
    let (player, world, _, _) = fixture().await;
    let views = {
        let mut world = world.lease().await;
        world
            .data_mut()
            .passability
            .insert_test_map("test", 64, 64, vec![0; 64 * 64]);
        world.data_mut().npc_templates.insert(
            "boundary-enemy".into(),
            xlqy3_shared::models::NpcTemplate {
                template_id: "boundary-enemy".into(),
                name: "边界野兽".into(),
                entity_kind: xlqy3_shared::models::EntityKind::Enemy,
                interaction: xlqy3_shared::models::EntityInteraction::PassiveAttack,
                source_action: 1,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
        world.spawn_map("test", &[("boundary-enemy".into(), 4, 160, 48)]);
        let npcs = &mut world.maps.get_mut("test").unwrap().npcs;
        (npcs[0].x, npcs[0].y) = (player.location.x + 1_023, player.location.y);
        (npcs[1].x, npcs[1].y) = (player.location.x + 1_024, player.location.y);
        (npcs[2].x, npcs[2].y) = (player.location.x, player.location.y + 767);
        (npcs[3].x, npcs[3].y) = (player.location.x, player.location.y + 768);
        world.maps["test"].visible_npcs_in(&crate::world::ClientView::player_centred(
            player.location.x,
            player.location.y,
        ))
    };
    let visibility = SessionVisibility::new(
        &player.name,
        "test",
        player.location.x,
        player.location.y,
        &views,
    );

    // Act
    let observed = super::assistant_pickup::observe(&player, &*world.lease().await, &visibility);
    let enemies: Vec<_> = observed
        .targets
        .iter()
        .filter(|target| target.capability == assistant::TargetCapability::Enemy)
        .collect();

    // Assert
    assert_eq!(views.len(), 2);
    assert_eq!(enemies.len(), 2);
    assert!(enemies.iter().all(|enemy| enemy.source_attack_eligible));
    assert!(enemies
        .iter()
        .all(|enemy| views.iter().any(|view| view.id == enemy.entity_id)));
}
