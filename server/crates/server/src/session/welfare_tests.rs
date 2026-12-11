//! 活动大使 menu and 福利 requests through the session command handler.

use super::*;
use crate::{
    passability::PassabilityMap,
    world::{ActiveCharacterSession, World},
};
use xlqy3_shared::models::{
    DialogueChoice, DialogueNodeKind, DialogueResponseKind, EntityInteraction, EntityKind,
    NpcTemplate,
};
use xlqy3_shared::welfare::{codec::decode_status_frame, WelfareAction, WelfareResult};

const MAP: &str = "杭州城";
const ACCOUNT: &str = "welfareaccount";

pub(super) enum Frame {
    Message(S2cMsg),
    Welfare(xlqy3_shared::welfare::WelfareStatus),
    Afk(xlqy3_shared::afk::AfkStatus),
}

pub(super) fn frames(bytes: &[u8]) -> Vec<Frame> {
    let mut frames = Vec::new();
    let mut offset = 0;
    while offset < bytes.len() {
        let size = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap()) as usize + 4;
        let frame = &bytes[offset..offset + size];
        frames.push(match decode_status_frame(frame) {
            Some(status) => Frame::Welfare(status),
            None => match xlqy3_shared::afk::codec::decode_status_frame(frame) {
                Some(status) => Frame::Afk(status),
                None => {
                    Frame::Message(xlqy3_shared::encode::decode_s2c(frame).expect("typed frame"))
                }
            },
        });
        offset += size;
    }
    frames
}

pub(super) fn dialogue_nodes(
    frames: &[Frame],
) -> Vec<(String, String, DialogueNodeKind, Vec<DialogueChoice>)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Message(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind,
                choices,
                ..
            }) => Some((
                interaction_id.clone(),
                node_id.clone(),
                *kind,
                choices.clone(),
            )),
            _ => None,
        })
        .collect()
}

pub(super) fn statuses(frames: &[Frame]) -> Vec<&xlqy3_shared::welfare::WelfareStatus> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Welfare(status) => Some(status),
            Frame::Message(_) | Frame::Afk(_) => None,
        })
        .collect()
}

pub(super) struct Scene {
    pub(super) world: SharedWorld,
    pub(super) player: PlayerState,
    pub(super) npc_id: String,
    visibility: SessionVisibility,
}

