//! Exercise the ordinary binary session dispatcher, not only the reducer.
#![cfg(test)]

use super::*;
use crate::assistant::{Config, NavigationExecution};
use crate::world::{SessionVisibility, SharedWorld};
use xlqy3_shared::encode::{decode_c2s, encode_c2s};

fn fixture(dead: bool) -> (PlayerState, SharedWorld, NavigationExecution) {
    let player = PlayerState {
        name: "统计传输".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: "测试地图".into(),
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            exp: 200,
            numen: 50,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            dead: dead,
            ..Default::default()
        },
        pools: xlqy3_shared::models::PlayerPools {
            life: if dead { 0 } else { 100 },
            ..Default::default()
        },
        motion: xlqy3_shared::models::MotionRuntime {
            move_running: true,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut runtime = Runtime::default();
    runtime
        .start_at(
            7,
            0,
            Config {
                activities: vec![],
                attack_skills: vec![],
                support_skills: vec![],
            },
            100,
        )
        .unwrap();
    runtime.statistics.kills = 9;
    runtime.statistics.running_ms = 3_000;
    runtime.pending_navigation_id = Some(99);
    runtime.pending_action_id = Some(98);
    let navigation = NavigationExecution {
        movement_id: 88,
        reaffirm_seq: 0,
        navigation_id: 99,
        run_id: 7,
        runtime_revision: runtime.revision,
        map_id: player.location.map.clone(),
        target_entity_id: "source-target".into(),
        route_destination: (1_500, 1_000),
        pending_destination: None,
        fixed_destination: Some((1_500, 1_000)),
        desired_range_x: 71,
        desired_range_y: 35,
        desired_distance: None,
        waypoints: vec![(1_200, 1_000), (1_500, 1_000)],
        waypoint_index: 1,
        last_accepted_checkpoint: (player.location.x, player.location.y),
        last_advanced_at_ms: 500,
        speed: 10,
        presentation_replan: None,
    };
    let mut world = World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    world
        .assistant_runtimes
        .insert(player.name.clone(), runtime);
    world
        .assistant_navigations
        .insert(player.name.clone(), navigation.clone());
    (player, crate::world::share(world), navigation)
}

async fn dispatch(request: &C2sMsg, player: &mut PlayerState, world: &SharedWorld) -> Vec<S2cMsg> {
    let request = decode_c2s(&encode_c2s(request)).expect("binary statistics request");
    let mut response = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    super::super::handle_msg(
        request,
        player,
        world,
        "",
        &mut response,
        &mut None,
        &mut visibility,
    )
    .await
    .expect("ordinary statistics dispatcher");
    decode_response(&response)
}

fn decode_response(response: &crate::session::Out) -> Vec<S2cMsg> {
    crate::session::outgoing::game_messages(response)
}

async fn assert_preserved(
    messages: &[S2cMsg],
    player: &PlayerState,
    world: &SharedWorld,
    navigation: &NavigationExecution,
    expected_kills: u64,
) {
    assert!(messages.iter().any(|message| matches!(
        message,
        S2cMsg::AssistantControlResult {
            kind: AssistantControlResultKind::Accepted,
            client_request_id: 42,
            ..
        }
    )));
    assert!(messages.iter().any(|message| matches!(message,
        S2cMsg::AssistantSnapshot { statistics, .. } if statistics.kills == expected_kills && statistics.sequence == 1
    )));
    assert!(!messages
        .iter()
        .any(|message| matches!(message, S2cMsg::ActorMotionStopped { .. })));
    let world = world.lease().await;
    assert_eq!(
        world.assistant_navigations.get(&player.name),
        Some(navigation)
    );
    let runtime = &world.assistant_runtimes[&player.name];
    assert_eq!(runtime.run_id, 7);
    assert_eq!(runtime.revision, 1);
    assert_eq!(runtime.pending_navigation_id, Some(99));
    assert_eq!(runtime.pending_action_id, Some(98));
    assert!(player.motion.move_running);
}

#[tokio::test]
async fn binary_refresh_preserves_real_world_navigation_and_emits_no_motion_stop() {
    // Arrange
    let (mut player, world, navigation) = fixture(false);
    let request = C2sMsg::AssistantStatisticsRefresh {
        client_request_id: 42,
        run_id: 7,
        expected_runtime_revision: 1,
    };

    // Act
    let messages = dispatch(&request, &mut player, &world).await;

    // Assert
    assert_preserved(&messages, &player, &world, &navigation, 9).await;
}

#[tokio::test]
async fn binary_clear_is_allowed_dead_without_cancelling_navigation_or_reviving() {
    // Arrange
    let (mut player, world, navigation) = fixture(true);
    let request = C2sMsg::AssistantStatisticsClear {
        client_request_id: 42,
        run_id: 7,
        expected_runtime_revision: 1,
        expected_statistics_sequence: 0,
    };

    // Act
    let messages = dispatch(&request, &mut player, &world).await;

    // Assert
    assert_preserved(&messages, &player, &world, &navigation, 0).await;
    assert!(player.actor.dead);
    assert_eq!(player.pools.life, 0);
}

#[tokio::test]
async fn binary_import_preserves_named_source_statistics_and_live_navigation() {
    // Arrange
    let (mut player, world, navigation) = fixture(false);
    let request = C2sMsg::AssistantStatisticsImport {
        client_request_id: 42,
        run_id: 7,
        expected_runtime_revision: 1,
        expected_statistics_sequence: 0,
        statistics: AssistantStatistics {
            sequence: 999,
            running_ms: 12_000,
            kills: 7,
            experience: 800,
            numen: 9,
            pickup_attempts: 2,
            gather_attempts: 3,
            mining_attempts: 4,
            skinning_attempts: 5,
            named_items: vec![xlqy3_shared::models::AssistantNamedCount {
                name: "并蒂莲".into(),
                amount: 3,
            }],
            named_kills: vec![xlqy3_shared::models::AssistantNamedCount {
                name: "山贼".into(),
                amount: 7,
            }],
            named_uses: vec![xlqy3_shared::models::AssistantNamedCount {
                name: "试炼幻境卷轴".into(),
                amount: 2,
            }],
            ..Default::default()
        },
    };

    // Act
    let messages = dispatch(&request, &mut player, &world).await;

    // Assert
    assert_preserved(&messages, &player, &world, &navigation, 7).await;
    let snapshot = messages
        .iter()
        .find_map(|message| match message {
            S2cMsg::AssistantSnapshot { statistics, .. } => Some(statistics),
            _ => None,
        })
        .expect("binary import publishes authoritative statistics");
    assert_eq!(snapshot.sequence, 1);
    assert_eq!(snapshot.experience, 800);
    assert_eq!(snapshot.numen, 9);
    assert_eq!(snapshot.named_items[0].name, "并蒂莲");
    assert_eq!(snapshot.named_kills[0].amount, 7);
    assert_eq!(snapshot.named_uses[0].amount, 2);
    assert_eq!(&player.assistant_profile.statistics.counters, snapshot);
}

async fn assert_authenticated_statistics_during_trade(clear: bool) {
    // Arrange: register both owners before seeding the live assistant run.
    let (mut player, world, navigation) = fixture(false);
    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = crate::items::ItemCatalogue::load(&data).unwrap();
    player.wallet.gold = 1_000;
    player.inventory.bag[0] = Some(catalogue.new_slot("小还丹", 5).unwrap());
    let mut partner = PlayerState {
        name: "统计交易伙伴".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: player.location.map.clone(),
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 2_000,
            ..Default::default()
        },
        ..Default::default()
    };
    partner.inventory.bag[0] = Some(catalogue.new_slot("暗龙冠", 1).unwrap());
    let runtime = world
        .lease()
        .await
        .assistant_runtimes
        .remove(&player.name)
        .unwrap();
    crate::session::register_online_player(&world, "statistics-trade-self", &player)
        .await
        .unwrap();
    crate::session::register_online_player(&world, "statistics-trade-peer", &partner)
        .await
        .unwrap();
    let mut trade = crate::direct_trade::DirectTradeSession::new(
        "statistics-active-trade".into(),
        player.name.clone(),
        partner.name.clone(),
    );
    trade.left.offers[0] = player.inventory.bag[0].clone();
    trade.left.gold = 100;
    trade.left.locked = true;
    trade.right.offers[0] = partner.inventory.bag[0].clone();
    trade.right.gold = 200;
    {
        let mut world = world.lease().await;
        world.data_mut().items = catalogue;
        world
            .assistant_runtimes
            .insert(player.name.clone(), runtime);
        world
            .direct_trade_by_player
            .insert(player.name.clone(), trade.id.clone());
        world
            .direct_trade_by_player
            .insert(partner.name.clone(), trade.id.clone());
        world.direct_trades.insert(trade.id.clone(), trade.clone());
        assert_eq!(world.assistant_runtimes[&player.name].run_id, 7);
    }
    let inventory_before = serde_json::to_value(&player.inventory).unwrap();
    let partner_inventory_before = serde_json::to_value(&partner.inventory).unwrap();
    let position_before = (
        player.location.x,
        player.location.y,
        player.actor.entity_state,
    );
    let request = if clear {
        C2sMsg::AssistantStatisticsClear {
            client_request_id: 42,
            run_id: 7,
            expected_runtime_revision: 1,
            expected_statistics_sequence: 0,
        }
    } else {
        C2sMsg::AssistantStatisticsRefresh {
            client_request_id: 42,
            run_id: 7,
            expected_runtime_revision: 1,
        }
    };
    let request = decode_c2s(&encode_c2s(&request)).unwrap();
    let mut response = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );

    // Act: use the authenticated entry point, including its direct-trade gate.
    crate::session::handle_authenticated_msg(
        request,
        "statistics-trade-self",
        &mut 0,
        &mut player,
        &world,
        "invalid://native-world-without-storage",
        &mut response,
        &mut None,
        &mut visibility,
    )
    .await
    .expect("statistics controls remain available during trade");

    // Assert: typed accepted result and fresh statistics, without trade or motion changes.
    let messages = decode_response(&response);
    assert_preserved(
        &messages,
        &player,
        &world,
        &navigation,
        if clear { 0 } else { 9 },
    )
    .await;
    assert!(!messages
        .iter()
        .any(|message| matches!(message, S2cMsg::TradeState { .. })));
    assert_eq!(
        serde_json::to_value(&player.inventory).unwrap(),
        inventory_before
    );
    assert!(player.inventory.source_item_receipts.is_empty());
    assert_eq!(player.wallet.gold, 1_000);
    assert_eq!(
        (
            player.location.x,
            player.location.y,
            player.actor.entity_state
        ),
        position_before
    );
    let world = world.lease().await;
    assert_eq!(world.direct_trades.get(&trade.id), Some(&trade));
    assert_eq!(
        world.direct_trade_by_player.get(&player.name),
        Some(&trade.id)
    );
    assert_eq!(
        world.direct_trade_by_player.get(&partner.name),
        Some(&trade.id)
    );
    assert_eq!(
        serde_json::to_value(&world.online[&player.name].inventory).unwrap(),
        inventory_before
    );
    assert_eq!(
        serde_json::to_value(&world.online[&partner.name].inventory).unwrap(),
        partner_inventory_before
    );
    assert_eq!(world.online[&partner.name].wallet.gold, 2_000);
}

#[tokio::test]
async fn authenticated_binary_refresh_during_trade_preserves_offers_inventory_and_motion() {
    assert_authenticated_statistics_during_trade(false).await;
}

#[tokio::test]
async fn authenticated_binary_clear_during_trade_preserves_offers_inventory_and_motion() {
    assert_authenticated_statistics_during_trade(true).await;
}
