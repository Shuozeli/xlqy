//! Registered connections exercise local rejection versus committed shared pickup.
#![cfg(test)]
use super::*;
use xlqy3_shared::encode::{decode_c2s, encode_c2s};
use xlqy3_shared::models::{StoredAssistantActivityConfig, StoredAssistantActivityKind};

struct TwoPlayers {
    actor: PlayerState,
    peer: PlayerState,
    world: SharedWorld,
    actor_visibility: SessionVisibility,
    peer_visibility: SessionVisibility,
    item: FloorItemView,
}

impl TwoPlayers {
    async fn new() -> Self {
        let (mut actor, world, actor_visibility, item) = fixture().await;
        actor.assistant_profile.config.activities = vec![StoredAssistantActivityConfig {
            kind: StoredAssistantActivityKind::Pickup,
            enabled: true,
            ..Default::default()
        }];
        let peer = PlayerState {
            name: "PickupPeer".into(),
            location: xlqy3_shared::models::PlayerLocation {
                map: actor.location.map.clone(),
                x: 416,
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
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let runtime = {
            let mut state = world.lease().await;
            state.data_mut().items = crate::items::ItemCatalogue::load(&data).unwrap();
            let source_item = state.data.items.new_slot("铁矿石", 2).unwrap();
            state.maps.get_mut("test").unwrap().floor_items[0].item = source_item;
            let mut cells = vec![MAP_OBST; 4096];
            cells[65] = 0; // A's island.
            cells[70] = 0; // B's island, within pickup range of the same drop.
            state
                .data_mut()
                .passability
                .insert_test_map("test", 64, 64, cells);
            state.next_assistant_run_id = 1;
            state.assistant_runtimes.remove(&actor.name).unwrap()
        };
        register_online_player(&world, "art-local", &actor)
            .await
            .unwrap();
        register_online_player(&world, "pickup-peer", &peer)
            .await
            .unwrap();
        // Login restores idle runtime: arrange the already-initialized A run afterward.
        world
            .lease()
            .await
            .assistant_runtimes
            .insert(actor.name.clone(), runtime);
        let peer_visibility = SessionVisibility::new_with_items(
            &peer.name,
            &peer.location.map,
            crate::world::ClientView::player_centred(peer.location.x, peer.location.y),
            &[],
            std::slice::from_ref(&item),
        );
        Self {
            actor,
            peer,
            world,
            actor_visibility,
            peer_visibility,
            item,
        }
    }

    async fn reject_actor_route(&mut self) -> Vec<S2cMsg> {
        {
            let state = self.world.lease().await;
            assert!(
                state
                    .data
                    .passability
                    .find_source_path(
                        "test",
                        self.actor.location.x,
                        self.actor.location.y,
                        self.item.x,
                        self.item.y,
                        false,
                    )
                    .is_none(),
                "the real planner must fail, not a fabricated failure callback"
            );
            let dx = i64::from(self.peer.location.x) - i64::from(self.item.x);
            let dy = i64::from(self.peer.location.y) - i64::from(self.item.y);
            assert!(dx * dx + 4 * dy * dy < 201 * 201);
        }
        let frames = tick(&mut self.actor, &self.world, &mut self.actor_visibility).await;
        assert!(
            frames.iter().any(|frame| matches!(frame,
                S2cMsg::FloorItem { item, appeared: false } if item.id == self.item.id
            )),
            "{frames:?}"
        );
        assert!(self.actor_visibility.source_floor_items("test").is_empty());
        frames
    }
}

async fn authenticated(
    request: C2sMsg,
    account: &str,
    player: &mut PlayerState,
    world: &SharedWorld,
    visibility: &mut SessionVisibility,
) -> Vec<S2cMsg> {
    let request = decode_c2s(&encode_c2s(&request)).unwrap();
    let mut bytes = crate::session::Out::new();
    handle_authenticated_msg(
        request,
        account,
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
    let frames = crate::session::outgoing::game_messages(&bytes);
    frames
}

async fn near_attack_fixture(phase: u8, owner: &str) -> TwoPlayers {
    let mut fixture = TwoPlayers::new().await;
    let now = {
        let mut world = fixture.world.lease().await;
        world
            .simulation_clock
            .advance(Duration::from_millis(800))
            .unwrap();
        let map = world.maps.get_mut("test").unwrap();
        map.floor_items[0].x = 160;
        map.floor_items[0].owner = owner.into();
        fixture.item = floor_item_view(&map.floor_items[0]);
        world.simulation_clock.now()
    };
    fixture.actor_visibility = SessionVisibility::new_with_items(
        &fixture.actor.name,
        "test",
        crate::world::ClientView::player_centred(
            fixture.actor.location.x,
            fixture.actor.location.y,
        ),
        &[],
        std::slice::from_ref(&fixture.item),
    );
    let cycle_started = if phase == BASIC_ATTACK_RECOVERING {
        now - BASIC_ATTACK_ANIMATION
    } else {
        now
    };
    fixture.actor.actor.entity_state = EntityState::Attack;
    fixture.actor.attack.basic_attack_target = "entity/enemy/attack-target".into();
    fixture.actor.attack.basic_attack_phase = phase;
    fixture.actor.attack.basic_attack_action = 13;
    fixture.actor.attack.basic_attack_cycle_started = Some(cycle_started);
    fixture.actor.attack.basic_attack_action_until = Some(cycle_started + BASIC_ATTACK_ANIMATION);
    fixture.actor.attack.basic_attack_deadline = Some(if phase == BASIC_ATTACK_RECOVERING {
        cycle_started + BASIC_ATTACK_ANIMATION + BASIC_ATTACK_RECOVERY
    } else {
        cycle_started + BASIC_ATTACK_WIND_UP
    });
    fixture
        .world
        .lease()
        .await
        .online
        .insert(fixture.actor.name.clone(), fixture.actor.clone());
    fixture
}

fn assert_attack_unchanged(actual: &PlayerState, before: &PlayerState) {
    assert_eq!(actual.actor.entity_state, EntityState::Attack);
    assert_eq!(actual.actor.entity_state, before.actor.entity_state);
    assert_eq!(
        actual.actor.appearance_action,
        before.actor.appearance_action
    );
    assert_eq!(
        actual.attack.basic_attack_target,
        before.attack.basic_attack_target
    );
    assert_eq!(
        actual.attack.basic_attack_phase,
        before.attack.basic_attack_phase
    );
    assert_eq!(
        actual.attack.basic_attack_action,
        before.attack.basic_attack_action
    );
    assert_eq!(
        actual.attack.basic_attack_cycle_started,
        before.attack.basic_attack_cycle_started
    );
    assert_eq!(
        actual.attack.basic_attack_action_until,
        before.attack.basic_attack_action_until
    );
    assert_eq!(
        actual.attack.basic_attack_deadline,
        before.attack.basic_attack_deadline
    );
}

async fn check_near_assistant_pickup_preserves_attack(phase: u8, owner: &str, accepted: bool) {
    // Arrange: a visible drop within the source 200-unit pickup limit and
    // an active attack phase whose deadline follows the next callback.
    let mut fixture = near_attack_fixture(phase, owner).await;
    let before = fixture.actor.clone();
    let inventory_before = serde_json::to_value(&fixture.actor.inventory).unwrap();

    // Act: the next real assistant callback dispatches Pickup through the
    // authenticated assistant origin.
    let frames = tick_after(
        &mut fixture.actor,
        &fixture.world,
        &mut fixture.actor_visibility,
        Duration::from_millis(200),
    )
    .await;

    // Assert: SendPickItem and either server outcome leave the attack alone.
    assert!(frames.iter().any(|frame| matches!(frame,
        S2cMsg::ActionResult {
            kind: ActionKind::Pickup,
            result,
            target_id,
            ..
        } if target_id == &fixture.item.id
            && *result == if accepted { ActionResultKind::Accepted } else { ActionResultKind::Rejected }
    )), "{frames:?}");
    assert!(!frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::ActorMotionPlan { .. })));
    assert_attack_unchanged(&fixture.actor, &before);
    let world = fixture.world.lease().await;
    assert_attack_unchanged(&world.online[&fixture.actor.name], &before);
    assert!(!world
        .assistant_navigations
        .contains_key(&fixture.actor.name));
    if accepted {
        assert!(world.maps["test"].floor_items.is_empty());
        assert!(fixture
            .actor
            .inventory
            .bag
            .iter()
            .flatten()
            .any(|slot| slot.name == "铁矿石" && slot.quantity == 2));
    } else {
        assert_eq!(world.maps["test"].floor_items[0].id, fixture.item.id);
        assert_eq!(world.maps["test"].floor_items[0].owner, owner);
        assert_eq!(
            serde_json::to_value(&fixture.actor.inventory).unwrap(),
            inventory_before
        );
        assert!(frames.iter().any(|frame| matches!(frame,
            S2cMsg::ActionResult {
                kind: ActionKind::Pickup,
                result: ActionResultKind::Rejected,
                reason,
                ..
            } if reason == "pickup-not-owner"
        )));
    }
}

#[tokio::test]
async fn nearby_assistant_pickup_during_attack_windup_keeps_the_attack() {
    check_near_assistant_pickup_preserves_attack(BASIC_ATTACK_WINDING_UP, "", true).await;
}

#[tokio::test]
async fn nearby_assistant_pickup_during_attack_recovery_keeps_the_attack() {
    check_near_assistant_pickup_preserves_attack(BASIC_ATTACK_RECOVERING, "", true).await;
}

#[tokio::test]
async fn owner_rejected_assistant_pickup_during_attack_windup_keeps_the_attack() {
    check_near_assistant_pickup_preserves_attack(BASIC_ATTACK_WINDING_UP, "PickupPeer", false)
        .await;
}

#[tokio::test]
async fn owner_rejected_assistant_pickup_during_attack_recovery_keeps_the_attack() {
    check_near_assistant_pickup_preserves_attack(BASIC_ATTACK_RECOVERING, "PickupPeer", false)
        .await;
}

#[tokio::test]
async fn ordinary_client_pickup_still_enters_stand_and_clears_basic_attack() {
    // Arrange
    let mut fixture = near_attack_fixture(BASIC_ATTACK_WINDING_UP, "").await;

    // Act
    let frames = authenticated(
        C2sMsg::Pickup {
            drop_id: fixture.item.id.clone(),
        },
        "art-local",
        &mut fixture.actor,
        &fixture.world,
        &mut fixture.actor_visibility,
    )
    .await;

    // Assert
    assert!(
        frames.iter().any(|frame| matches!(
            frame,
            S2cMsg::ActionResult {
                kind: ActionKind::Pickup,
                result: ActionResultKind::Accepted,
                ..
            }
        )),
        "{frames:?}"
    );
    assert_eq!(fixture.actor.actor.entity_state, EntityState::Stand);
    assert_eq!(fixture.actor.attack.basic_attack_phase, BASIC_ATTACK_IDLE);
    assert!(fixture.actor.attack.basic_attack_target.is_empty());
    assert!(fixture.actor.attack.basic_attack_deadline.is_none());
}

#[tokio::test]
async fn failed_route_for_a_does_not_prevent_b_from_picking_the_same_drop_into_backpack() {
    // Arrange: real disconnected passability cells and two registered owners.
    let mut fixture = TwoPlayers::new().await;
    let actor_inventory = serde_json::to_value(&fixture.actor.inventory).unwrap();
    let mut broadcasts = fixture.world.lease().await.maps["test"].observe();

    // Act: A's actual assistant callback attempts and rejects the route.
    fixture.reject_actor_route().await;

    // Assert the intermediate result before B sends anything.
    assert!(
        broadcasts.try_recv().is_err(),
        "local hiding must not broadcast"
    );
    assert_eq!(
        fixture.peer_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
    assert_eq!(
        fixture.world.lease().await.maps["test"].floor_items[0].id,
        fixture.item.id
    );
    assert!(fixture.peer.inventory.bag.iter().all(Option::is_none));

    // Act: B uses the ordinary authenticated binary pickup transaction.
    let frames = authenticated(
        C2sMsg::Pickup {
            drop_id: fixture.item.id.clone(),
        },
        "pickup-peer",
        &mut fixture.peer,
        &fixture.world,
        &mut fixture.peer_visibility,
    )
    .await;

    // Assert: the exact source item reaches B's bag, and only now is removal shared.
    assert!(frames.iter().any(|frame| matches!(frame,
        S2cMsg::ActionResult { kind: ActionKind::Pickup, result: ActionResultKind::Accepted, target_id, .. }
            if target_id == &fixture.item.id
    )), "{frames:?}");
    assert!(frames.iter().any(|frame| matches!(frame,
        S2cMsg::Inventory { inv, .. } if inv.bag.iter().flatten().any(|slot| slot.name == "铁矿石" && slot.quantity == 2)
    )));
    let items: Vec<_> = fixture.peer.inventory.bag.iter().flatten().collect();
    assert_eq!(items.len(), 1);
    assert_eq!(
        (&items[0].name, items[0].quantity),
        (&"铁矿石".to_string(), 2)
    );
    assert!(items[0].source_instance_id > 0);
    assert_eq!(
        serde_json::to_value(&fixture.actor.inventory).unwrap(),
        actor_inventory
    );
    let state = fixture.world.lease().await;
    assert!(state.maps["test"].floor_items.is_empty());
    let mut removals = 0;
    while let Ok(frame) = broadcasts.try_recv() {
        if matches!(&frame, S2cMsg::FloorItem { item, appeared: false } if item.id == fixture.item.id)
        {
            removals += 1;
            assert!(fixture
                .peer_visibility
                .filter_map_event(frame.clone(), "test", 416, 48)
                .is_some());
            assert!(fixture
                .actor_visibility
                .filter_map_event(frame, "test", 96, 48)
                .is_none());
        }
    }
    assert_eq!(removals, 1);
    assert!(fixture
        .peer_visibility
        .source_floor_items("test")
        .is_empty());
}

#[tokio::test]
async fn same_map_nearby_refresh_does_not_resurrect_a_failed_route_item() {
    // Arrange: this item was deleted only from A's original client list.
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;
    assert!(fixture
        .actor_visibility
        .suppress_floor_item("test", &fixture.item.id)
        .is_none());
    let items = fixture.world.lease().await.maps["test"].floor_item_views();

    // Act: ordinary movement uses this same-map nearby projection operation.
    let response = fixture.actor_visibility.replace_with_items(
        "test",
        crate::world::ClientView::player_centred(96, 400),
        &[],
        &items,
    );

    // Assert: server near-list membership is not a fresh item introduction.
    assert!(matches!(response, S2cMsg::NpcVisibility { items, .. } if items.is_empty()));
    assert!(fixture
        .actor_visibility
        .source_floor_items("test")
        .is_empty());
    assert_eq!(
        fixture.peer_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
    assert_eq!(
        fixture.world.lease().await.maps["test"].floor_items.len(),
        1
    );
}

#[tokio::test]
async fn same_map_skill_relocation_refresh_keeps_a_failed_route_item_hidden() {
    // Arrange: A deleted an unreachable drop from its client list, but B and
    // the authoritative map still have it. A source skill then moves A beyond
    // the near-list refresh threshold while the drop remains in range.
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;
    fixture.actor.location.x = 704;
    assert!(fixture.actor_visibility.needs_refresh(
        &fixture.actor.location.map,
        fixture.actor.location.x,
        fixture.actor.location.y,
    ));
    assert!(
        fixture.item.x.abs_diff(fixture.actor.location.x) < crate::world::SOURCE_NPC_VIEW_WIDTH
    );
    let mut bytes = crate::session::Out::new();
    let mut publications = Vec::new();

    // Act: use the real skill-relocation preparation and decode its wire reply.
    prepare_source_skill_visibility_refresh(
        &fixture.actor,
        &fixture.actor_visibility,
        &fixture.world,
        &mut bytes,
        &mut publications,
    )
    .await
    .unwrap();
    assert_eq!(publications.len(), 1);
    let mut replies = crate::session::outgoing::game_messages(&bytes);
    assert_eq!(replies.len(), 1);
    let reply = replies.remove(0);
    publications
        .pop()
        .unwrap()
        .publish(&mut None, &mut fixture.actor_visibility);

    // Assert: neither the emitted snapshot nor committed session state
    // resurrects A's locally hidden item; B and the map stay unchanged.
    assert!(
        matches!(reply, S2cMsg::NpcVisibility { origin_x: 704, items, .. } if items.is_empty())
    );
    assert!(fixture
        .actor_visibility
        .source_floor_items("test")
        .is_empty());
    assert_eq!(
        fixture.peer_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
    assert_eq!(
        fixture.world.lease().await.maps["test"].floor_items.len(),
        1
    );
}

#[tokio::test]
async fn stop_and_restart_preserve_a_failed_route_item_hide() {
    // Arrange: source Run resets helper action state, not either map-item list.
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;
    let (run_id, revision) = {
        let state = fixture.world.lease().await;
        let runtime = &state.assistant_runtimes[&fixture.actor.name];
        (runtime.run_id, runtime.revision)
    };

    // Act: both controls travel through the real registered-session transport.
    let stopped = authenticated(
        C2sMsg::AssistantStop {
            client_request_id: 10,
            run_id,
            expected_runtime_revision: revision,
        },
        "art-local",
        &mut fixture.actor,
        &fixture.world,
        &mut fixture.actor_visibility,
    )
    .await;
    let revision = fixture.world.lease().await.assistant_runtimes[&fixture.actor.name].revision;
    let restarted = authenticated(
        C2sMsg::AssistantStart {
            client_request_id: 11,
            expected_runtime_revision: revision,
            expected_config_revision: fixture.actor.assistant_profile.config_revision,
        },
        "art-local",
        &mut fixture.actor,
        &fixture.world,
        &mut fixture.actor_visibility,
    )
    .await;
    let frames = tick(
        &mut fixture.actor,
        &fixture.world,
        &mut fixture.actor_visibility,
    )
    .await;

    // Assert: accepted restart cannot retry/reintroduce the locally deleted item.
    for (request, messages) in [(10, stopped), (11, restarted)] {
        assert!(messages.iter().any(|frame| matches!(frame,
            S2cMsg::AssistantControlResult { client_request_id, kind: xlqy3_shared::models::AssistantControlResultKind::Accepted, .. }
                if *client_request_id == request
        )), "{messages:?}");
    }
    assert!(fixture
        .actor_visibility
        .source_floor_items("test")
        .is_empty());
    assert!(!frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::ActorMotionPlan { .. } | S2cMsg::FloorItem { .. }
    )));
    let state = fixture.world.lease().await;
    assert!(!state
        .assistant_navigations
        .contains_key(&fixture.actor.name));
    assert_eq!(state.maps["test"].floor_items.len(), 1);
}

#[tokio::test]
async fn debug_skill_visibility_refresh_preserves_a_failed_route_item_hide() {
    // Arrange: the existing Relive fixture refreshes nearby actors on this map.
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;
    let skill_id = {
        let mut state = fixture.world.lease().await;
        state.debug_simulation = true;
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        state.data_mut().skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
        let skill = state.data.skills.get_by_name("回魂符").unwrap();
        assert_eq!(
            crate::skills::source_skill_function(skill),
            Some(crate::skills::SourceSkillFunction::Relive)
        );
        skill.id.clone()
    };

    // Act: exercise the actual binary command and its outgoing snapshot.
    let frames = authenticated(
        C2sMsg::DebugSkillFixture {
            skill_id,
            level: 1,
            player_dead: false,
            player_level: 90,
            learned: true,
        },
        "art-local",
        &mut fixture.actor,
        &fixture.world,
        &mut fixture.actor_visibility,
    )
    .await;

    // Assert: debug refresh must send the same filtered projection as movement.
    assert!(
        frames.iter().any(|frame| matches!(frame,
            S2cMsg::NpcVisibility { items, .. } if items.is_empty()
        )),
        "{frames:?}"
    );
    assert!(fixture
        .actor_visibility
        .source_floor_items("test")
        .is_empty());
    assert_eq!(
        fixture.peer_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
    assert_eq!(
        fixture.world.lease().await.maps["test"].floor_items.len(),
        1
    );
}

#[tokio::test]
async fn catch_fixture_visibility_refresh_preserves_a_failed_route_item_hide() {
    // Arrange: A's assistant hid an unreachable drop locally, while the
    // authoritative map and B's view still contain it.
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;
    let skill_id = {
        let mut state = fixture.world.lease().await;
        state.debug_simulation = true;
        let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        state.data_mut().skills = crate::skills::SkillCatalogue::load_required(&data).unwrap();
        let skill = state.data.skills.get_by_name("捕捉宠物").unwrap();
        assert_eq!(
            crate::skills::source_skill_function(skill),
            Some(crate::skills::SourceSkillFunction::Catch)
        );
        let skill_id = skill.id.clone();
        let template_id = "npc-template/npc-list/红蝴蝶";
        state.data_mut().npc_templates.insert(
            template_id.into(),
            xlqy3_shared::models::NpcTemplate {
                template_id: template_id.into(),
                name: "红蝴蝶".into(),
                entity_kind: EntityKind::Enemy,
                life_max: 100,
                ..Default::default()
            }
            .into(),
        );
        skill_id
    };

    // Act: Catch creates its deterministic target and sends a full projection.
    let frames = authenticated(
        C2sMsg::DebugSkillFixture {
            skill_id,
            level: 1,
            player_dead: false,
            player_level: 90,
            learned: true,
        },
        "art-local",
        &mut fixture.actor,
        &fixture.world,
        &mut fixture.actor_visibility,
    )
    .await;

    // Assert: the new target is visible, but the local rejection is not
    // undone by the fixture's snapshot; B and the map remain unchanged.
    assert!(
        frames.iter().any(|frame| matches!(frame,
            S2cMsg::NpcVisibility { npcs, items, .. }
                if npcs.iter().any(|npc| npc.name == "红蝴蝶") && items.is_empty()
        )),
        "{frames:?}"
    );
    assert!(fixture
        .actor_visibility
        .source_floor_items("test")
        .is_empty());
    assert_eq!(
        fixture.peer_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
    assert_eq!(
        fixture.world.lease().await.maps["test"].floor_items.len(),
        1
    );
}

async fn publish_map_entry(fixture: &mut TwoPlayers, destination: &str) -> Vec<S2cMsg> {
    let before = fixture.actor.clone();
    fixture.actor.location.map = destination.into();
    crate::session::world_job::publish(&fixture.world, &fixture.actor).await;
    let mut bytes = crate::session::Out::new();
    let mut world_publications = Vec::new();
    let mut session_publications = Vec::new();
    // Exercise the production map-entry preparation/publication boundary;
    // destination selection and durable task commit are outside this test.
    prepare_source_task_teleport(
        &before,
        &mut fixture.actor,
        "pickup-map-lifecycle",
        &fixture.world,
        &mut bytes,
        &mut world_publications,
        &mut session_publications,
    )
    .await
    .unwrap();
    for publication in session_publications {
        publication.publish(&mut None, &mut fixture.actor_visibility);
    }
    for publication in world_publications {
        publication.publish(&fixture.world).await;
    }
    let frames = crate::session::outgoing::game_messages(&bytes);
    frames
}

#[tokio::test]
async fn true_map_leave_and_return_reintroduces_a_failed_route_item() {
    // Arrange
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;
    fixture
        .world
        .lease()
        .await
        .maps
        .insert("other".into(), MapInstance::new("other".into()));

    // Act: actual map-entry publication resets connection-local lists each time.
    publish_map_entry(&mut fixture, "other").await;
    assert!(fixture
        .actor_visibility
        .source_floor_items("test")
        .is_empty());
    let frames = publish_map_entry(&mut fixture, "test").await;

    // Assert
    assert!(frames.iter().any(|frame| matches!(frame,
        S2cMsg::EnterMap { map_id, items, .. } if map_id == "test" && items.iter().any(|item| item.id == fixture.item.id)
    )));
    assert_eq!(
        fixture.actor_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
    assert_eq!(
        fixture.peer_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
}

#[tokio::test]
async fn explicit_same_map_entry_also_resets_local_failed_route_suppression() {
    // Arrange: EnterMap, unlike ordinary near-list refresh, frees the source item list.
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;

    // Act
    let frames = publish_map_entry(&mut fixture, "test").await;

    // Assert
    assert!(frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::EnterMap { items, .. } if !items.is_empty())));
    assert_eq!(
        fixture.actor_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
}

#[tokio::test]
async fn genuine_item_introduction_releases_local_failed_route_suppression() {
    // Arrange
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;

    // Act: new server NM_MAP_ITEM delivery is not an ordinary near-list rebuild.
    let introduced = fixture.actor_visibility.filter_map_event(
        S2cMsg::FloorItem {
            item: fixture.item.clone(),
            appeared: true,
        },
        "test",
        96,
        48,
    );
    let items = fixture.world.lease().await.maps["test"].floor_item_views();
    let refreshed = fixture.actor_visibility.replace_with_items(
        "test",
        crate::world::ClientView::player_centred(96, 400),
        &[],
        &items,
    );

    // Assert: suppression must not reapply on the next nearby refresh.
    assert!(introduced.is_some());
    assert!(matches!(refreshed, S2cMsg::NpcVisibility { items, .. } if items.len() == 1));
    assert_eq!(
        fixture.actor_visibility.source_floor_items("test")[0].id,
        fixture.item.id
    );
}

#[tokio::test]
async fn authoritative_disappearance_retires_a_hidden_id_before_later_reuse() {
    // Arrange
    let mut fixture = TwoPlayers::new().await;
    fixture.reject_actor_route().await;

    // Act: B's successful pickup/expiry removes the global item even if A hid it.
    let removed = fixture.actor_visibility.filter_map_event(
        S2cMsg::FloorItem {
            item: fixture.item.clone(),
            appeared: false,
        },
        "test",
        96,
        48,
    );
    // A later server-generated item may reuse the opaque source identity.
    let refreshed = fixture.actor_visibility.replace_with_items(
        "test",
        crate::world::ClientView::player_centred(96, 400),
        &[],
        std::slice::from_ref(&fixture.item),
    );

    // Assert: no duplicate disappearance for A, and no leaked stale suppression.
    assert!(removed.is_none());
    assert!(matches!(refreshed, S2cMsg::NpcVisibility { items, .. } if items.len() == 1));
}