pub(super) async fn scene(points: u16) -> Scene {
    let template = NpcTemplate {
        template_id: crate::world::template_id_for_name("活动大使"),
        name: "活动大使".into(),
        entity_kind: EntityKind::FriendlyNpc,
        interaction: EntityInteraction::Talk,
        chr_file: "/char/test.chr".into(),
        life_max: 100,
        ..NpcTemplate::default()
    };
    let template_id = template.template_id.clone();
    let mut world = World::new(
        HashMap::from([(template_id.clone(), template)]),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    );
    world.data_mut().items = crate::items::ItemCatalogue::load(
        &std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"),
    )
    .expect("items");
    world.spawn_map(MAP, &[(template_id, 1, 1_000, 1_000)]);
    let npc_id = world.maps[MAP].npcs[0].id.clone();
    let today = crate::rewards::session::today(&world);
    let mut player = PlayerState {
        name: "福利测试者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_040,
            y: 1_020,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: 30,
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
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    player.welfare.day = today;
    player.welfare.week = crate::rewards::week_of(today);
    player.welfare.points = points;
    world.online.insert(player.name.clone(), player.clone());
    world.owners.linked.insert(
        player.name.clone(),
        engine_session::online::Linked {
            account: ACCOUNT.into(),
            token: "welfare-token".into(),
            link: ActiveCharacterSession {
                screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                dialogue_selection: 0,
                takeover: Default::default(),
                locale: Default::default(),
            },
        },
    );
    let visibility =
        SessionVisibility::new(&player.name, MAP, player.location.x, player.location.y, &[]);
    Scene {
        world: crate::world::share(world),
        player,
        npc_id,
        visibility,
    }
}

pub(super) async fn send(scene: &mut Scene, message: C2sMsg) -> Vec<Frame> {
    crate::session::world_job::publish(&scene.world, &scene.player).await;
    let mut bytes = crate::session::Out::new();
    handle_msg(
        message,
        &mut scene.player,
        &scene.world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        &mut scene.visibility,
    )
    .await
    .expect("handled");
    frames(&crate::session::outgoing::wire_bytes(&bytes))
}

pub(super) fn choose(interaction_id: &str, node_id: &str, choice_id: &str) -> C2sMsg {
    C2sMsg::DialogueResponse {
        interaction_id: interaction_id.into(),
        node_id: node_id.into(),
        kind: DialogueResponseKind::Choose,
        choice_id: choice_id.into(),
        input_value: String::new(),
    }
}

#[tokio::test]
async fn talking_to_the_ambassador_opens_the_generated_menu() {
    // Arrange
    let mut scene = scene(0).await;
    let npc_id = scene.npc_id.clone();

    // Act
    let frames = send(&mut scene, C2sMsg::TalkToNpc { npc_id }).await;

    // Assert
    let nodes = dialogue_nodes(&frames);
    assert_eq!(nodes.len(), 1);
    let (_, node_id, kind, choices) = &nodes[0];
    assert_eq!(node_id, "ambassador/main");
    assert_eq!(*kind, DialogueNodeKind::ChoiceTable);
    let ids: Vec<_> = choices.iter().map(|choice| choice.id.as_str()).collect();
    assert_eq!(
        ids,
        ["daily", "afk", "weekly", "welfare", "goals", "tower", "calendar", "leave"]
    );
}

#[tokio::test]
async fn claiming_a_chest_from_the_ambassador_grants_it_and_records_the_ledger() {
    // Arrange
    let mut scene = scene(40).await;
    let npc_id = scene.npc_id.clone();
    let opened = send(&mut scene, C2sMsg::TalkToNpc { npc_id }).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();
    let welfare = send(
        &mut scene,
        choose(&interaction, "ambassador/main", "welfare"),
    )
    .await;
    let welfare_choices: Vec<String> = dialogue_nodes(&welfare)[0]
        .3
        .iter()
        .map(|choice| choice.id.clone())
        .collect();

    // Act
    let claimed = send(
        &mut scene,
        choose(&interaction, "ambassador/welfare", "chest:1"),
    )
    .await;
    crate::rewards::session::flush_pending_grants(&mut scene.player, &scene.world).await;

    // Assert
    assert_eq!(welfare_choices, ["chest:0", "chest:1", "sign", "back"]);
    let status = statuses(&claimed);
    assert_eq!(status.len(), 1);
    assert_eq!(status[0].result, WelfareResult::Claimed);
    assert!(status[0].chests[1].claimed);
    let gems: u16 = scene
        .player
        .inventory
        .bag
        .iter()
        .flatten()
        .filter(|item| item.name == "强化宝石")
        .map(|item| item.quantity)
        .sum();
    // The 40 point chest: 强化宝石×2 and one rolled attribute gem.
    assert_eq!(gems, 2);
    let world = scene.world.lease().await;
    let row = world.reward_ledger_recent.back().expect("ledger row");
    assert_eq!(
        (row.account.as_str(), row.source.as_str()),
        (ACCOUNT, "activity_chest:40")
    );
}

#[tokio::test]
async fn a_stale_ambassador_node_ends_the_conversation() {
    // Arrange
    let mut scene = scene(40).await;
    let npc_id = scene.npc_id.clone();
    let opened = send(&mut scene, C2sMsg::TalkToNpc { npc_id }).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();

    // Act: a chest choice against the main node is not one of its options.
    let frames = send(
        &mut scene,
        choose(&interaction, "ambassador/main", "chest:1"),
    )
    .await;

    // Assert
    let nodes = dialogue_nodes(&frames);
    assert_eq!(nodes[0].2, DialogueNodeKind::End);
    assert!(scene.player.welfare.pending_grants.is_empty());
    assert!(!scene
        .world
        .lease()
        .await
        .ambassador_dialogues
        .contains_key(&scene.player.name));
}

#[tokio::test]
async fn welfare_request_signs_in_and_answers_with_status() {
    // Arrange
    let mut scene = scene(0).await;

    // Act
    let frames = send(
        &mut scene,
        C2sMsg::WelfareRequest {
            action: WelfareAction::SignIn,
            tier: 0,
            key: String::new(),
        },
    )
    .await;

    // Assert
    let status = statuses(&frames);
    assert_eq!(status.len(), 1);
    assert_eq!(status[0].result, WelfareResult::Claimed);
    assert!(status[0].signed_today);
    assert_eq!(
        scene.player.wallet.gold,
        PlayerState::default().wallet.gold + 50_000
    );
    assert_eq!(scene.player.welfare.pending_grants.len(), 1);
}

fn afk_statuses(frames: &[Frame]) -> Vec<&xlqy3_shared::afk::AfkStatus> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Afk(status) => Some(status),
            _ => None,
        })
        .collect()
}

