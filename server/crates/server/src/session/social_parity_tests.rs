//! Social parity (2026-11-17): the in-process command path for chat fees,
//! guild creation costs, friend capacity and the rejected legacy marriage
//! commands, each checked against the selected Windows server.

use super::*;
use crate::world::World;
use std::collections::HashSet;
use xlqy3_shared::encode::{decode_c2s, encode_c2s};

const MAP: &str = "杭州城";

fn world() -> SharedWorld {
    let mut world = World::new(
        HashMap::new(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    );
    world
        .maps
        .insert(MAP.into(), crate::world::MapInstance::new(MAP.into()));
    crate::world::share(world)
}

fn character(name: &str, level: u8, gold: u64) -> PlayerState {
    let mut player = PlayerState {
        name: name.into(),
        location: xlqy3_shared::models::PlayerLocation {
            map: MAP.into(),
            x: 500,
            y: 400,
            ..Default::default()
        },
        progress: xlqy3_shared::models::PlayerProgress {
            level: level,
            ..Default::default()
        },
        wallet: xlqy3_shared::models::PlayerWallet {
            gold: gold,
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
    };
    if player.inventory.bag.is_empty() {
        player.inventory.bag = vec![None; 200];
    }
    player
}

/// Register `player` as a connected link and return its message receiver.
async fn connect(
    world: &SharedWorld,
    player: &PlayerState,
) -> tokio::sync::mpsc::UnboundedReceiver<S2cMsg> {
    let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
    let mut world = world.lease().await;
    world.online.insert(player.name.clone(), player.clone());
    world.mailboxes.messages.attach(player.name.clone(), sender);
    receiver
}

async fn command(request: C2sMsg, player: &mut PlayerState, world: &SharedWorld) -> Vec<S2cMsg> {
    let request = decode_c2s(&encode_c2s(&request)).expect("typed command");
    let mut response = crate::session::Out::new();
    let mut visibility = SessionVisibility::new(
        &player.name,
        &player.location.map,
        player.location.x,
        player.location.y,
        &[],
    );
    handle_msg_inner(
        request,
        CommandOrigin::Client,
        player,
        world,
        &mut response,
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
    .expect("social command");
    let frames = crate::session::outgoing::game_messages(&response);
    frames
}

fn system_texts(frames: &[S2cMsg]) -> Vec<String> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            S2cMsg::Chat { channel, text, .. }
                if *channel == xlqy3_shared::chat_channel::SYSTEM =>
            {
                Some(text.clone())
            }
            _ => None,
        })
        .collect()
}

fn world_line(text: &str) -> C2sMsg {
    C2sMsg::Chat {
        channel: xlqy3_shared::chat_channel::WORLD,
        text: text.into(),
        to: String::new(),
    }
}

#[tokio::test]
async fn world_chat_charges_the_source_fee_and_reaches_other_links() {
    // Arrange
    let shared = world();
    let mut speaker = character("喊话甲", 20, 150);
    let listener = character("听众乙", 20, 0);
    let _own = connect(&shared, &speaker).await;
    let mut inbox = connect(&shared, &listener).await;

    // Act
    let frames = command(world_line("收购宝石"), &mut speaker, &shared).await;

    // Assert
    assert_eq!(speaker.wallet.gold, 50);
    assert!(frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::GoldUpdate { gold: 50, .. })));
    assert!(matches!(
        inbox.try_recv(),
        Ok(S2cMsg::Chat { from, text, .. }) if from == "喊话甲" && text == "收购宝石"
    ));
}

#[tokio::test]
async fn repeated_world_line_is_refused_without_a_second_charge() {
    // Arrange
    let shared = world();
    let mut speaker = character("喊话甲", 20, 1_000);
    let listener = character("听众乙", 20, 0);
    let _own = connect(&shared, &speaker).await;
    let mut inbox = connect(&shared, &listener).await;
    command(world_line("收购宝石"), &mut speaker, &shared).await;
    let _ = inbox.try_recv();

    // Act
    let frames = command(world_line("收购宝石"), &mut speaker, &shared).await;

    // Assert
    assert_eq!(speaker.wallet.gold, 900);
    assert_eq!(system_texts(&frames), ["世界频道禁止在1分钟内重复发言"]);
    assert!(inbox.try_recv().is_err());
}

