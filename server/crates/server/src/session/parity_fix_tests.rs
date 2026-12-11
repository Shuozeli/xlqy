//! Parity review S5, S11 and T5: login-time duplicate-account and client
//! version refusals (GameMain.cpp RecvLogin) and the source's silent NPC with
//! no talk script.

use super::*;
use crate::{
    passability::PassabilityMap,
    world::{ActiveCharacterSession, World},
};
use xlqy3_shared::models::{EntityInteraction, EntityKind, NpcTemplate};

const ACCOUNT: &str = "parityaccount";

fn shared_world() -> SharedWorld {
    crate::world::share(World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        crate::mounts::MountCatalogue::default(),
    ))
}

async fn claim_account(world: &SharedWorld, character: &str) {
    world.lease().await.owners.linked.insert(
        character.into(),
        engine_session::online::Linked {
            account: ACCOUNT.into(),
            token: "parity-token".into(),
            link: ActiveCharacterSession {
                screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                dialogue_selection: 0,
                takeover: Default::default(),
                locale: Default::default(),
            },
        },
    );
}

fn refusal_reason(step: LoginStep) -> Option<String> {
    match step {
        LoginStep::Refused(S2cMsg::LoginFail { reason }) => Some(reason),
        _ => None,
    }
}

#[tokio::test]
async fn login_refuses_an_outdated_client_version_before_any_account_check() {
    // Arrange
    let world = shared_world();
    claim_account(&world, "在线角色").await;
    let login = C2sMsg::Login {
        account: ACCOUNT.into(),
        password: "irrelevant".into(),
        version: xlqy3_shared::LOGIN_VERSION + 1,
        client_kind: xlqy3_shared::models::ClientKind::Unspecified,
        locale: Default::default(),
    };

    // Act
    let step = login_step(login, &world, "invalid://no-storage")
        .await
        .expect("login step");

    // Assert
    assert_eq!(
        refusal_reason(step).as_deref(),
        Some("客户端版本已经过期，请更新客户端")
    );
}

/// Version 1 is every client released before the engine envelope (0.8.25
/// and older): since 2026-12-05 they are told to update, at login and at a
/// remembered-login resume alike.
#[tokio::test]
async fn clients_from_before_the_engine_envelope_are_told_to_update() {
    // Arrange
    let world = shared_world();
    let login = C2sMsg::Login {
        account: ACCOUNT.into(),
        password: "irrelevant".into(),
        version: 1,
        client_kind: xlqy3_shared::models::ClientKind::Unspecified,
        locale: Default::default(),
    };
    let resume = C2sMsg::Resume {
        token: "0f".repeat(32),
        version: 1,
        client_kind: xlqy3_shared::models::ClientKind::Unspecified,
        locale: Default::default(),
    };

    // Act
    let refusals = [
        refusal_reason(
            login_step(login, &world, "invalid://no-storage")
                .await
                .expect("login"),
        ),
        refusal_reason(
            login_step(resume, &world, "invalid://no-storage")
                .await
                .expect("resume"),
        ),
    ];

    // Assert
    assert_eq!(
        refusals,
        [
            Some("客户端版本已经过期，请更新客户端".to_owned()),
            Some("客户端版本已经过期，请更新客户端".to_owned()),
        ]
    );
}

#[tokio::test]
async fn legacy_login_right_after_a_takeover_is_refused_as_already_online() {
    // Arrange
    let world = shared_world();
    claim_account(&world, "在线角色").await;
    world
        .lease()
        .await
        .recent_takeovers
        .record(ACCOUNT, tokio::time::Instant::now());
    let login = C2sMsg::Login {
        account: ACCOUNT.to_uppercase(),
        password: "irrelevant".into(),
        version: xlqy3_shared::LOGIN_VERSION,
        client_kind: xlqy3_shared::models::ClientKind::Unspecified,
        locale: Default::default(),
    };

    // Act
    let step = login_step(login, &world, "invalid://no-storage")
        .await
        .expect("login step");

    // Assert
    assert_eq!(
        refusal_reason(step).as_deref(),
        Some("您要登录的帐号已经在线")
    );
}