#[tokio::test]
async fn the_ambassador_accepts_commissions_and_turns_offline_afk_on() {
    // Arrange
    let mut scene = scene(0).await;
    {
        let mut world = scene.world.lease().await;
        world.afk.commissions = Some(crate::afk::declaration::production_for_tests(
            &world.data.items,
        ));
    }
    let npc_id = scene.npc_id.clone();
    let opened = send(&mut scene, C2sMsg::TalkToNpc { npc_id }).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();
    let page = send(&mut scene, choose(&interaction, "ambassador/main", "afk")).await;
    let page_choices: Vec<String> = dialogue_nodes(&page)[0]
        .3
        .iter()
        .map(|choice| choice.id.clone())
        .collect();

    // Act
    let accepted = send(
        &mut scene,
        choose(&interaction, "ambassador/afk", "accept_commissions"),
    )
    .await;
    let back = send(
        &mut scene,
        C2sMsg::DialogueResponse {
            interaction_id: interaction.clone(),
            node_id: "ambassador/info".into(),
            kind: DialogueResponseKind::Continue,
            choice_id: String::new(),
            input_value: String::new(),
        },
    )
    .await;
    let offline = send(
        &mut scene,
        choose(&interaction, "ambassador/afk", "offline_on"),
    )
    .await;

    // Assert
    assert_eq!(page_choices, ["accept_commissions", "offline_on", "back"]);
    assert_eq!(scene.player.afk.commissions.len(), 3);
    assert!(scene.player.afk.commissions.iter().all(|c| c.accepted));
    let status = afk_statuses(&accepted);
    assert_eq!(status.len(), 1);
    assert!(status[0].commissions.iter().all(|c| c.accepted));
    assert_eq!(dialogue_nodes(&back)[0].1, "ambassador/afk");
    assert!(scene.player.afk.offline.enabled);
    assert!(afk_statuses(&offline)[0].offline_enabled);
}

#[tokio::test]
async fn the_weekly_page_claims_a_weekly_activity_chest_into_the_ledger() {
    // Arrange
    let mut scene = scene(0).await;
    scene.player.welfare.week_points = 320;
    let npc_id = scene.npc_id.clone();
    let opened = send(&mut scene, C2sMsg::TalkToNpc { npc_id }).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();
    let weekly = send(
        &mut scene,
        choose(&interaction, "ambassador/main", "weekly"),
    )
    .await;
    let weekly_choices: Vec<String> = dialogue_nodes(&weekly)[0]
        .3
        .iter()
        .map(|choice| choice.id.clone())
        .collect();

    // Act
    let claimed = send(
        &mut scene,
        choose(&interaction, "ambassador/weekly", "weekly_chest:0"),
    )
    .await;
    crate::rewards::session::flush_pending_grants(&mut scene.player, &scene.world).await;

    // Assert
    assert_eq!(weekly_choices[0], "weekly_chest:0");
    let status = statuses(&claimed);
    assert_eq!(status[0].result, WelfareResult::Claimed);
    assert!(status[0].weekly_chests[0].claimed);
    assert_eq!(status[0].week_points, 320);
    let world = scene.world.lease().await;
    let row = world.reward_ledger_recent.back().expect("ledger row");
    assert!(row.source.starts_with("weekly_activity:week="));
}

#[tokio::test]
async fn the_goals_page_lists_and_claims_a_reached_achievement() {
    // Arrange
    let mut scene = scene(0).await;
    scene.player.tower.all_time_best_floor = 10;
    let npc_id = scene.npc_id.clone();
    let opened = send(&mut scene, C2sMsg::TalkToNpc { npc_id }).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();
    let goals = send(&mut scene, choose(&interaction, "ambassador/main", "goals")).await;
    let goal_choices: Vec<String> = dialogue_nodes(&goals)[0]
        .3
        .iter()
        .map(|choice| choice.id.clone())
        .collect();

    // Act
    let claimed = send(
        &mut scene,
        choose(&interaction, "ambassador/goals", "achievement:tower_10"),
    )
    .await;

    // Assert
    assert!(goal_choices.contains(&"achievement:tower_10".to_owned()));
    let status = statuses(&claimed);
    assert_eq!(status[0].result, WelfareResult::Claimed);
    let tower_10 = status[0]
        .achievements
        .iter()
        .find(|achievement| achievement.id == "tower_10")
        .expect("listed");
    assert!(tower_10.achieved && tower_10.claimed);
    assert!(scene.player.goals.achievement("tower_10").unwrap().claimed);
}

#[tokio::test]
async fn welfare_request_claims_an_achievement_by_key() {
    // Arrange
    let mut scene = scene(0).await;
    scene.player.goals.ghost_king_kills = 1;

    // Act
    let frames = send(
        &mut scene,
        C2sMsg::WelfareRequest {
            action: WelfareAction::ClaimAchievement,
            tier: 0,
            key: "siege_ghost_king".into(),
        },
    )
    .await;

    // Assert
    let status = statuses(&frames);
    assert_eq!(status[0].result, WelfareResult::Claimed);
    assert!(scene.player.tower.titles.contains(&"斩鬼英雄".to_owned()));
}