#[tokio::test]
async fn world_chat_without_gold_is_refused_and_not_delivered() {
    // Arrange
    let shared = world();
    let mut speaker = character("喊话甲", 20, 99);
    let listener = character("听众乙", 20, 0);
    let _own = connect(&shared, &speaker).await;
    let mut inbox = connect(&shared, &listener).await;

    // Act
    let frames = command(world_line("收购宝石"), &mut speaker, &shared).await;

    // Assert
    assert_eq!(system_texts(&frames), ["金钱不足，无法进行公聊"]);
    assert_eq!(speaker.wallet.gold, 99);
    assert!(inbox.try_recv().is_err());
}

#[tokio::test]
async fn legacy_marry_command_is_rejected_without_linking_partners() {
    // Arrange
    let shared = world();
    let mut groom = character("新郎", 40, 50_000);
    groom.relations.favor = 30_000;
    let mut bride = character("新娘", 40, 50_000);
    bride.relations.favor = 30_000;
    let _groom = connect(&shared, &groom).await;
    let _bride = connect(&shared, &bride).await;

    // Act
    let frames = command(
        C2sMsg::Marry {
            partner: bride.name.clone(),
        },
        &mut groom,
        &shared,
    )
    .await;

    // Assert
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::MarryResult { ok: false, reason, .. }
            if reason == crate::marriage::LEGACY_COMMAND_REJECTION
    )));
    assert!(!groom.relations.married);
    assert_eq!(groom.wallet.gold, 50_000);
    assert!(shared.lease().await.pending_marriage_proposals.is_empty());
}

fn create_guild(name: &str) -> C2sMsg {
    C2sMsg::GuildCreate {
        client_request_id: 1,
        expected_revision: 0,
        name: name.into(),
    }
}

#[tokio::test]
async fn guild_creation_is_free_for_a_level_one_player() {
    // Arrange
    let shared = world();
    let mut founder = character("帮主甲", 1, 0);
    let bag_before = format!("{:?}", founder.inventory.bag);
    let _own = connect(&shared, &founder).await;

    // Act
    let frames = command(create_guild("青云会"), &mut founder, &shared).await;

    // Assert
    assert!(frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::GuildCommandResult { ok: true, .. })));
    assert_eq!((founder.wallet.gold, founder.standing.fame), (0, 0));
    assert_eq!(format!("{:?}", founder.inventory.bag), bag_before);
    assert_eq!(founder.relations.guild_name, "青云会");
    assert!(shared.lease().await.guilds.guilds.contains_key("青云会"));
}

#[tokio::test]
async fn guild_creation_rejects_a_founder_already_in_a_guild() {
    // Arrange
    let shared = world();
    let mut founder = character("帮主甲", 1, 0);
    founder.relations.guild_name = "旧帮".into();
    let _own = connect(&shared, &founder).await;

    // Act
    let frames = command(create_guild("青云会"), &mut founder, &shared).await;

    // Assert
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::GuildCommandResult { ok: false, reason, .. } if reason == "你已经在帮派里了"
    )));
    assert!(!shared.lease().await.guilds.guilds.contains_key("青云会"));
}

#[tokio::test]
async fn friend_request_to_a_full_list_uses_the_source_capacity_message() {
    // Arrange
    let shared = world();
    let mut requester = character("求友甲", 20, 0);
    let mut target = character("满员乙", 20, 0);
    target.relations.friends = (0..crate::social::SOURCE_MAX_FRIENDS)
        .map(|index| format!("友{index}"))
        .collect();
    let _own = connect(&shared, &requester).await;
    let mut inbox = connect(&shared, &target).await;

    // Act
    let frames = command(
        C2sMsg::FriendAdd {
            name: target.name.clone(),
        },
        &mut requester,
        &shared,
    )
    .await;

    // Assert
    assert_eq!(system_texts(&frames), ["对方的好友人数已满"]);
    assert!(inbox.try_recv().is_err());
    assert!(shared.lease().await.pending_friend_invites.is_empty());
}