#[tokio::test]
async fn account_grace_reports_offline_immediately_without_an_active_session() {
    // Arrange
    let world = shared_world();
    let started = tokio::time::Instant::now();

    // Act
    let online = account_online_after_grace(&world, ACCOUNT, Duration::from_secs(5)).await;

    // Assert
    assert!(!online);
    assert!(started.elapsed() < Duration::from_secs(1));
}

#[tokio::test]
async fn account_grace_accepts_a_previous_session_released_within_the_grace() {
    // Arrange
    let world = shared_world();
    claim_account(&world, "旧连接角色").await;
    let releasing = world.clone();
    let release = tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        releasing.lease().await.owners.linked.remove("旧连接角色");
    });

    // Act
    let online = account_online_after_grace(&world, ACCOUNT, Duration::from_secs(5)).await;

    // Assert
    release.await.expect("release task");
    assert!(!online);
}

#[tokio::test]
async fn account_grace_reports_online_when_the_session_outlives_the_grace() {
    // Arrange
    let world = shared_world();
    claim_account(&world, "在线角色").await;

    // Act
    let online = account_online_after_grace(&world, ACCOUNT, Duration::from_millis(120)).await;

    // Assert
    assert!(online);
}

#[test]
fn account_release_grace_is_two_seconds() {
    // Arrange
    let expected = Duration::from_secs(2);

    // Act
    let grace = ACCOUNT_RELEASE_GRACE;

    // Assert
    assert_eq!(grace, expected);
}

#[tokio::test]
async fn talking_to_an_npc_without_a_talk_script_does_nothing_beyond_facing_it() {
    // Arrange
    const MAP: &str = "parity-talk-map";
    let template = NpcTemplate {
        template_id: crate::world::template_id_for_name("无脚本路人"),
        name: "无脚本路人".into(),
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
    world.spawn_map(MAP, &[(template_id, 1, 1_000, 1_000)]);
    let npc_id = world.maps[MAP].npcs[0].id.clone();
    let mut player = PlayerState {
        name: "对话测试者".into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 1_040,
            y: 1_020,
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
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: 123,
            ..Default::default()
        },
        actor: xlqy3_shared::models::ActorState {
            entity_state: EntityState::Stand,
            ..Default::default()
        },
        ..PlayerState::default()
    };
    world.online.insert(player.name.clone(), player.clone());
    let world = crate::world::share(world);
    let mut visibility =
        SessionVisibility::new(&player.name, MAP, player.location.x, player.location.y, &[]);
    let before = player.clone();
    let mut bytes = crate::session::Out::new();

    // Act
    handle_msg(
        C2sMsg::TalkToNpc {
            npc_id: npc_id.clone(),
        },
        &mut player,
        &world,
        "invalid://no-storage",
        &mut bytes,
        &mut None,
        &mut visibility,
    )
    .await
    .expect("talk to scriptless npc");

    // Assert
    let frames = crate::session::outgoing::game_messages(&bytes);
    assert!(
        frames.iter().all(|frame| matches!(
            frame,
            S2cMsg::ActionResult {
                kind: ActionKind::Interact,
                result: ActionResultKind::Accepted,
                target_id,
                ..
            } if *target_id == npc_id
        )),
        "unexpected frames: {frames:?}"
    );
    assert_eq!(frames.len(), 1);
    assert_eq!(player.wallet.gold, before.wallet.gold);
    assert_eq!(player.progress.exp, before.progress.exp);
    assert_eq!(player.quests.task_vars, before.quests.task_vars);
    assert!(player.inventory.bag.iter().all(Option::is_none));
    assert!(!world
        .lease()
        .await
        .task_dialogues
        .contains_key(&player.name));
}