#[tokio::test]
async fn welfare_request_refuses_an_unreached_weekly_chest() {
    // Arrange
    let mut scene = scene(0).await;

    // Act
    let frames = send(
        &mut scene,
        C2sMsg::WelfareRequest {
            action: WelfareAction::ClaimWeekly,
            tier: 2,
            key: String::new(),
        },
    )
    .await;

    // Assert
    let status = statuses(&frames);
    assert_eq!(status[0].result, WelfareResult::NotReached);
    assert_eq!(status[0].message, "还没有达到领取条件。");
}

// ── 活动任务: 今日日常 → task log ────────────────────────────────────────────

fn task_snapshots(
    frames: &[Frame],
) -> Vec<(
    Vec<xlqy3_shared::models::TaskLifecycleRecord>,
    Vec<xlqy3_shared::models::TaskObjectiveRecord>,
)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            Frame::Message(S2cMsg::TaskSnapshot {
                records,
                objectives,
                ..
            }) => Some((records.clone(), objectives.clone())),
            _ => None,
        })
        .collect()
}

/// Open 今日日常 with today's 每日委托 rolled: (interaction, page choice ids).
async fn open_daily(scene: &mut Scene) -> (String, Vec<String>) {
    {
        let mut world = scene.world.lease().await;
        world.afk.commissions = Some(crate::afk::declaration::production_for_tests(
            &world.data.items,
        ));
    }
    let npc_id = scene.npc_id.clone();
    let opened = send(scene, C2sMsg::TalkToNpc { npc_id }).await;
    let interaction = dialogue_nodes(&opened)[0].0.clone();
    let page = send(scene, choose(&interaction, "ambassador/main", "daily")).await;
    let nodes = dialogue_nodes(&page);
    assert_eq!(nodes[0].1, "ambassador/daily");
    let choices = nodes[0].3.iter().map(|choice| choice.id.clone()).collect();
    (interaction, choices)
}

#[tokio::test]
async fn the_daily_page_offers_each_commission_and_the_weekly_goal() {
    // Arrange
    let mut scene = scene(0).await;

    // Act
    let (_, choices) = open_daily(&mut scene).await;

    // Assert
    let commission_rows: Vec<_> = scene
        .player
        .afk
        .commissions
        .iter()
        .map(|commission| format!("activity:commission/{}", commission.id))
        .collect();
    assert_eq!(commission_rows.len(), 3);
    let mut expected = commission_rows;
    expected.push("activity:weekly/active".into());
    expected.push("back".into());
    assert_eq!(choices, expected);
}

#[tokio::test]
async fn accepting_a_daily_commission_sends_it_to_the_task_log() {
    // Arrange
    let mut scene = scene(0).await;
    let (interaction, choices) = open_daily(&mut scene).await;
    let row = choices[0].clone();

    // Act
    let accepted = send(&mut scene, choose(&interaction, "ambassador/daily", &row)).await;

    // Assert
    let snapshots = task_snapshots(&accepted);
    assert_eq!(snapshots.len(), 1, "one task snapshot with the accept");
    let (records, objectives) = &snapshots[0];
    let task_id = row.clone();
    let record = records
        .iter()
        .find(|record| record.id == task_id)
        .expect("activity row");
    assert!(record.activity);
    assert_eq!(record.task_type, "活动任务");
    let objective = objectives
        .iter()
        .find(|objective| objective.task_id == task_id)
        .expect("objective");
    let commission = &scene.player.afk.commissions[0];
    assert!(commission.accepted);
    assert_eq!(
        (objective.progress, objective.required),
        (0, u32::from(commission.required))
    );
    assert_eq!(objective.target, commission.target);
    assert_eq!(dialogue_nodes(&accepted)[0].1, "ambassador/info");
    assert!(afk_statuses(&accepted)[0].commissions[0].accepted);
}

#[tokio::test]
async fn abandoning_an_activity_task_from_the_task_log_removes_it() {
    // Arrange
    let mut scene = scene(0).await;
    let (interaction, choices) = open_daily(&mut scene).await;
    let accepted = send(
        &mut scene,
        choose(&interaction, "ambassador/daily", &choices[0]),
    )
    .await;
    let revision = task_snapshots(&accepted)[0]
        .0
        .iter()
        .find(|record| record.id == choices[0])
        .unwrap()
        .revision;

    // Act
    let abandoned = send(
        &mut scene,
        C2sMsg::TaskCommand {
            task_id: choices[0].clone(),
            kind: xlqy3_shared::models::TaskCommandKind::Abandon,
            expected_revision: revision,
        },
    )
    .await;

    // Assert
    let snapshots = task_snapshots(&abandoned);
    assert!(snapshots[0].0.iter().all(|record| !record.activity));
    assert!(!scene.player.afk.commissions[0].accepted);
}