#[tokio::test]
async fn friend_request_to_a_target_who_already_lists_the_requester_commits_at_once() {
    // Arrange: Friend.cpp:236-240 AddFriendPassive answers 加为好友 itself.
    let shared = world();
    let mut requester = character("求友甲", 20, 0);
    let mut target = character("旧友乙", 20, 0);
    set_ordinary_friend(&mut target, &requester.name, true);
    let _own = connect(&shared, &requester).await;
    let mut inbox = connect(&shared, &target).await;

    // Act
    let frames = command(
        C2sMsg::FriendAdd {
            name: target.name.clone(),
        },
        &mut requester,
        &shared,
    )
    .await;

    // Assert
    assert_eq!(requester.relations.friends, vec![target.name.clone()]);
    assert_eq!(system_texts(&frames), ["旧友乙成为了你的好友"]);
    assert!(frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::FriendList { .. })));
    assert!(inbox.try_recv().is_err());
    assert!(shared.lease().await.pending_friend_invites.is_empty());
}

#[tokio::test]
async fn friend_profile_relation_defaults_to_none_for_an_ordinary_friend() {
    // Arrange: UserDataLog.cpp:181 reads 关系 with the default "无".
    let shared = world();
    let mut viewer = character("看友甲", 20, 0);
    let friend = character("好友乙", 20, 0);
    set_ordinary_friend(&mut viewer, &friend.name, true);
    let _own = connect(&shared, &viewer).await;
    let _friend = connect(&shared, &friend).await;

    // Act
    let frames = command(
        C2sMsg::FriendInspect {
            name: friend.name.clone(),
        },
        &mut viewer,
        &shared,
    )
    .await;

    // Assert
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::FriendProfile { relation, .. } if relation == "无"
    )));
}

const GUILD: &str = "测试帮派";

/// A funded guild led by `帮主甲`, who has invited `新人乙`.
async fn guild_with_invitation(shared: &SharedWorld) -> (PlayerState, PlayerState) {
    let mut leader = character("帮主甲", 20, 100_000);
    leader.standing.fame = 30;
    let invited = character("新人乙", 20, 0);
    let mut w = shared.lease().await;
    w.guilds.create(GUILD, &mut leader).expect("guild");
    w.guilds.guilds.get_mut(GUILD).unwrap().money = 10_000;
    w.guilds
        .invite(&leader, &invited, u64::MAX)
        .expect("invitation");
    drop(w);
    (leader, invited)
}

fn accept_guild_invitation() -> C2sMsg {
    C2sMsg::GuildInvitationDecision {
        client_request_id: 7,
        expected_revision: 0,
        guild_name: GUILD.into(),
        decision: xlqy3_shared::models::GuildDecision::Accept,
    }
}

#[tokio::test]
async fn accepting_a_guild_invitation_needs_the_inviter_on_the_same_map() {
    // Arrange: AgreeJoinGroup (GameMain.cpp:9686-9693) looks in Spc->m_Map.
    let shared = world();
    let (mut leader, mut invited) = guild_with_invitation(&shared).await;
    leader.location.map = "苏州城".into();
    let _leader = connect(&shared, &leader).await;
    let _own = connect(&shared, &invited).await;

    // Act
    let frames = command(accept_guild_invitation(), &mut invited, &shared).await;

    // Assert
    assert!(invited.relations.guild_name.is_empty());
    assert!(frames.iter().any(|frame| matches!(
        frame,
        S2cMsg::GuildCommandResult { ok: false, reason, .. } if reason == "对方不在当前地图"
    )));
}

#[tokio::test]
async fn accepting_a_guild_invitation_beside_the_inviter_joins() {
    // Arrange
    let shared = world();
    let (leader, mut invited) = guild_with_invitation(&shared).await;
    let _leader = connect(&shared, &leader).await;
    let _own = connect(&shared, &invited).await;

    // Act
    command(accept_guild_invitation(), &mut invited, &shared).await;

    // Assert
    assert_eq!(invited.relations.guild_name, GUILD);
}

#[tokio::test]
async fn inspecting_a_guild_finds_the_target_only_on_the_viewer_map() {
    // Arrange: SeeGroup (GameMain.cpp:9507-9531) searches Map->m_SpcList.
    let shared = world();
    let (mut leader, mut viewer) = guild_with_invitation(&shared).await;
    leader.location.map = "苏州城".into();
    let _leader = connect(&shared, &leader).await;
    let _own = connect(&shared, &viewer).await;

    // Act
    let frames = command(
        C2sMsg::GuildInspect {
            client_request_id: 9,
            target: leader.name.clone(),
        },
        &mut viewer,
        &shared,
    )
    .await;

    // Assert
    assert!(!frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::GuildInfo { .. })));
    assert!(frames
        .iter()
        .any(|frame| matches!(frame, S2cMsg::GuildCommandResult { ok: false, .. })));
}
