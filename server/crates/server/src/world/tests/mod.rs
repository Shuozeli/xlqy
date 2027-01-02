#![cfg(test)]

mod blocked_origin;
mod debug_combat_showcase;
mod debug_preview_position;
mod debug_resource_showcase;
mod hangzhou_relocation;
mod hangzhou_talk_approach;
mod lock_and_memory;
mod npc_motion;
mod npc_wander;
mod owned_selection;
mod pickup_showcase;
mod pickup_unreachable;
mod walk_through;
use super::*;
use chrono::TimeZone;
use rand::SeedableRng;
use xlqy3_shared::models::TeamMember;
use xlqy3_shared::wu_xing::WuXing;

fn template(name: &str) -> NpcTemplate {
    NpcTemplate {
        template_id: template_id_for_name(name),
        npc_list_backed: false,
        entity_kind: EntityKind::Enemy,
        chr_file: "/char/test.chr".to_string(),
        death_script: String::new(),
        interaction: EntityInteraction::PassiveAttack,
        source_action: 1,
        source_type: 0,
        source_class: 0,
        source_wu_xing: 0,
        fixed_position: false,
        name: name.to_string(),
        level: 3,
        life_max: 100,
        accuracy: 10,
        dodge: 10,
        phys_atk: 10,
        phys_def: 5,
        magic_atk: 0,
        magic_def: 0,
        fire_atk: 0,
        fire_def: 0,
        lightning_atk: 0,
        lightning_def: 0,
        ice_atk: 0,
        ice_def: 0,
        poison_atk: 0,
        poison_def: 0,
        element: WuXing::None,
        speed: 2,
        flying: false,
        attack_interval_secs: 2,
        magic_count: 0,
        magic_level: 0,
        magic_interval_secs: 2,
        magic_files: Vec::new(),
        behavior: 1,
        source_respawn_secs: 30,
        respawn_secs: 30,
        min_drop_count: 1,
        max_drop_count: 1,
        immune_slow: false,
        immune_fixup: false,
        immune_faint: false,
        exp_reward: 10,
        drop_table: String::new(),
    }
}

fn instance(name: &str, spawn_id: &str) -> NpcInstance {
    NpcInstance {
        id: runtime_entity_id(spawn_id),
        spawn_id: spawn_id.to_string(),
        entity_kind: EntityKind::Enemy,
        chr_file: "/char/test.chr".to_string(),
        direction: 3,
        state: EntityState::Stand,
        interaction: EntityInteraction::PassiveAttack,
        source_action: 1,
        anchor_x: 160,
        anchor_y: 180,
        has_anchor: true,
        home_x: 10,
        home_y: 20,
        provenance: NpcSpawnProvenance::default(),
        template: Arc::new(template(name)),
        element: WuXing::None,
        hp: 100,
        x: 10,
        y: 20,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        owner_name: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        pet_species: String::new(),
        transmog_skin: String::new(),
    }
}

#[test]
fn placement_only_npcs_keep_the_source_talk_action() {
    // Arrange: LoadMapNpc never reads 行为 from .npc files
    // (GameMain.cpp:2673-2674), so NPCs absent from NpcList.txt stay
    // ACT_TALK (杭州城 大壮, the 迷宫小妖 maze guides, 仙霞岭 妖狐).
    let data_dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");

    // Act
    let templates = load_npc_templates(&data_dir).expect("load templates");

    // Assert
    let placement_only = templates
        .values()
        .filter(|template| {
            !template.npc_list_backed && !template.template_id.starts_with("npc-template/v3/")
        })
        .collect::<Vec<_>>();
    assert!(placement_only.len() > 900);
    for template in placement_only {
        assert_eq!(
            (
                template.entity_kind,
                template.interaction,
                template.source_action
            ),
            (EntityKind::FriendlyNpc, EntityInteraction::Talk, 0),
            "{}",
            template.template_id
        );
    }
}

#[test]
fn repeated_runtime_slots_share_one_source_template_allocation() {
    // Arrange
    let source = template("共享模板怪");
    let template_id = source.template_id.clone();
    let mut world = World::new(
        HashMap::from([(template_id.clone(), source)]),
        crate::skills::SkillCatalogue::default(),
        PassabilityMap::new(),
        MountCatalogue::default(),
    );

    // Act
    world.spawn_map("内存回归图", &[(template_id, 2, 64, 64)]);

    // Assert
    let slots = &world.maps["内存回归图"].npcs;
    assert_eq!(slots.len(), 2);
    assert!(Arc::ptr_eq(&slots[0].template, &slots[1].template));
    assert_eq!(Arc::strong_count(&slots[0].template), 3);
}

#[test]
fn replacing_debug_actor_retires_companion_target_before_id_reuse() {
    // Arrange
    let target_id = runtime_entity_id("npc-spawn/debug-preview/actor");
    let mut map = MapInstance::new("调试目标图".into());
    let mut pet = instance("雪刃虎", "pet/测试者");
    pet.entity_kind = EntityKind::Pet;
    pet.owner_name = "测试者".into();
    pet.state = EntityState::Attack;
    pet.owned_target_id.clone_from(&target_id);
    map.npcs.push(pet);

    // Act
    map.retire_debug_actor_target(&target_id);

    // Assert
    assert!(map.npcs[0].owned_target_id.is_empty());
    assert_eq!(map.npcs[0].state, EntityState::Stand);
}

fn validation_world() -> World {
    let mounts = MountCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
        .expect("source mounts");
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        passability,
        mounts,
    )
}

fn connected_chat_player(world: &mut World, name: &str, map: &str, x: u16, y: u16) -> PlayerState {
    let mut player = PlayerState {
        name: name.to_string(),
        map: map.to_string(),
        x,
        y,
        level: 20,
        ..PlayerState::default()
    };
    player.life = 100;
    player.life_max = 100;
    world.online.insert(name.to_string(), player.clone());
    let (sender, _receiver) = tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.messages.attach(name.to_string(), sender);
    player
}

/// `GameMain.cpp:10072` reads the guild member row's 称号 into `Spc->m_Title`
/// and `SetSpcTitle` (`GameMain.cpp:10203`) broadcasts it to the map, where
/// `KmMpc::DrawMenpai` paints `帮派名[称号]` above the actor.
///
/// The original keeps the guild name in a field *named* `m_Menpai`
/// (`GameMain.cpp:3513` uses it as the guild-list key). We deliberately split
/// 门派 from 帮派, so the actor label must carry the guild fields — reusing
/// `NpcView.menpai` would publish the sect name instead.
#[test]
fn player_view_publishes_the_guild_name_and_title_separately_from_the_sect() {
    // Arrange
    let mut player = PlayerState {
        name: "帮众甲".into(),
        menpai: "儒家".into(),
        guild_name: "临安盟".into(),
        guild_title: "护法".into(),
        ..PlayerState::default()
    };
    player.life_max = 100;
    let catalogue = crate::skills::SkillCatalogue::default();

    // Act
    let view = player_view_with(&player, &catalogue, None);

    // Assert
    assert_eq!(view.guild_name, "临安盟");
    assert_eq!(view.guild_title, "护法");
    assert_eq!(view.menpai, "儒家", "门派 must not be overwritten by 帮派");
}

/// `KmMpc::DrawMenpai` returns before painting when `m_Menpai[0] == 0`, so a
/// player with no guild publishes no label at all — an empty title alone
/// still renders as `帮派名[]` for a guilded player.
#[test]
fn a_player_without_a_guild_publishes_no_label_fields() {
    // Arrange
    let mut player = PlayerState {
        name: "散人".into(),
        menpai: "道家".into(),
        ..PlayerState::default()
    };
    player.life_max = 100;
    let catalogue = crate::skills::SkillCatalogue::default();

    // Act
    let view = player_view_with(&player, &catalogue, None);

    // Assert
    assert!(view.guild_name.is_empty());
    assert!(view.guild_title.is_empty());
}

fn chat_recipients(route: SourceChatRoute) -> Vec<String> {
    match route {
        SourceChatRoute::Recipients(recipients) => recipients,
        SourceChatRoute::Unavailable(reason) => {
            panic!("expected source chat recipients, got {reason}")
        }
    }
}

#[test]
fn source_chat_route_matches_world_map_near_team_guild_and_private_topology() {
    let mut world = validation_world();
    let mut actor = connected_chat_player(&mut world, "发言者", "杭州城", 1_000, 1_000);
    let near = connected_chat_player(&mut world, "近处", "杭州城", 2_279, 1_959);
    connected_chat_player(&mut world, "横边界", "杭州城", 2_280, 1_000);
    connected_chat_player(&mut world, "纵边界", "杭州城", 1_000, 1_960);
    let mut remote = connected_chat_player(&mut world, "异地图", "洛阳城", 1_000, 1_000);

    assert_eq!(
        chat_recipients(world.source_chat_route(&actor, 0, "")),
        vec!["异地图", "横边界", "纵边界", "近处"],
    );
    assert_eq!(
        chat_recipients(world.source_chat_route(&actor, 1, "")),
        vec!["横边界", "纵边界", "近处"],
    );
    assert_eq!(
        chat_recipients(world.source_chat_route(&actor, 2, "")),
        vec!["近处"],
    );

    world.parties.create(&actor).expect("create source party");
    world
        .parties
        .accept_invite(&actor.name, &near)
        .expect("join source party");
    assert_eq!(
        chat_recipients(world.source_chat_route(&actor, 3, "")),
        vec!["近处"],
    );

    actor.fame = 30;
    actor.gold = 100;
    world
        .guilds
        .create("青云会", &mut actor)
        .expect("create source guild");
    // Arrange the source join prerequisite through the normal donation API;
    // a fresh guild has no treasury, so join cannot establish chat topology.
    world
        .guilds
        .donate(&mut actor, 100)
        .expect("fund source guild recruitment");
    world
        .guilds
        .join("青云会", &mut remote)
        .expect("join source guild");
    assert_eq!(
        chat_recipients(world.source_chat_route(&actor, 4, "")),
        vec!["异地图"],
    );
    assert_eq!(
        chat_recipients(world.source_chat_route(&actor, 5, "异地图")),
        vec!["异地图"],
    );
    assert!(chat_recipients(world.source_chat_route(&actor, 5, &actor.name)).is_empty());
}

#[test]
fn source_chat_route_rejects_unavailable_and_invalid_channels_with_source_feedback() {
    let mut world = validation_world();
    let mut actor = connected_chat_player(&mut world, "发言者", "杭州城", 1_000, 1_000);

    actor.level = 19;
    assert_eq!(
        world.source_chat_route(&actor, 0, ""),
        SourceChatRoute::Unavailable("20级以下不能使用公聊频道"),
    );
    actor.level = 9;
    assert_eq!(
        world.source_chat_route(&actor, 1, ""),
        SourceChatRoute::Unavailable("10级以下不能使用区域频道"),
    );
    actor.level = 20;
    assert_eq!(
        world.source_chat_route(&actor, 3, ""),
        SourceChatRoute::Unavailable("您还没有组队"),
    );
    assert_eq!(
        world.source_chat_route(&actor, 4, ""),
        SourceChatRoute::Unavailable("您还没有帮派"),
    );
    assert_eq!(
        world.source_chat_route(&actor, 5, ""),
        SourceChatRoute::Unavailable("没有私聊对象"),
    );
    assert_eq!(
        world.source_chat_route(&actor, 5, "离线者"),
        SourceChatRoute::Unavailable("私聊对象不在线"),
    );
    assert_eq!(
        world.source_chat_route(&actor, 6, ""),
        SourceChatRoute::Unavailable("聊天频道无效"),
    );

    let (command_tx, _command_rx) = tokio::sync::mpsc::channel(16);
    world.owners.parked.insert(
        "托管者".into(),
        engine_session::online::Parked {
            account: "managed-account".into(),
            state: ManagedCharacterHandle {
                actor_token: "managed-token".into(),
                claim_token: None,
                command_tx,
            },
        },
    );
    assert_eq!(
        world.source_chat_route(&actor, 5, "托管者"),
        SourceChatRoute::Unavailable("私聊对象不在线"),
    );
}

#[test]
fn source_chat_route_excludes_recipients_who_blocked_the_sender() {
    // Arrange
    let mut world = validation_world();
    let actor = connected_chat_player(&mut world, "发言者", "杭州城", 1_000, 1_000);
    connected_chat_player(&mut world, "接收者", "杭州城", 1_010, 1_010);
    world
        .online
        .get_mut("接收者")
        .expect("connected recipient")
        .blocked
        .push(actor.name.clone());

    // Act
    let world_chat = chat_recipients(world.source_chat_route(&actor, 0, ""));
    let private_chat = chat_recipients(world.source_chat_route(&actor, 5, "接收者"));

    // Assert
    assert!(world_chat.is_empty());
    assert!(private_chat.is_empty());
}

#[test]
fn friend_status_publication_tracks_online_map_and_disconnect() {
    let mut world = validation_world();
    let mut observer = PlayerState::default();
    observer.name = "好友观察者".into();
    observer.map = "测试地图".into();
    observer.friends = vec!["状态目标".into()].into();
    let mut target = PlayerState::default();
    target.name = "状态目标".into();
    target.map = "杭州城".into();
    world.online.insert(observer.name.clone(), observer.clone());
    world.online.insert(target.name.clone(), target.clone());
    let (sender, mut receiver) = tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world
        .mailboxes
        .messages
        .attach(observer.name.clone(), sender);
    let (target_sender, _target_receiver) =
        tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world
        .mailboxes
        .messages
        .attach(target.name.clone(), target_sender);

    assert_eq!(world.publish_friend_status(&target.name), 1);
    let S2cMsg::FriendList { friends } = receiver.try_recv().expect("online friend refresh") else {
        panic!("friend presence must use the typed private-session channel");
    };
    assert!(friends.iter().any(|friend| {
        friend.name == target.name && friend.online && friend.map == "杭州城"
    }));

    world.online.get_mut(&target.name).unwrap().map = "洛阳城".into();
    assert_eq!(world.publish_friend_status(&target.name), 1);
    let S2cMsg::FriendList { friends } = receiver.try_recv().expect("friend map refresh") else {
        panic!("friend presence must use the typed private-session channel");
    };
    assert!(friends.iter().any(|friend| {
        friend.name == target.name && friend.online && friend.map == "洛阳城"
    }));

    // The durable/in-memory player copy intentionally survives a dropped
    // connection. Only the accepted-session map defines online presence.
    world.mailboxes.messages.close(&target.name);
    assert_eq!(world.publish_friend_status(&target.name), 1);
    let S2cMsg::FriendList { friends } = receiver.try_recv().expect("offline friend refresh")
    else {
        panic!("friend presence must use the typed private-session channel");
    };
    assert!(friends
        .iter()
        .any(|friend| { friend.name == target.name && !friend.online && friend.map.is_empty() }));
}

#[test]
fn friend_status_projects_the_client_the_friend_is_online_with() {
    // Arrange
    let mut world = validation_world();
    let mut observer = PlayerState::default();
    observer.name = "好友观察者".into();
    observer.friends = vec!["网页好友".into()].into();
    let mut target = PlayerState::default();
    target.name = "网页好友".into();
    target.online_client = xlqy3_shared::models::ClientKind::Web;
    world.online.insert(observer.name.clone(), observer.clone());
    world.online.insert(target.name.clone(), target.clone());
    let (sender, mut receiver) = tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world
        .mailboxes
        .messages
        .attach(observer.name.clone(), sender);
    let (target_sender, _target_receiver) =
        tokio::sync::mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world
        .mailboxes
        .messages
        .attach(target.name.clone(), target_sender);

    // Act
    world.publish_friend_status(&target.name);

    // Assert
    let S2cMsg::FriendList { friends } = receiver.try_recv().expect("friend refresh") else {
        panic!("friend presence must use the typed private-session channel");
    };
    let friend = friends
        .iter()
        .find(|friend| friend.name == target.name)
        .unwrap();
    assert_eq!(friend.online_client, xlqy3_shared::models::ClientKind::Web);
    assert_eq!(friend.online_client.presence_label(), "网页端在线");
}

#[test]
fn committed_player_rename_rekeys_every_process_identity_projection() {
    let mut world = validation_world();
    let mut actor = PlayerState {
        name: "旧名".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        life: 100,
        life_max: 100,
        fame: 30,
        ..PlayerState::default()
    };
    world
        .guilds
        .create("测试帮", &mut actor)
        .expect("actor guild");
    world.parties.create(&actor).expect("actor party");

    let mut npc = instance("身份引用怪", "npc-spawn/identity-reference");
    npc.owner_name = actor.name.clone();
    npc.target_player = actor.name.clone();
    npc.contributions
        .push(xlqy3_shared::models::NpcContribution {
            player_name: actor.name.clone(),
            damage: 9,
        });
    let mut map = MapInstance::new(actor.map.clone());
    map.npcs.push(npc);
    map.floor_items.push(FloorItem {
        id: "floor/identity".into(),
        item: ItemSlot {
            name: "铜钱".into(),
            quantity: 1,
            ..ItemSlot::default()
        },
        x: actor.x,
        y: actor.y,
        owner: actor.name.clone(),
        protect_ticks: 30,
        life_ticks: 60,
        dropped_by_account: String::new(),
    });
    let mut map_events = map.events.subscribe();
    world.maps.insert(actor.map.clone(), map);
    world.online.insert(actor.name.clone(), actor.clone());

    let connection_id = world.register_source_connection();
    assert!(world.associate_source_connection(&connection_id, &actor.name));
    world.register_npc_detection_player(&actor.name, 17);
    world.owners.linked.insert(
        actor.name.clone(),
        engine_session::online::Linked {
            account: "actor-account".into(),
            token: "actor-token".into(),
            link: ActiveCharacterSession {
                screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                dialogue_selection: 3,
                takeover: Default::default(),
                locale: Default::default(),
            },
        },
    );
    world
        .client_script_variables
        .insert(actor.name.clone(), HashMap::from([("临时变量".into(), 4)]));
    let (managed_tx, _managed_rx) = mpsc::channel(16);
    world.owners.parked.insert(
        actor.name.clone(),
        engine_session::online::Parked {
            account: "actor-account".into(),
            state: ManagedCharacterHandle {
                actor_token: "managed-token".into(),
                claim_token: None,
                command_tx: managed_tx,
            },
        },
    );

    let (npc_hit_tx, npc_hit_rx) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world
        .mailboxes
        .npc_hits
        .attach(actor.name.clone(), npc_hit_tx);
    world
        .mailboxes
        .npc_hits
        .leave_receiver(actor.name.clone(), npc_hit_rx);
    let (combat_tx, combat_rx) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.combat.attach(actor.name.clone(), combat_tx);
    world
        .mailboxes
        .combat
        .leave_receiver(actor.name.clone(), combat_rx);
    let (recall_tx, recall_rx) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world
        .mailboxes
        .remote_recall
        .attach(actor.name.clone(), recall_tx);
    world
        .mailboxes
        .remote_recall
        .leave_receiver(actor.name.clone(), recall_rx);
    let (session_tx, mut session_rx) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world
        .mailboxes
        .messages
        .attach(actor.name.clone(), session_tx);
    world.pending_npc_hits.push(PendingNpcHit {
        remaining_ticks: 1,
        hit: NpcAggroHit {
            map_id: actor.map.clone(),
            npc_id: "entity/npc/identity".into(),
            npc_name: "身份引用怪".into(),
            target_player: actor.name.clone(),
            target_kind: NpcTargetKind::Player,
            target_entity_id: player_entity_id(&actor.name),
            attack_kind: NpcAttackKind::Physical,
            ability: String::new(),
            target_origin_x: actor.x,
            target_origin_y: actor.y,
        },
    });

    let before = world.source_connection_snapshot();
    assert_eq!(before.players[0].name, "旧名");
    assert_eq!(before.map_players["测试地图"][0].name, "旧名");

    let old_entity_id = player_entity_id(&actor.name);
    actor.name = "新名".into();
    world.publish_player_identity_rename("旧名", "新名", &actor);

    let after = world.source_connection_snapshot();
    assert_eq!(after.players[0].name, "新名");
    assert_eq!(after.player_list.players[0].name, "新名");
    assert_eq!(after.map_players["测试地图"][0].name, "新名");
    assert_eq!(world.source_connection_players[&connection_id], "新名");
    assert_eq!(world.npc_detection_order, ["新名"]);
    assert!(world.npc_detection_ticks.contains_key("新名"));
    assert!(!world.npc_detection_ticks.contains_key("旧名"));
    assert!(world.owners.linked.contains_key("新名"));
    assert!(world.owners.parked.contains_key("新名"));
    assert_eq!(world.client_script_variables["新名"]["临时变量"], 4);
    for (has_old, has_new) in [
        (
            world.mailboxes.npc_hits.is_open("旧名"),
            world.mailboxes.npc_hits.is_open("新名"),
        ),
        (
            world.mailboxes.npc_hits.has_receiver("旧名"),
            world.mailboxes.npc_hits.has_receiver("新名"),
        ),
        (
            world.mailboxes.combat.is_open("旧名"),
            world.mailboxes.combat.is_open("新名"),
        ),
        (
            world.mailboxes.combat.has_receiver("旧名"),
            world.mailboxes.combat.has_receiver("新名"),
        ),
        (
            world.mailboxes.remote_recall.is_open("旧名"),
            world.mailboxes.remote_recall.is_open("新名"),
        ),
        (
            world.mailboxes.remote_recall.has_receiver("旧名"),
            world.mailboxes.remote_recall.has_receiver("新名"),
        ),
    ] {
        assert_eq!((has_old, has_new), (false, true));
    }
    assert_eq!(world.pending_npc_hits[0].hit.target_player, "新名");
    assert_eq!(
        world.pending_npc_hits[0].hit.target_entity_id,
        player_entity_id("新名"),
    );
    let map = &world.maps["测试地图"];
    assert_eq!(map.npcs[0].owner_name, "新名");
    assert_eq!(map.npcs[0].target_player, "新名");
    assert_eq!(map.npcs[0].contributions[0].player_name, "新名");
    assert_eq!(map.floor_items[0].owner, "新名");
    assert_eq!(world.guilds.guilds["测试帮"].master, "新名");
    assert!(world.guilds.guilds["测试帮"].members.contains_key("新名"));
    let party = world
        .parties
        .find_by_member_mut("新名")
        .expect("renamed party");
    assert_eq!(party.leader(), "新名");
    assert_eq!(party.next_round_robin().as_deref(), Some("新名"));
    assert!(world.online.contains_key("新名"));
    assert!(!world.online.contains_key("旧名"));

    assert!(matches!(
        map_events.try_recv().expect("old identity despawn"),
        S2cMsg::NpcDespawned { id } if id == old_entity_id
    ));
    assert!(matches!(
        map_events.try_recv().expect("new identity spawn"),
        S2cMsg::NpcSpawned { npc } if npc.name == "新名"
            && npc.id == player_entity_id("新名")
    ));
    assert!(matches!(
        session_rx.try_recv().expect("private renamed party update"),
        S2cMsg::TeamUpdate {
            leader, members, ..
        }
            if leader == "新名" && members[0].name == "新名"
    ));
    assert!(
        map_events.try_recv().is_err(),
        "party rename must not leak a roster packet onto the map"
    );
}

#[test]
fn marriage_proposals_rekey_and_clear_with_process_player_identity() {
    let mut world = validation_world();
    world
        .pending_marriage_proposals
        .insert("目标".into(), "求婚者".into());
    world
        .pending_marriage_proposals
        .insert("另一目标".into(), "目标".into());

    let mut player = PlayerState {
        name: "目标".into(),
        map: "测试地图".into(),
        x: 100,
        y: 100,
        life: 100,
        life_max: 100,
        ..PlayerState::default()
    };
    world.online.insert(player.name.clone(), player.clone());
    world.publish_player_identity_rename("目标", "新目标", {
        player.name = "新目标".into();
        &player
    });

    assert_eq!(
        world.pending_marriage_proposals.get("新目标"),
        Some(&"求婚者".to_string())
    );
    assert_eq!(
        world.pending_marriage_proposals.get("另一目标"),
        Some(&"新目标".to_string())
    );
    world.clear_marriage_proposals_for("新目标");
    assert!(world.pending_marriage_proposals.is_empty());
}

fn selected_summon_intent(
    owner: &str,
    skill_path: &str,
    skill_level: i32,
    owner_level: u8,
    map: &str,
    x: u16,
    y: u16,
    direction: u8,
) -> crate::summons::SourceSummonIntent {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    crate::summons::SourceSummonCatalogue::load(&data)
        .expect("selected summons")
        .resolve_intent(
            owner,
            owner_level,
            map,
            x,
            y,
            direction,
            skill_path,
            skill_level,
        )
        .expect("selected summon intent")
}

fn selected_summon_instance(owner: &str, x: u16, y: u16, direction: u8) -> NpcInstance {
    let intent = selected_summon_intent(
        owner,
        "\\Skill\\物品\\春灵幽梦.txt",
        5,
        55,
        "测试地图",
        x.saturating_add(32),
        y.saturating_add(16),
        direction,
    );
    let chr_file = intent.template.chr_file.clone();
    let mut summon = source_instance(
        intent.template,
        &format!("summon/{owner}"),
        EntityKind::Summon,
        &chr_file,
        direction,
        EntityInteraction::Unspecified,
        0,
        0,
        0,
        false,
        x,
        y,
        NpcSpawnProvenance::default(),
    );
    summon.owner_name = owner.to_string();
    summon
}

#[test]
fn source_summon_replaces_one_stable_transient_slot_and_is_late_join_visible() {
    let mut world = validation_world();
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    world.online.insert(
        "召唤者".into(),
        PlayerState {
            name: "召唤者".into(),
            level: 82,
            map: "测试地图".into(),
            x: 1_000,
            y: 1_000,
            move_direction: 6,
            ..PlayerState::default()
        },
    );
    let mut events = world.maps["测试地图"].observe();
    let winter = selected_summon_intent(
        "召唤者",
        "\\Skill\\物品\\冬灵霜华.txt",
        10,
        82,
        "测试地图",
        1_000,
        1_000,
        6,
    );
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ReplaceSummon(winter)]);

    let first = match events.try_recv().expect("summon-new event") {
        S2cMsg::NpcSpawned { npc } => npc,
        other => panic!("unexpected summon event: {other:?}"),
    };
    assert_eq!(first.entity_kind, EntityKind::Summon);
    assert_eq!(first.name, "冬灵霜华");
    assert_eq!(first.owner_name, "召唤者");
    assert_eq!(first.level, 82);
    assert_eq!((first.hp, first.hp_max), (4_509, 4_509));
    assert_eq!((first.x, first.y, first.direction), (968, 984, 6));
    assert_eq!(first.chr_file, "/char/召唤/007.chr");
    assert_eq!(
        world.maps["测试地图"]
            .visible_npcs_in(&crate::world::ClientView::player_centred(1_000, 1_000)),
        vec![first.clone()],
    );

    let summer = selected_summon_intent(
        "召唤者",
        "\\Skill\\物品\\夏灵花雨.txt",
        3,
        82,
        "测试地图",
        1_000,
        1_000,
        2,
    );
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ReplaceSummon(summer)]);
    let replacement = match events.try_recv().expect("replacement summon-new event") {
        S2cMsg::NpcSpawned { npc } => npc,
        other => panic!("unexpected replacement event: {other:?}"),
    };
    assert_eq!(replacement.id, first.id);
    assert_eq!(replacement.chr_file, "/char/召唤/008.chr");
    assert_eq!(replacement.name, "夏灵花雨");
    assert_eq!(replacement.owner_name, "召唤者");
    assert_eq!(world.maps["测试地图"].npcs.len(), 1);
    assert!(
        events.try_recv().is_err(),
        "same-map replacement has no despawn"
    );

    assert!(world.remove_owned_summon("召唤者"));
    assert!(world.maps["测试地图"].npcs.is_empty());
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcDespawned { id }) if id == first.id
    ));
    assert!(!world.remove_owned_summon("召唤者"));
}

#[test]
fn owned_summon_has_no_expiry_and_skips_map_npc_heal_respawn_before_map_leave() {
    let mut world = validation_world();
    world
        .data_mut()
        .passability
        .insert_test_map("目的地图", 64, 64, vec![0; 64 * 64]);
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    world
        .maps
        .insert("目的地图".into(), MapInstance::new("目的地图".into()));
    world.online.insert(
        "召唤者".into(),
        PlayerState {
            name: "召唤者".into(),
            level: 55,
            map: "测试地图".into(),
            x: 1_000,
            y: 1_000,
            ..PlayerState::default()
        },
    );
    let intent = selected_summon_intent(
        "召唤者",
        "\\Skill\\物品\\春灵幽梦.txt",
        5,
        55,
        "测试地图",
        1_000,
        1_000,
        0,
    );
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ReplaceSummon(intent)]);
    {
        let summon = &mut world.maps.get_mut("测试地图").unwrap().npcs[0];
        assert_eq!(
            summon.temporary_lifetime_secs, 0,
            "source Summon does not initialize a lifetime field",
        );
        summon.hp = 1;
        summon.state = EntityState::Run;
        summon.relive_timer = 1;
    }
    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let mut resets = Vec::new();
    // One hour of ordinary ten-second map lifecycle passes cannot expire,
    // heal, stand, or respawn the connection-owned slot.
    for _ in 0..360 {
        let map = world.maps.get_mut("测试地图").unwrap();
        resets.extend(map.process_source_npc_lifecycle(10, &world.data.passability, &mut rng));
        map.process_idle_npcs();
    }
    assert!(resets.is_empty());
    let summon = &world.maps["测试地图"].npcs[0];
    assert_eq!(
        (summon.hp, summon.state, summon.relive_timer),
        (1, EntityState::Run, 1)
    );

    let mut old_events = world.maps["测试地图"].observe();
    let mut new_events = world.maps["目的地图"].observe();
    world.transition_owned_summon("召唤者", "目的地图", 2_000, 1_600, 3);
    assert!(world.maps["测试地图"].npcs.is_empty());
    let moved = &world.maps["目的地图"].npcs[0];
    // Direction 3 uses (-64,+23), then FlyToSpc snaps to 64x32 centres.
    assert_eq!((moved.x, moved.y, moved.direction), (1_952, 1_616, 0));
    assert_eq!(moved.hp, 1);
    assert!(matches!(
        old_events.try_recv(),
        Ok(S2cMsg::NpcDespawned { .. })
    ));
    assert!(matches!(
        new_events.try_recv(),
        Ok(S2cMsg::NpcSpawned { npc }) if npc.id == moved.id
    ));

    world.maps.get_mut("目的地图").unwrap().npcs[0].state = EntityState::Dead;
    world.maps.get_mut("目的地图").unwrap().npcs[0].hp = 0;
    world.transition_owned_summon("召唤者", "测试地图", 1_000, 1_000, 0);
    assert!(world.maps["目的地图"].npcs.is_empty());
    assert!(world.maps["测试地图"].npcs.is_empty());
}

#[test]
fn owned_summon_map_transition_uses_local_fallback_when_source_landing_is_blocked() {
    // Arrange: the exact direction-zero FlyToSpc landing is a wall, while
    // the cell immediately above it remains passable.
    let mut world = validation_world();
    let mut destination_cells = vec![0; 64 * 64];
    let source_landing_x = 1_056_usize / 64;
    let source_landing_y = 1_008_usize / 32;
    destination_cells[source_landing_y * 64 + source_landing_x] = crate::passability::MAP_OBST;
    world
        .data_mut()
        .passability
        .insert_test_map("目的地图", 64, 64, destination_cells);
    world
        .maps
        .insert("来源地图".into(), MapInstance::new("来源地图".into()));
    world
        .maps
        .insert("目的地图".into(), MapInstance::new("目的地图".into()));
    let mut summon = selected_summon_instance("召唤者", 3_000, 3_000, 6);
    summon.hp = 123;
    let summon_id = summon.id.clone();
    world.maps.get_mut("来源地图").unwrap().npcs.push(summon);
    let mut destination_events = world.maps["目的地图"].observe();

    // Act.
    world.transition_owned_summon("召唤者", "目的地图", 1_000, 1_000, 0);

    // Assert: the living slot follows its owner, keeps its runtime life,
    // and is introduced at the nearest local passable cell.
    assert!(world.maps["来源地图"].npcs.is_empty());
    let moved = &world.maps["目的地图"].npcs[0];
    assert_eq!(moved.id, summon_id);
    assert_eq!((moved.x, moved.y), (1_056, 976));
    assert_eq!(moved.hp, 123);
    assert!(matches!(
        destination_events.try_recv(),
        Ok(S2cMsg::NpcSpawned { npc })
            if npc.id == summon_id && (npc.x, npc.y) == (1_056, 976)
    ));
}

#[test]
fn sitting_recovery_heals_only_living_standing_owned_slots() {
    let mut map = MapInstance::new("测试地图".into());
    let mut summon = selected_summon_instance("召唤者", 1_000, 1_000, 0);
    let summon_max = summon.template.life_max;
    summon.hp = summon_max - 2;
    let summon_id = summon.id.clone();

    let mut pet = instance("宠物", "npc-spawn/test/owned-pet");
    pet.entity_kind = EntityKind::Pet;
    pet.owner_name = "召唤者".into();
    pet.hp = 50;
    let pet_id = pet.id.clone();

    let mut running = selected_summon_instance("召唤者", 1_064, 1_032, 0);
    running.id.push_str("/running");
    running.hp = 1;
    running.state = EntityState::Run;

    let mut dead = instance("死亡宠物", "npc-spawn/test/dead-owned-pet");
    dead.entity_kind = EntityKind::Pet;
    dead.owner_name = "召唤者".into();
    dead.hp = 0;
    dead.state = EntityState::Dead;

    map.npcs.extend([summon, pet, running, dead]);
    let mut events = map.observe();
    assert_eq!(map.standing_pet_recovery("召唤者"), Some((50, 56)));
    let changed = map.recover_standing_owned_entities("召唤者");

    assert_eq!(
        changed
            .iter()
            .map(|npc| npc.id.as_str())
            .collect::<Vec<_>>(),
        vec![summon_id.as_str()],
    );
    assert_eq!(map.find_npc(&summon_id).unwrap().hp, summon_max);
    assert_eq!(map.find_npc(&pet_id).unwrap().hp, 50);
    assert_eq!(map.npcs[2].hp, 1);
    assert_eq!(map.npcs[3].hp, 0);
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcChanged { npc }) if npc.id == summon_id && npc.hp == summon_max
    ));
    assert!(events.try_recv().is_err());
}

#[test]
fn owned_summon_ai_warps_follows_and_keeps_walls_authoritative() {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    let owner = NpcPlayerSnapshot {
        name: "召唤者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        direction: 3,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let players = HashMap::from([(owner.name.clone(), owner.clone())]);
    let mut map = MapInstance::new("测试地图".into());
    let mut summon = selected_summon_instance("召唤者", 1_801, 1_000, 6);
    summon.owned_target_id = "npc/retained-through-warp".into();
    map.npcs.push(summon);
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    assert!(map
        .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
        .is_empty());

    let summon = &map.npcs[0];
    assert_eq!((summon.x, summon.y), (928, 1_008));
    assert_eq!(summon.direction, 6, "FlyToSpc does not turn the summon");
    assert_eq!(
        summon.owned_target_id, "npc/retained-through-warp",
        "the far-warp branch returns before target cleanup"
    );

    // Arrange: block only the source-selected landing cell while leaving
    // the immediately adjacent cells traversable.
    let mut cells = vec![0; 64 * 64];
    let blocked_x = 928_usize / 64;
    let blocked_y = 1_008_usize / 32;
    cells[blocked_y * 64 + blocked_x] = crate::passability::MAP_OBST;
    passability.insert_test_map("测试地图", 64, 64, cells);
    map.npcs[0].x = 1_801;
    map.npcs[0].y = 1_000;

    // Act: advance the same far-follow decision with the blocked source
    // cell.
    assert!(map
        .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
        .is_empty());

    // Assert: preserve the source landing preference, but fall back to the
    // nearest deterministic passable cell instead of stranding the owned
    // entity at stale coordinates.
    assert_eq!(
        (map.npcs[0].x, map.npcs[0].y),
        (928, 976),
        "a blocked source landing uses the nearest local passable cell"
    );

    // Arrange: no passable cell exists within the bounded fallback area.
    passability.insert_test_map(
        "测试地图",
        64,
        64,
        vec![crate::passability::MAP_OBST; 64 * 64],
    );
    map.npcs[0].x = 1_801;
    map.npcs[0].y = 1_000;

    // Act.
    assert!(map
        .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
        .is_empty());

    // Assert: collision remains authoritative when no local fallback is
    // available.
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (1_801, 1_000));

    passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    map.npcs[0].x = 1_401;
    map.npcs[0].y = 1_000;
    assert!(map
        .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
        .is_empty());
    assert_eq!(
        map.npcs[0].x, 1_401,
        "AI starts Run without advancing the frame clock"
    );
    map.advance_npc_routes(
        map.motion_clock + std::time::Duration::from_millis(40),
        map.motion_time_ms + 40,
        &passability,
        &HashSet::from(["召唤者".to_string()]),
    );
    assert!(
        map.npcs[0].x < 1_401,
        "strict >400 starts owner follow on the next source frame"
    );
    assert!(map.npcs[0].owned_target_id.is_empty());
    assert_eq!(map.npcs[0].state, EntityState::Run);
}

#[test]
fn owned_summon_survives_owner_death_drops_target_and_resumes_after_revival() {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    let mut target = instance("死亡前目标", "npc-spawn/summon/owner-death-target");
    target.x = 1_040;
    target.y = 1_000;
    let target_id = target.id.clone();
    let owner = NpcPlayerSnapshot {
        name: "召唤者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        direction: 0,
        basic_attack_target: target_id.clone(),
        life: 0,
        life_max: 100,
        dead: true,
        hidden: false,
    };
    let mut players = HashMap::from([(owner.name.clone(), owner)]);
    let mut summon = selected_summon_instance("召唤者", 1_000, 1_000, 0);
    let summon_id = summon.id.clone();
    let summon_life = summon.hp;
    summon.state = EntityState::Attack;
    summon.owned_target_id.clone_from(&target_id);
    let mut map = MapInstance::new("测试地图".into());
    map.npcs.extend([target, summon]);
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    assert!(map
        .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
        .is_empty());
    let summon = map.find_npc(&summon_id).expect("surviving summon slot");
    assert_eq!(summon.hp, summon_life);
    assert_eq!(summon.state, EntityState::Stand);
    assert!(summon.owned_target_id.is_empty());

    let owner = players.get_mut("召唤者").expect("dead summon owner");
    owner.dead = false;
    owner.life = owner.life_max;
    let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng);
    assert_eq!(
        attacks,
        vec![OwnedSummonAttack {
            owner_name: "召唤者".into(),
            map_id: "测试地图".into(),
            summon_id: summon_id.clone(),
            target_id: target_id.clone(),
            target_kind: EntityKind::Enemy,
            target_player: String::new(),
        }]
    );
    let summon = map.find_npc(&summon_id).expect("revived-owner summon");
    assert_eq!(summon.hp, summon_life);
    assert_eq!(summon.state, EntityState::Attack);
    assert_eq!(summon.owned_target_id, target_id);
}

#[test]
fn owned_summon_player_assist_uses_the_owner_pk_gate_and_actor_identity() {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    let target_id = player_entity_id("切磋目标");
    let owner = NpcPlayerSnapshot {
        name: "召唤者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        direction: 0,
        basic_attack_target: target_id.clone(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let target = NpcPlayerSnapshot {
        name: "切磋目标".into(),
        map: "测试地图".into(),
        x: 1_040,
        y: 1_000,
        direction: 4,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let players = HashMap::from([(owner.name.clone(), owner), (target.name.clone(), target)]);
    let mut map = MapInstance::new("测试地图".into());
    map.npcs
        .push(selected_summon_instance("召唤者", 1_000, 1_000, 0));
    let summon_id = map.npcs[0].id.clone();
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    assert!(map
        .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
        .is_empty());
    assert_eq!(map.npcs[0].owned_target_id, target_id);
    assert_eq!(map.npcs[0].state, EntityState::Stand);

    let allowed = HashSet::from([("召唤者".to_string(), "切磋目标".to_string())]);
    assert_eq!(
        map.process_owned_summon_ai(&players, &allowed, &passability, &mut rng),
        vec![OwnedSummonAttack {
            owner_name: "召唤者".into(),
            map_id: "测试地图".into(),
            summon_id: summon_id.clone(),
            target_id: target_id.clone(),
            target_kind: EntityKind::Player,
            target_player: "切磋目标".into(),
        }]
    );
    assert_eq!(map.npcs[0].state, EntityState::Attack);
    assert_eq!(map.npcs[0].owned_target_id, target_id);
}

#[tokio::test]
async fn world_tick_routes_summon_pvp_to_the_victim_owner_session() {
    let mut world = validation_world();
    let mut owner = PlayerState::default();
    owner.name = "召唤者".into();
    owner.map = "测试地图".into();
    owner.x = 1_000;
    owner.y = 1_000;
    owner.life = 100;
    owner.life_max = 100;
    owner.level = 35;
    owner.pk = crate::social::PK_MODE_DUEL;
    owner.basic_attack_target = player_entity_id("切磋目标");
    let mut target = PlayerState::default();
    target.name = "切磋目标".into();
    target.map = owner.map.clone();
    target.x = 1_040;
    target.y = 1_000;
    target.life = 100;
    target.life_max = 100;
    target.level = 35;
    target.pk = crate::social::PK_MODE_DUEL;
    let summon = selected_summon_instance(&owner.name, 1_000, 1_000, 0);
    let summon_id = summon.id.clone();
    let mut map = MapInstance::new(owner.map.clone());
    map.npcs.push(summon);
    world.maps.insert(map.name.clone(), map);
    world.online.insert(owner.name.clone(), owner.clone());
    world.online.insert(target.name.clone(), target.clone());
    let (sender, mut receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.combat.attach(target.name.clone(), sender);
    let world = crate::world::share(world);

    tick_once(&world).await;

    let event = receiver
        .try_recv()
        .expect("summon PvP reaches the victim session");
    assert!(matches!(
        event,
        CombatSessionEvent::PlayerHit(PvpHit {
            target_player,
            attacker_name,
            attacker_entity_id,
            ..
        }) if target_player == target.name
            && attacker_name == owner.name
            && attacker_entity_id == summon_id
    ));
}

#[test]
fn owned_summon_ai_owner_assist_overrides_retaliation_then_drops_distant_targets() {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("测试地图", 64, 64, vec![0; 64 * 64]);
    let mut retaliating = instance("反击目标", "npc-spawn/summon/retaliating");
    retaliating.x = 1_040;
    retaliating.y = 1_000;
    retaliating.target_player = "召唤者".into();
    retaliating.target_kind = NpcTargetKind::Player;
    retaliating.active_ai = true;
    let retaliating_id = retaliating.id.clone();

    let mut assisted = instance("协助目标", "npc-spawn/summon/assisted");
    assisted.x = 1_060;
    assisted.y = 1_000;
    let assisted_id = assisted.id.clone();
    let owner = NpcPlayerSnapshot {
        name: "召唤者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        direction: 0,
        basic_attack_target: assisted_id.clone(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let players = HashMap::from([(owner.name.clone(), owner.clone())]);
    let mut map = MapInstance::new("测试地图".into());
    map.npcs.push(retaliating);
    map.npcs.push(assisted);
    map.npcs
        .push(selected_summon_instance("召唤者", 1_000, 1_000, 0));
    let summon_index = 2;
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng);
    assert_eq!(
        attacks,
        vec![OwnedSummonAttack {
            owner_name: "召唤者".into(),
            map_id: "测试地图".into(),
            summon_id: map.npcs[summon_index].id.clone(),
            target_id: assisted_id.clone(),
            target_kind: EntityKind::Enemy,
            target_player: String::new(),
        }]
    );
    assert_eq!(map.npcs[summon_index].owned_target_id, assisted_id);
    assert_eq!(map.npcs[summon_index].state, EntityState::Attack);

    map.npcs[1].state = EntityState::Dead;
    map.npcs[1].hp = 0;
    let attacks = map.process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng);
    assert_eq!(attacks.len(), 1);
    assert_eq!(attacks[0].target_id, retaliating_id);
    assert_eq!(map.npcs[summon_index].owned_target_id, retaliating_id);
    assert_eq!(map.npcs[summon_index].state, EntityState::Attack);

    // Beyond the fighting leash of the owner.
    map.npcs[0].x = 3_401;
    assert!(map
        .process_owned_summon_ai(&players, &HashSet::new(), &passability, &mut rng)
        .is_empty());
    assert!(map.npcs[summon_index].owned_target_id.is_empty());
    assert_eq!(map.npcs[summon_index].state, EntityState::Stand);
}

#[tokio::test]
async fn active_npc_targets_and_kills_the_owned_summon_slot() {
    let mut world = validation_world();
    let owner = PlayerState {
        name: "召唤者".into(),
        map: "测试地图".into(),
        x: 1_500,
        y: 1_000,
        life: 100,
        life_max: 100,
        ..PlayerState::default()
    };
    let owner_snapshot = NpcPlayerSnapshot {
        name: owner.name.clone(),
        map: owner.map.clone(),
        x: owner.x,
        y: owner.y,
        direction: 0,
        basic_attack_target: String::new(),
        life: owner.life,
        life_max: owner.life_max,
        dead: false,
        hidden: false,
    };
    let players = HashMap::from([(owner.name.clone(), owner_snapshot)]);
    let mut enemy = instance("追击怪", "npc-spawn/summon/retaliation");
    enemy.x = 1_000;
    enemy.y = 1_000;
    enemy.target_player = owner.name.clone();
    enemy.target_kind = NpcTargetKind::Summon;
    enemy.active_ai = true;
    enemy.template_mut().attack_interval_secs = 2;
    let enemy_id = enemy.id.clone();
    let mut summon = selected_summon_instance(&owner.name, 1_040, 1_000, 0);
    summon.hp = 1;
    let summon_id = summon.id.clone();
    let mut map = MapInstance::new("测试地图".into());
    map.npcs.extend([enemy, summon]);
    let mut events = map.observe();

    map.maintain_npc_targets(&players);
    assert_eq!(
        map.npcs[0].target_player, owner.name,
        "loss distance is measured to the summon, not its distant owner"
    );
    let mut rng = rand::rngs::mock::StepRng::new(99, 0);
    let hits = map.process_active_npcs(&players, &world.data.passability, &mut rng);
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].target_kind, NpcTargetKind::Summon);
    assert_eq!(hits[0].target_entity_id, summon_id);
    assert_eq!(hits[0].target_player, owner.name);

    world.online.insert(owner.name.clone(), owner.clone());
    world.maps.insert("测试地图".into(), map);
    world.pending_npc_hits.push(PendingNpcHit {
        remaining_ticks: 1,
        hit: hits[0].clone(),
    });
    let shared = crate::world::share(world);
    tick_once(&shared).await;

    let world = shared.lease().await;
    let map = &world.maps["测试地图"];
    let summon = map.find_npc(&summon_id).expect("killed summon slot");
    assert_eq!(summon.hp, 0);
    assert_eq!(summon.state, EntityState::Dead);
    assert!(summon.owned_target_id.is_empty());
    let enemy = map.find_npc(&enemy_id).expect("retaliating enemy");
    assert!(enemy.target_player.is_empty());
    assert_eq!(enemy.target_kind, NpcTargetKind::Player);
    assert!(!enemy.active_ai);
    assert_eq!(
        serde_json::to_value(&world.online[&owner.name]).unwrap(),
        serde_json::to_value(&owner).unwrap(),
        "summon damage is transient and cannot mutate the durable owner"
    );
    drop(world);

    let events: Vec<S2cMsg> = std::iter::from_fn(|| events.try_recv().ok()).collect();
    assert!(events.iter().any(|event| matches!(
        event,
        S2cMsg::ActionResult {
            result: ActionResultKind::Accepted,
            actor_id,
            target_id,
            ..
        } if actor_id == &enemy_id && target_id == &summon_id
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        S2cMsg::ActionResult {
            result: ActionResultKind::Killed,
            actor_id,
            target_id,
            target_life: 0,
            ..
        } if actor_id == &enemy_id && target_id == &summon_id
    )));
    assert!(events.iter().any(|event| matches!(
        event,
        S2cMsg::NpcChanged { npc }
            if npc.id == summon_id
                && npc.hp == 0
                && npc.state == EntityState::Dead
    )));
    assert!(
        !events
            .iter()
            .any(|event| matches!(event, S2cMsg::NpcDied { id, .. } if id == &summon_id)),
        "source summon death is a slot-state update, not an ordinary monster death"
    );
}

#[test]
fn delayed_owned_entity_hit_obeys_the_source_displacement_rectangle() {
    let mut map = MapInstance::new("测试地图".into());
    let enemy = instance("追击怪", "npc-spawn/summon/displacement");
    let enemy_id = enemy.id.clone();
    let mut summon = selected_summon_instance("召唤者", 1_040, 1_000, 0);
    summon.hp = 10;
    let summon_id = summon.id.clone();
    map.npcs.extend([enemy, summon]);
    let hit = NpcAggroHit {
        map_id: "测试地图".into(),
        npc_id: enemy_id,
        npc_name: "追击怪".into(),
        target_player: "召唤者".into(),
        target_kind: NpcTargetKind::Summon,
        target_entity_id: summon_id.clone(),
        attack_kind: NpcAttackKind::Physical,
        ability: "普通攻击".into(),
        target_origin_x: 1_040,
        target_origin_y: 1_000,
    };
    map.find_npc_mut(&summon_id).unwrap().x = 1_105;
    let mut events = map.observe();
    let mut rng = rand::rngs::mock::StepRng::new(99, 0);

    assert!(!map.apply_owned_entity_hit(&hit, &crate::skills::SkillCatalogue::default(), &mut rng,));
    assert_eq!(map.find_npc(&summon_id).unwrap().hp, 10);
    assert!(matches!(
        events.try_recv(),
        Err(tokio::sync::broadcast::error::TryRecvError::Empty)
    ));
}

#[test]
fn source_connection_snapshot_keeps_accept_order_and_prelogin_count() {
    use xlqy3_shared::models::Gender;

    let mut world = validation_world();
    for (name, gender, partner, map, x, y) in [
        ("后注册", Gender::Female, "先注册", "远方", 30, 40),
        ("先注册", Gender::Male, "后注册", "起点", 10, 20),
    ] {
        world.online.insert(
            name.into(),
            PlayerState {
                name: name.into(),
                gender,
                partner: partner.into(),
                map: map.into(),
                x,
                y,
                ..PlayerState::default()
            },
        );
    }
    world.register_npc_detection_player("先注册", 0);
    world.register_npc_detection_player("后注册", 0);

    let snapshot = world.source_connection_snapshot();

    assert_eq!(snapshot.connection_count, 2);
    assert_eq!(
        snapshot
            .players
            .iter()
            .map(|player| player.name.as_str())
            .collect::<Vec<_>>(),
        ["先注册", "后注册"],
    );
    assert_eq!(
        snapshot.players[1],
        SourceOnlinePlayerSnapshot {
            name: "后注册".into(),
            gender: Gender::Female,
            partner: "先注册".into(),
            master: String::new(),
            prentice: String::new(),
            map: "远方".into(),
            x: 30,
            y: 40,
            level: 1,
            dead: false,
            favor: 0,
            asc_class: xlqy3_shared::models::AscClass::Mortal,
            fame: 0,
            honor: 0,
            on_sale: false,
            punished: false,
            teammate_query: SourceTeammateQuerySnapshot::default(),
        },
    );

    let first = world.register_source_connection();
    let _prelogin = world.register_source_connection();
    let third = world.register_source_connection();
    world.online.insert(
        "托管角色".into(),
        PlayerState {
            name: "托管角色".into(),
            map: "远方".into(),
            x: 50,
            y: 60,
            ..PlayerState::default()
        },
    );
    world.register_npc_detection_player("托管角色", 0);
    assert!(world.associate_source_connection(&first, "后注册"));
    assert!(world.associate_source_connection(&third, "先注册"));
    let snapshot = world.source_connection_snapshot();
    assert_eq!(snapshot.connection_count, 3);
    assert_eq!(
        snapshot
            .players
            .iter()
            .map(|player| player.name.as_str())
            .collect::<Vec<_>>(),
        ["后注册", "先注册"],
    );
    assert_eq!(
        snapshot
            .player_list
            .players
            .iter()
            .map(|player| player.name.as_str())
            .collect::<Vec<_>>(),
        ["先注册", "后注册", "托管角色"],
        "the process player list retains characters that have no connection",
    );
}

#[test]
fn global_item_owner_snapshot_excludes_prelogin_managed_and_ownerless_players() {
    let mut world = validation_world();
    for name in ["先接入", "后接入", "托管角色", "调试投影"] {
        world.online.insert(
            name.into(),
            PlayerState {
                name: name.into(),
                ..PlayerState::default()
            },
        );
        world.register_npc_detection_player(name, 0);
    }
    let first = world.register_source_connection();
    let _prelogin = world.register_source_connection();
    let third = world.register_source_connection();
    assert!(world.associate_source_connection(&first, "后接入"));
    assert!(world.associate_source_connection(&third, "先接入"));

    for (name, account) in [("先接入", "account-a"), ("后接入", "account-b")] {
        world.owners.linked.insert(
            name.into(),
            engine_session::online::Linked {
                account: account.into(),
                token: format!("token-{name}"),
                link: ActiveCharacterSession {
                    screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                    dialogue_selection: 0,
                    takeover: Default::default(),
                    locale: Default::default(),
                },
            },
        );
        let (sender, _receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
        world.mailboxes.remote_recall.attach(name.into(), sender);
    }

    let owners = world
        .source_connected_player_owners()
        .expect("connected global item owners");
    assert_eq!(
        owners
            .iter()
            .map(|owner| (owner.name.as_str(), owner.account.as_str()))
            .collect::<Vec<_>>(),
        [("后接入", "account-b"), ("先接入", "account-a")],
    );
}

#[test]
fn map_item_owner_snapshot_includes_managed_and_reentry_moves_to_the_tail() {
    let mut world = validation_world();
    for name in ["先入图", "后入图", "托管宾客", "调试投影"] {
        world.online.insert(
            name.into(),
            PlayerState {
                name: name.into(),
                map: "婚礼地图".into(),
                ..PlayerState::default()
            },
        );
        world.register_npc_detection_player(name, 0);
    }
    for (name, account) in [("先入图", "account-a"), ("后入图", "account-b")] {
        world.owners.linked.insert(
            name.into(),
            engine_session::online::Linked {
                account: account.into(),
                token: format!("token-{name}"),
                link: ActiveCharacterSession {
                    screen_fade: crate::task_ir::SourceScreenFadeState::default(),
                    dialogue_selection: 0,
                    takeover: Default::default(),
                    locale: Default::default(),
                },
            },
        );
    }
    let (managed_command, _managed_commands) = mpsc::channel(16);
    world.owners.parked.insert(
        "托管宾客".into(),
        engine_session::online::Parked {
            account: "account-managed".into(),
            state: ManagedCharacterHandle {
                actor_token: "managed-token".into(),
                claim_token: None,
                command_tx: managed_command,
            },
        },
    );
    for name in ["先入图", "后入图", "托管宾客"] {
        let (sender, _receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
        world.mailboxes.remote_recall.attach(name.into(), sender);
    }

    let owners = world
        .source_map_player_owners("婚礼地图")
        .expect("initial map owners");
    assert_eq!(
        owners
            .iter()
            .map(|owner| (owner.name.as_str(), owner.connected))
            .collect::<Vec<_>>(),
        [("先入图", true), ("后入图", true), ("托管宾客", false)],
    );

    world.online.get_mut("先入图").unwrap().map = "离场地图".into();
    assert_eq!(
        world
            .source_map_player_owners("婚礼地图")
            .expect("owner left map")
            .iter()
            .map(|owner| owner.name.as_str())
            .collect::<Vec<_>>(),
        ["后入图", "托管宾客"],
    );
    world.online.get_mut("先入图").unwrap().map = "婚礼地图".into();
    assert_eq!(
        world
            .source_map_player_owners("婚礼地图")
            .expect("owner reentered map")
            .iter()
            .map(|owner| owner.name.as_str())
            .collect::<Vec<_>>(),
        ["后入图", "托管宾客", "先入图"],
    );
}

fn source_talk_npc(name: &str, spawn_id: &str, x: u16, y: u16) -> NpcInstance {
    let mut npc = instance(name, spawn_id);
    npc.entity_kind = EntityKind::FriendlyNpc;
    npc.interaction = EntityInteraction::Talk;
    npc.source_action = 0;
    npc.template_mut().entity_kind = EntityKind::FriendlyNpc;
    npc.template_mut().interaction = EntityInteraction::Talk;
    npc.template_mut().source_action = 0;
    npc.x = x;
    npc.y = y;
    npc.home_x = x;
    npc.home_y = y;
    npc
}

#[test]
fn source_script_npc_attack_selects_in_map_order_and_restores_talk_behavior() {
    let mut world = validation_world();
    let mut map = MapInstance::new("测试地图".into());
    map.npcs.push(source_talk_npc(
        "挑战守卫",
        "npc-spawn/test/script-attack-first",
        1_201,
        1_000,
    ));
    map.npcs.push(source_talk_npc(
        "挑战守卫",
        "npc-spawn/test/script-attack-second",
        1_100,
        1_000,
    ));
    map.npcs.push(source_talk_npc(
        "隐身守卫",
        "npc-spawn/test/script-attack-hidden",
        1_100,
        1_000,
    ));
    map.npcs.push(source_talk_npc(
        "占用守卫",
        "npc-spawn/test/script-attack-owned",
        1_100,
        1_000,
    ));
    map.npcs[3].target_player = "其他玩家".into();
    let first_id = map.npcs[0].id.clone();
    world.maps.insert("测试地图".into(), map);
    let mut player = PlayerState {
        name: "挑战者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    world.online.insert(player.name.clone(), player.clone());
    let mut events = world.maps["测试地图"].observe();

    let attack = |npc_name: &str| crate::task_ir::TaskWorldAction::NpcAttackPlayer {
        map_id: "测试地图".into(),
        npc_name: npc_name.into(),
        player_name: "挑战者".into(),
    };
    world.publish_task_world_actions(vec![attack("挑战守卫")]);
    let map = &world.maps["测试地图"];
    assert_eq!(map.npcs[0].source_action, 2);
    assert_eq!(map.npcs[0].entity_kind, EntityKind::Enemy);
    assert_eq!(map.npcs[0].interaction, EntityInteraction::ActiveAttack);
    assert!(map.npcs[0].target_player.is_empty());
    assert_eq!(map.npcs[1].source_action, 0);
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcChanged { npc }) if npc.id == first_id
    ));

    // The source server uses an inclusive 200×200 acceptance square.
    world.maps.get_mut("测试地图").unwrap().npcs[0].x = 1_200;
    world.publish_task_world_actions(vec![attack("挑战守卫")]);
    assert_eq!(world.maps["测试地图"].npcs[0].target_player, "挑战者");

    // Losing the target reloads the original action/profile semantics.
    world
        .maps
        .get_mut("测试地图")
        .unwrap()
        .maintain_npc_targets(&HashMap::new());
    let npc = &world.maps["测试地图"].npcs[0];
    assert!(npc.target_player.is_empty());
    assert_eq!(npc.source_action, 0);
    assert_eq!(npc.entity_kind, EntityKind::FriendlyNpc);
    assert_eq!(npc.interaction, EntityInteraction::Talk);

    player.source_flags[crate::source_flags::HIDE] = 60;
    world.online.insert(player.name.clone(), player.clone());
    world.publish_task_world_actions(vec![attack("隐身守卫")]);
    let hidden = &world.maps["测试地图"].npcs[2];
    assert_eq!(hidden.source_action, 2);
    assert!(hidden.target_player.is_empty());

    player.source_flags[crate::source_flags::HIDE] = 0;
    world.online.insert(player.name.clone(), player);
    world.maps.get_mut("测试地图").unwrap().npcs[3].target_player = "其他玩家".into();
    world.publish_task_world_actions(vec![attack("占用守卫")]);
    assert_eq!(world.maps["测试地图"].npcs[3].target_player, "其他玩家");
}

#[test]
fn script_npc_attack_on_a_talk_npc_publishes_a_renderable_hostile_entity() {
    // Arrange: the 八仙 quest's 钟兴 is a production talk NPC template.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let zhong_xing = load_npc_templates(&data)
        .expect("production NPC templates")
        .into_values()
        .find(|template| template.name == "钟兴" && template.entity_kind == EntityKind::FriendlyNpc)
        .expect("production 钟兴 talk template");
    let mut world = validation_world();
    let mut map = MapInstance::new("测试地图".into());
    let mut npc = source_talk_npc("钟兴", "npc-spawn/test/zhong-xing", 1_100, 1_000);
    npc.chr_file.clone_from(&zhong_xing.chr_file);
    npc.template = Arc::new(zhong_xing);
    map.npcs.push(npc);
    world.maps.insert("测试地图".into(), map);
    let player = PlayerState {
        name: "挑战者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    world.online.insert(player.name.clone(), player);
    let mut events = world.maps["测试地图"].observe();

    // Act
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::NpcAttackPlayer {
        map_id: "测试地图".into(),
        npc_name: "钟兴".into(),
        player_name: "挑战者".into(),
    }]);

    // Assert
    let Ok(S2cMsg::NpcChanged { npc }) = events.try_recv() else {
        panic!("NpcAttack must publish the converted 钟兴");
    };
    assert_eq!(npc.entity_kind, EntityKind::Enemy);
    assert!(
        crate::snapshot::production_entity_visual_resolves(&data, npc.entity_kind, &npc.chr_file),
        "hostile 钟兴 ({}) has no visual registry entry",
        npc.chr_file
    );
}

#[test]
fn script_npc_attack_leaves_the_converted_talk_npc_damageable() {
    // Arrange: production 钟兴 is a Talk-interaction talk template; the
    // 八仙 duel's NpcAttack must not leave that Talk behind, or can_damage
    // (Talk/Item/Dig/Gather refuse damage) would make the duel unwinnable.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let zhong_xing = load_npc_templates(&data)
        .expect("production NPC templates")
        .into_values()
        .find(|template| template.name == "钟兴" && template.entity_kind == EntityKind::FriendlyNpc)
        .expect("production 钟兴 talk template");
    let mut world = validation_world();
    let mut map = MapInstance::new("测试地图".into());
    let mut npc = source_talk_npc("钟兴", "npc-spawn/test/zhong-xing", 1_100, 1_000);
    npc.chr_file.clone_from(&zhong_xing.chr_file);
    npc.template = Arc::new(zhong_xing);
    map.npcs.push(npc);
    world.maps.insert("测试地图".into(), map);
    let player = PlayerState {
        name: "挑战者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    world.online.insert(player.name.clone(), player.clone());
    let before = crate::combat::can_damage(
        &player,
        crate::combat::SkillDamageTarget::Npc(&world.maps["测试地图"].npcs[0]),
    );

    // Act
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::NpcAttackPlayer {
        map_id: "测试地图".into(),
        npc_name: "钟兴".into(),
        player_name: "挑战者".into(),
    }]);

    // Assert
    let npc = &world.maps["测试地图"].npcs[0];
    assert!(!before, "a talking 钟兴 takes no damage");
    assert_eq!(npc.interaction, EntityInteraction::ActiveAttack);
    assert!(crate::combat::can_damage(
        &player,
        crate::combat::SkillDamageTarget::Npc(npc)
    ));
}

#[test]
fn source_hide_npc_uses_strict_near_order_and_starts_respawn_without_rewards() {
    let mut world = validation_world();
    let mut map = MapInstance::new("测试地图".into());
    let boundary = source_talk_npc("恩惠盒子", "npc-spawn/test/hide-boundary", 1_256, 1_000);
    let mut first_inside =
        source_talk_npc("恩惠盒子", "npc-spawn/test/hide-first-inside", 1_255, 1_127);
    first_inside.hp = 77;
    first_inside.template_mut().life_max = 100;
    first_inside
        .contributions
        .push(xlqy3_shared::models::NpcContribution {
            player_name: "贡献者".into(),
            damage: 23,
        });
    let second_inside = source_talk_npc(
        "恩惠盒子",
        "npc-spawn/test/hide-second-inside",
        1_100,
        1_000,
    );
    map.npcs.extend([boundary, first_inside, second_inside]);
    world.maps.insert("测试地图".into(), map);
    let player = PlayerState {
        name: "寻宝者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    world.online.insert(player.name.clone(), player);
    let mut events = world.maps["测试地图"].observe();
    let action = crate::task_ir::TaskWorldAction::HideNpc {
        map_id: "测试地图".into(),
        npc_name: "恩惠盒子".into(),
        player_name: "寻宝者".into(),
    };

    world.publish_task_world_actions(vec![action.clone()]);
    let map = &world.maps["测试地图"];
    assert_eq!(map.npcs[0].state, EntityState::Stand);
    assert_eq!(map.npcs[1].state, EntityState::Dead);
    assert_eq!(map.npcs[1].relive_timer, 30);
    assert_eq!(map.npcs[1].hp, 77);
    assert_eq!(map.npcs[1].contributions[0].damage, 23);
    assert_eq!(map.npcs[2].state, EntityState::Stand);
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcDied { id, drops, .. })
            if id == map.npcs[1].id && drops.is_empty()
    ));

    // The already-dead first match is skipped on the next source call.
    world.publish_task_world_actions(vec![action]);
    assert_eq!(world.maps["测试地图"].npcs[2].state, EntityState::Dead);
}

#[test]
fn source_random_npc_pos_relocates_first_live_near_match_and_clears_scheduling() {
    let mut world = validation_world();
    let mut map = MapInstance::new("测试地图".into());
    let boundary = source_talk_npc("天目山农田", "npc-spawn/test/random-boundary", 1_256, 1_000);
    let mut dead = source_talk_npc("天目山农田", "npc-spawn/test/random-dead", 1_100, 1_000);
    dead.state = EntityState::Dead;
    dead.hp = 0;
    let mut selected = source_talk_npc("天目山农田", "npc-spawn/test/random-first", 1_255, 1_127);
    selected.template_mut().life_max = 100;
    selected.hp = 7;
    selected.state = EntityState::Attack;
    selected.home_x = 777;
    selected.home_y = 555;
    selected.ai_timer = 17;
    selected.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
    selected.target_player = "旧目标".into();
    selected.target_kind = NpcTargetKind::Pet;
    selected.active_ai = true;
    selected
        .contributions
        .push(xlqy3_shared::models::NpcContribution {
            player_name: "贡献者".into(),
            damage: 23,
        });
    let second = source_talk_npc("天目山农田", "npc-spawn/test/random-second", 1_100, 1_000);
    let selected_id = selected.id.clone();
    let retained_id = second.id.clone();
    map.npcs.extend([boundary, dead, selected, second]);
    world.maps.insert("测试地图".into(), map);
    let player = PlayerState {
        name: "农夫".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    world.online.insert(player.name.clone(), player);
    let mut events = world.maps["测试地图"].observe();
    let pending = |npc_id: &str| PendingNpcHit {
        remaining_ticks: 1,
        hit: NpcAggroHit {
            map_id: "测试地图".into(),
            npc_id: npc_id.into(),
            npc_name: "天目山农田".into(),
            target_player: "农夫".into(),
            target_kind: NpcTargetKind::Player,
            target_entity_id: player_entity_id("农夫"),
            attack_kind: NpcAttackKind::Physical,
            ability: String::new(),
            target_origin_x: 1_000,
            target_origin_y: 1_000,
        },
    };
    world.pending_npc_hits = vec![pending(&selected_id), pending(&retained_id)];

    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::RandomizeNearNpc {
        map_id: "测试地图".into(),
        npc_name: "天目山农田".into(),
        player_name: "农夫".into(),
    }]);

    let map = &mut world.maps.get_mut("测试地图").unwrap();
    assert_eq!(map.npcs[0].x, 1_256, "strict dx=256 is excluded");
    assert_eq!(map.npcs[1].state, EntityState::Dead);
    assert_eq!((map.npcs[3].x, map.npcs[3].y), (1_100, 1_000));
    let selected = &map.npcs[2];
    assert_eq!(selected.id, selected_id);
    assert_eq!(selected.x % crate::passability::CELL_WIDTH, 32);
    assert_eq!(selected.y % crate::passability::CELL_HEIGHT, 16);
    assert!(world
        .data
        .passability
        .is_passable("测试地图", selected.x, selected.y, false));
    assert!(!world
        .data
        .passability
        .source_city_contains("测试地图", selected.x, selected.y));
    assert!(selected.direction < 8);
    assert_eq!((selected.home_x, selected.home_y), (selected.x, selected.y));
    assert_eq!(selected.state, EntityState::Stand);
    assert_eq!(selected.hp, 100);
    assert_eq!(selected.ai_timer, 17);
    assert_eq!(
        selected.effects.timers[crate::effects::TIMER_LOWER_ATTACK],
        40
    );
    assert_eq!(selected.target_player, "旧目标");
    assert_eq!(selected.target_kind, NpcTargetKind::Pet);
    assert!(!selected.active_ai);
    assert_eq!(selected.contributions[0].damage, 23);
    assert_eq!(world.pending_npc_hits.len(), 1);
    assert_eq!(world.pending_npc_hits[0].hit.npc_id, retained_id);
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcDespawned { id }) if id == selected_id
    ));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcSpawned { npc }) if npc.id == selected_id
            && npc.x == selected.x && npc.y == selected.y
    ));
    assert!(events.try_recv().is_err());

    // The source keeps m_SpcName but removes this NPC from m_ActNpcList.
    // A missing target therefore cannot clear it or tick its effects.
    map.maintain_npc_targets(&HashMap::new());
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    assert!(map
        .process_active_npcs(&HashMap::new(), &world.data.passability, &mut rng)
        .is_empty());
    assert_eq!(map.npcs[2].target_player, "旧目标");
    assert_eq!(
        map.npcs[2].effects.timers[crate::effects::TIMER_LOWER_ATTACK],
        40
    );
}

#[test]
fn task_script_floor_drop_publishes_the_complete_owned_source_item() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut world = validation_world();
    world.data_mut().items = crate::items::ItemCatalogue::load(&data).expect("source items");
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let mut events = world.maps["测试地图"].observe();
    let mut item = world
        .data
        .items
        .new_slot("骨片", 1)
        .expect("source material");
    item.wu_xing = WuXing::Water;

    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::DropFloorItem {
        map_id: "测试地图".into(),
        item: item.clone(),
        x: 1_023,
        y: 997,
        owner: "开包者".into(),
    }]);

    let floor = &world.maps["测试地图"].floor_items[0];
    assert_eq!(floor.id.len(), 10);
    assert!(floor
        .id
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()));
    assert_eq!(floor.item, item);
    assert_eq!((floor.x, floor.y), (1_023, 997));
    assert_eq!(floor.owner, "开包者");
    assert_eq!((floor.protect_ticks, floor.life_ticks), (30, 90));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::FloorItem {
            item: ref view,
            appeared: true,
        }) if view.id == floor.id
            && view.item == item
            && view.owner == "开包者"
            && (view.x, view.y) == (1_023, 997)
    ));
}

#[test]
fn task_actor_effect_publishes_the_typed_map_presentation_once() {
    let mut world = validation_world();
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let mut events = world.maps["测试地图"].observe();
    let presentation = crate::task_ir::TaskActorEffectPresentation {
        cast_id: "923".into(),
        actor_name: "施法者".into(),
        skill_id: "效果/升级/001".into(),
        map_id: "测试地图".into(),
        x: 1_024,
        y: 1_056,
        direction: 7,
    };

    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ActorEffect(
        presentation.clone(),
    )]);

    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::SkillPresentation {
            kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
            ref cast_id,
            ref geometry_seed,
            ref actor_id,
            ref target_id,
            ref skill_id,
            level: 1,
            actor_x: 1_024,
            actor_y: 1_056,
            target_x: 1_024,
            target_y: 1_056,
            direction: 7,
            ref map_id,
            ..
        }) if cast_id == "923"
            && geometry_seed == "923"
            && actor_id == &player_entity_id("施法者")
            && target_id.is_empty()
            && skill_id == "效果/升级/001"
            && map_id == "测试地图"
    ));
    assert!(events.try_recv().is_err());
    let mut late_joiner = world.maps["测试地图"].observe();
    assert!(
        late_joiner.try_recv().is_err(),
        "transient actor effects must not replay to a later map subscriber"
    );

    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::ActorEffect(
        crate::task_ir::TaskActorEffectPresentation {
            map_id: "不存在".into(),
            ..presentation
        },
    )]);
    assert!(events.try_recv().is_err());
}

#[test]
fn task_map_presentation_fans_out_once_without_late_join_replay() {
    let mut world = validation_world();
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let mut first = world.maps["测试地图"].observe();
    let mut second = world.maps["测试地图"].observe();
    let presentation = crate::task_ir::TaskMapPresentation {
        event_id: "task-map-presentation/77".into(),
        map_id: "测试地图".into(),
        kind: xlqy3_shared::models::MapPresentationKind::WeatherLayer,
        definition_id: "效果/天气/010".into(),
    };

    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::MapPresentation(
        presentation.clone(),
    )]);
    for events in [&mut first, &mut second] {
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::MapPresentation {
                ref event_id,
                ref map_id,
                kind: xlqy3_shared::models::MapPresentationKind::WeatherLayer,
                ref definition_id,
            }) if event_id == "task-map-presentation/77"
                && map_id == "测试地图"
                && definition_id == "效果/天气/010"
        ));
        assert!(events.try_recv().is_err());
    }

    let mut late_joiner = world.maps["测试地图"].observe();
    assert!(
        late_joiner.try_recv().is_err(),
        "task map presentations must not replay to a later subscriber"
    );
    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::MapPresentation(
        crate::task_ir::TaskMapPresentation {
            map_id: "不存在".into(),
            ..presentation
        },
    )]);
    assert!(first.try_recv().is_err());
}

#[test]
fn task_script_team_exp_setting_is_process_volatile_and_silent() {
    let mut world = validation_world();
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let mut events = world.maps["测试地图"].observe();
    assert_eq!(world.source_team_exp_limit, 0);

    world.publish_task_world_actions(vec![
        crate::task_ir::TaskWorldAction::SetTeamExp { value: 6 },
        crate::task_ir::TaskWorldAction::SetTeamExp { value: 2 },
        crate::task_ir::TaskWorldAction::SetTeamExp { value: 1 },
    ]);

    assert_eq!(world.source_team_exp_limit, 1);
    assert!(
        events.try_recv().is_err(),
        "SetTeamExp itself has no selected client packet"
    );
}

#[test]
fn task_script_map_pk_publication_updates_only_the_target_and_always_broadcasts() {
    let mut world = validation_world();
    let mut target = MapInstance::new("小比武场".into());
    target.pk_mode = 1;
    let other = MapInstance::new("比武场".into());
    world.maps.insert(target.name.clone(), target);
    world.maps.insert(other.name.clone(), other);
    let mut target_events = world.maps["小比武场"].observe();
    let mut other_events = world.maps["比武场"].observe();

    let action = crate::task_ir::TaskWorldAction::SetMapPk {
        map_id: "小比武场".into(),
        pk_mode: 4,
    };
    world.publish_task_world_actions(vec![action.clone(), action]);

    assert_eq!(world.maps["小比武场"].pk_mode, 4);
    assert_eq!(world.maps["比武场"].pk_mode, 1);
    for _ in 0..2 {
        assert!(matches!(
            target_events.try_recv(),
            Ok(S2cMsg::MapPkMode {
                ref map_id,
                pk_mode: 4,
            }) if map_id == "小比武场"
        ));
    }
    assert!(other_events.try_recv().is_err());

    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::SetMapPk {
        map_id: "不存在".into(),
        pk_mode: 0,
    }]);
    assert_eq!(world.maps["小比武场"].pk_mode, 4);
}

#[test]
fn source_script_spawns_use_source_positions_and_delete_on_death_lifecycle() {
    let mut world = validation_world();
    let spawned_template = template("九尾狐祖");
    world.data_mut().npc_templates.insert(
        spawned_template.template_id.clone(),
        spawned_template.clone().into(),
    );
    world
        .maps
        .insert("测试地图".into(), MapInstance::new("测试地图".into()));
    let mut events = world.maps["测试地图"].observe();
    let mut rng = rand::rngs::SmallRng::seed_from_u64(81);

    world.spawn_source_script_npcs(
        &crate::death_scripts::SourceSpawnIntent {
            npc_name: "九尾狐祖".into(),
            count: 2,
            location: crate::death_scripts::SourceSpawnLocation::AroundPlayer {
                map_id: "测试地图".into(),
                x: 1_000,
                y: 1_000,
            },
        },
        &mut rng,
    );
    world.spawn_source_script_npcs(
        &crate::death_scripts::SourceSpawnIntent {
            npc_name: "九尾狐祖".into(),
            count: 1,
            location: crate::death_scripts::SourceSpawnLocation::RandomMap {
                map_id: "测试地图".into(),
            },
        },
        &mut rng,
    );
    world.spawn_source_script_npcs(
        &crate::death_scripts::SourceSpawnIntent {
            npc_name: "九尾狐祖".into(),
            count: 1,
            location: crate::death_scripts::SourceSpawnLocation::FixedMap {
                map_id: "测试地图".into(),
                x: 1_234,
                y: 567,
            },
        },
        &mut rng,
    );

    let map = &world.maps["测试地图"];
    assert_eq!(map.npcs.len(), 4);
    assert!(map.npcs.iter().all(|npc| {
        npc.template.source_type == 1
            && npc.temporary_lifetime_secs >= 60
            && npc.temporary_lifetime_secs == source_script_npc_lifetime_secs(&npc.template)
            && npc.state == EntityState::Stand
            && npc.id == runtime_entity_id(&npc.spawn_id)
            && world
                .data
                .passability
                .is_passable("测试地图", npc.x, npc.y, false)
    }));
    let identities: HashSet<&str> = map.npcs.iter().map(|npc| npc.id.as_str()).collect();
    assert_eq!(identities.len(), 4);
    assert!(map.npcs.iter().any(|npc| (npc.x, npc.y) == (1_234, 567)));
    assert_eq!(
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|event| matches!(event, S2cMsg::NpcSpawned { .. }))
            .count(),
        4
    );

    world.publish_task_world_actions(vec![crate::task_ir::TaskWorldAction::DeleteNpcs {
        map_id: "测试地图".into(),
        npc_name: "九尾狐祖".into(),
    }]);
    assert!(world.maps["测试地图"].npcs.is_empty());
    assert_eq!(
        std::iter::from_fn(|| events.try_recv().ok())
            .filter(|event| matches!(event, S2cMsg::NpcDespawned { .. }))
            .count(),
        4
    );
}

#[test]
fn duplicate_display_names_have_distinct_stable_entity_identities() {
    let first = instance("花蝴蝶", "npc-spawn/华东/杭州城/001");
    let second = instance("花蝴蝶", "npc-spawn/华东/杭州城/002");

    assert_eq!(first.template.template_id, second.template.template_id);
    assert_ne!(first.spawn_id, second.spawn_id);
    assert_ne!(first.id, second.id);
}

#[test]
fn contribution_ledger_accumulates_in_first_hit_order_including_zero_damage() {
    // Arrange
    let mut npc = instance("山贼", "npc-spawn/test/contribution-ledger");

    // Act
    npc.record_contribution("先手", 12);
    npc.record_contribution("后手", 7);
    npc.record_contribution("先手", 5);
    npc.record_contribution("无伤", 0);

    // Assert
    // `AddToSpcList` (KsNpc.cpp:59) also lists a zero-damage debuffer,
    // who therefore shares kill EXP and the team count.
    assert_eq!(
        npc.contributions
            .iter()
            .map(|entry| (entry.player_name.as_str(), entry.damage))
            .collect::<Vec<_>>(),
        vec![("先手", 17), ("后手", 7), ("无伤", 0)],
    );

    // `NpcBeKilled` consumes and clears this list at the death boundary;
    // respawn is not its ownership boundary in the Windows server.
}

#[test]
fn source_retaliation_uses_strict_highest_damage_and_first_hit_ties() {
    let mut npc = instance("山贼", "npc-spawn/test/hate");

    assert!(npc.select_player_target_after_attack("先手"));
    npc.record_contribution("先手", 10);
    npc.record_contribution("后手", 9);
    assert!(!npc.select_player_target_after_attack("后手"));
    assert_eq!(npc.target_player, "先手");

    npc.record_contribution("后手", 2);
    assert!(npc.select_player_target_after_attack("后手"));
    assert_eq!(npc.target_player, "后手");

    npc.record_contribution("先手", 1);
    assert!(npc.select_player_target_after_attack("先手"));
    assert_eq!(npc.target_player, "先手", "first contributor wins a tie");

    npc.target_kind = NpcTargetKind::Pet;
    assert!(!npc.select_player_target_after_attack("先手"));
    assert_eq!(npc.target_kind, NpcTargetKind::Pet);
}

#[test]
fn floor_item_source_protection_and_lifetime_are_independent() {
    let mut map = MapInstance::new("测试地图".into());
    let item = |name: &str| ItemSlot {
        name: name.into(),
        quantity: 1,
        ..ItemSlot::default()
    };
    map.drop_item(item("狼皮"), 1_000, 1_000, "伤害最高者".into());
    let protected_id = map.floor_items[0].id.clone();
    assert_eq!(protected_id.len(), 10);
    assert!(protected_id
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit()));

    assert_eq!(
        map.pickup_item(&protected_id, 1_000, 1_000, "路人", None)
            .err(),
        Some("pickup-not-owner")
    );
    map.tick_realtime(29);
    assert_eq!(map.floor_items[0].protect_ticks, 30);
    map.process_source_floor_lifecycle(20);
    assert_eq!(map.floor_items[0].owner, "伤害最高者");
    map.process_source_floor_lifecycle(10);
    assert!(map.floor_items[0].owner.is_empty());
    assert_eq!(map.floor_items[0].life_ticks, 60);
    assert!(map
        .pickup_item(&protected_id, 1_000, 1_000, "路人", None)
        .is_ok());

    map.drop_item(item("狼牙"), 1_000, 1_000, "party/source-id".into());
    let party_id = map.floor_items[0].id.clone();
    assert!(map
        .pickup_item(&party_id, 1_000, 1_000, "队员", Some("party/source-id"),)
        .is_ok());

    let mut events = map.observe();
    map.drop_item(item("灵草"), 1_000, 1_000, String::new());
    map.process_source_floor_lifecycle(80);
    assert_eq!(map.floor_items.len(), 1);
    map.process_source_floor_lifecycle(10);
    assert!(map.floor_items.is_empty());
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::FloorItem {
            appeared: false,
            item: FloorItemView { ref name, .. },
        }) if name == "灵草"
    ));
}

#[test]
fn floor_pickup_and_visibility_use_the_source_anisotropic_boundaries() {
    let mut map = MapInstance::new("测试地图".into());
    let item = |name: &str| ItemSlot {
        name: name.into(),
        quantity: 1,
        ..ItemSlot::default()
    };

    let x_boundary = map.drop_item(item("横向"), 1_200, 1_000, String::new());
    assert!(map
        .pickup_item(&x_boundary, 1_000, 1_000, "玩家", None)
        .is_ok());
    let y_boundary = map.drop_item(item("纵向"), 1_000, 1_100, String::new());
    assert!(map
        .pickup_item(&y_boundary, 1_000, 1_000, "玩家", None)
        .is_ok());
    let truncated_shell = map.drop_item(item("截断边界"), 1_200, 1_010, String::new());
    assert!(map
        .pickup_item(&truncated_shell, 1_000, 1_000, "玩家", None)
        .is_ok());
    let rejected_201 = map.drop_item(item("二百零一"), 1_201, 1_000, String::new());
    assert_eq!(
        map.pickup_item(&rejected_201, 1_000, 1_000, "玩家", None)
            .err(),
        Some("pickup-out-of-range")
    );
    let beyond_y = map.drop_item(item("纵向外"), 1_000, 1_101, String::new());
    assert!(map
        .pickup_item(&beyond_y, 1_000, 1_000, "玩家", None)
        .is_err());

    map.drop_item(item("可见"), 2_023, 1_767, String::new());
    map.drop_item(item("横向边界外"), 2_024, 1_000, String::new());
    map.drop_item(item("纵向边界外"), 1_000, 1_768, String::new());
    let visible = map.floor_item_views_in(&crate::world::ClientView::player_centred(1_000, 1_000));
    assert_eq!(
        visible
            .iter()
            .map(|floor| floor.name.as_str())
            .collect::<Vec<_>>(),
        ["二百零一", "纵向外", "可见"]
    );
}

#[tokio::test]
async fn floor_lifecycle_advances_only_on_the_global_ten_second_pass() {
    let mut source_world = validation_world();
    let mut map = MapInstance::new("测试地图".into());
    map.drop_item(
        ItemSlot {
            name: "灵草".into(),
            quantity: 1,
            ..ItemSlot::default()
        },
        1_000,
        1_000,
        "伤害最高者".into(),
    );
    let mut events = map.observe();
    source_world.maps.insert(map.name.clone(), map);
    let world = crate::world::share(source_world);

    for _ in 0..9 {
        tick_once(&world).await;
    }
    {
        let world = world.lease().await;
        let floor = &world.maps["测试地图"].floor_items[0];
        assert_eq!((floor.protect_ticks, floor.life_ticks), (30, 90));
        assert_eq!(floor.owner, "伤害最高者");
    }

    tick_once(&world).await;
    {
        let world = world.lease().await;
        let floor = &world.maps["测试地图"].floor_items[0];
        assert_eq!((floor.protect_ticks, floor.life_ticks), (20, 80));
    }
    for _ in 0..20 {
        tick_once(&world).await;
    }
    {
        let world = world.lease().await;
        let floor = &world.maps["测试地图"].floor_items[0];
        assert!(floor.owner.is_empty());
        assert_eq!((floor.protect_ticks, floor.life_ticks), (0, 60));
    }
    for _ in 0..60 {
        tick_once(&world).await;
    }
    assert!(world.lease().await.maps["测试地图"].floor_items.is_empty());
    // The ninety ticks cross minute-script passes, whose timed-event
    // broadcasts (world messages, depending on the local time the test
    // runs at) share the map channel; only floor events matter here.
    let mut floor_events = Vec::new();
    loop {
        match events.try_recv() {
            Ok(event @ S2cMsg::FloorItem { .. }) => floor_events.push(event),
            Ok(_) | Err(tokio::sync::broadcast::error::TryRecvError::Lagged(_)) => {}
            Err(_) => break,
        }
    }
    assert!(matches!(
        floor_events.first(),
        Some(S2cMsg::FloorItem {
            appeared: false,
            item: FloorItemView { name, .. },
        }) if name == "灵草"
    ));
}

#[test]
fn entity_commands_require_runtime_identity_and_current_map() {
    let mut world = validation_world();
    let mut talker = instance("东施", "npc-spawn/华东/杭州城/001");
    talker.entity_kind = EntityKind::FriendlyNpc;
    talker.interaction = EntityInteraction::Talk;
    talker.source_action = 0;
    talker.x = 1_199;
    talker.y = 1_099;
    talker.hp = 0;
    let talker_id = talker.id.clone();

    let mut remote = instance("远处居民", "npc-spawn/华东/太湖/001");
    remote.entity_kind = EntityKind::FriendlyNpc;
    remote.interaction = EntityInteraction::Talk;
    remote.source_action = 0;
    remote.x = 1_000;
    remote.y = 1_000;
    let remote_id = remote.id.clone();

    let mut hangzhou = MapInstance::new("杭州城".to_string());
    hangzhou.npcs.push(talker);
    let mut taihu = MapInstance::new("太湖".to_string());
    taihu.npcs.push(remote);
    world.maps.insert(hangzhou.name.clone(), hangzhou);
    world.maps.insert(taihu.name.clone(), taihu);

    assert_eq!(
        world
            .validate_entity_target("杭州城", 1_000, 1_000, &talker_id, EntityIntent::Talk,)
            .map(|npc| npc.template.name.as_str()),
        Ok("东施")
    );
    assert_eq!(
        world
            .validate_entity_target("杭州城", 1_000, 1_000, "东施", EntityIntent::Talk,)
            .unwrap_err(),
        EntityTargetError::UnknownOrCrossMapEntity
    );
    assert_eq!(
        world
            .validate_entity_target("杭州城", 1_000, 1_000, &remote_id, EntityIntent::Talk,)
            .unwrap_err(),
        EntityTargetError::UnknownOrCrossMapEntity
    );
    assert_eq!(
        world
            .validate_entity_target("不存在", 1_000, 1_000, &talker_id, EntityIntent::Talk,)
            .unwrap_err(),
        EntityTargetError::UnknownMap
    );
}

#[test]
fn entity_commands_enforce_source_kind_state_and_rectangular_ranges() {
    let mut world = validation_world();
    let mut talker = instance("居民", "npc-spawn/test/talker");
    talker.entity_kind = EntityKind::FriendlyNpc;
    talker.interaction = EntityInteraction::Talk;
    talker.source_action = 0;
    talker.x = 1_199;
    talker.y = 1_099;
    talker.hp = 0;
    let talker_id = talker.id.clone();

    let mut enemy = instance("山贼", "npc-spawn/test/enemy");
    enemy.x = 1_128;
    enemy.y = 1_064;
    let enemy_id = enemy.id.clone();

    let mut task_object = instance("矿石", "npc-spawn/test/task-object");
    task_object.entity_kind = EntityKind::TaskObject;
    task_object.interaction = EntityInteraction::Dig;
    task_object.source_action = 4;
    task_object.x = 1_128;
    task_object.y = 1_064;
    task_object.hp = 0;
    let task_object_id = task_object.id.clone();

    let mut map = MapInstance::new("测试地图".to_string());
    map.npcs.extend([talker, enemy, task_object]);
    world.maps.insert(map.name.clone(), map);

    assert!(world
        .validate_entity_target("测试地图", 1_000, 1_000, &talker_id, EntityIntent::Talk,)
        .is_ok());
    assert_eq!(
        world
            .validate_entity_target("测试地图", 999, 1_000, &talker_id, EntityIntent::Talk,)
            .unwrap_err(),
        EntityTargetError::OutOfRange
    );
    assert_eq!(
        world
            .validate_entity_target("测试地图", 1_000, 999, &talker_id, EntityIntent::Talk,)
            .unwrap_err(),
        EntityTargetError::OutOfRange
    );
    assert!(world
        .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Attack,)
        .is_ok());
    assert_eq!(
        world
            .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Item,)
            .unwrap_err(),
        EntityTargetError::InvalidState
    );
    assert_eq!(
        world
            .validate_entity_target("测试地图", 999, 1_000, &enemy_id, EntityIntent::Attack,)
            .unwrap_err(),
        EntityTargetError::OutOfRange
    );
    assert_eq!(
        world
            .validate_entity_target("测试地图", 1_000, 999, &enemy_id, EntityIntent::Attack,)
            .unwrap_err(),
        EntityTargetError::OutOfRange
    );
    assert_eq!(
        world
            .validate_entity_target("测试地图", 1_000, 1_000, &talker_id, EntityIntent::Attack,)
            .unwrap_err(),
        EntityTargetError::WrongKind
    );
    assert_eq!(
        world
            .validate_entity_target(
                "测试地图",
                1_000,
                1_000,
                &task_object_id,
                EntityIntent::Item,
            )
            .unwrap_err(),
        EntityTargetError::WrongKind
    );
    assert!(world
        .validate_entity_target("测试地图", 1_000, 1_000, &task_object_id, EntityIntent::Dig,)
        .is_ok());

    let map = world.maps.get_mut("测试地图").unwrap();
    let enemy = map.find_npc_mut(&enemy_id).unwrap();
    enemy.state = EntityState::Dead;
    enemy.hp = 0;
    enemy.relive_timer = 30;
    assert_eq!(
        world
            .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Attack,)
            .unwrap_err(),
        EntityTargetError::InvalidState
    );
    assert!(world
        .validate_entity_target("测试地图", 1_000, 1_000, &enemy_id, EntityIntent::Item,)
        .is_ok());
}

#[test]
fn physical_attack_ignores_an_obstacle_inside_the_source_hit_rectangle() {
    // Arrange
    let mut world = validation_world();
    let mut values = vec![0; 64 * 64];
    // Player (1000,1000) is in cell (15,31), target (1128,1000) is in
    // cell (17,31), and this wall occupies the crossed middle cell.
    values[31 * 64 + 16] = crate::passability::MAP_OBST;
    world
        .data_mut()
        .passability
        .insert_test_map("阻挡地图", 64, 64, values);
    let mut enemy = instance("墙后山贼", "npc-spawn/test/blocked-enemy");
    enemy.x = 1_128;
    enemy.y = 1_000;
    let enemy_id = enemy.id.clone();
    let mut map = MapInstance::new("阻挡地图".into());
    map.npcs.push(enemy);
    world.maps.insert(map.name.clone(), map);

    // Act
    let result = world.validate_basic_attack_target("阻挡地图", 1_000, 1_000, &enemy_id);

    // Assert
    assert!(result.is_ok(), "RecvNpcBeAttack checks only the 128x64 box");
}

#[test]
fn physical_player_attack_ignores_obstacles_like_recv_spc_be_attack() {
    let mut world = validation_world();
    let mut values = vec![0; 64 * 64];
    values[31 * 64 + 16] = crate::passability::MAP_OBST;
    world
        .data_mut()
        .passability
        .insert_test_map("阻挡比武地图", 64, 64, values);
    world.maps.insert(
        "阻挡比武地图".into(),
        MapInstance::new("阻挡比武地图".into()),
    );
    let mut target = PlayerState::default();
    target.name = "墙后对手".into();
    target.map = "阻挡比武地图".into();
    target.x = 1_128;
    target.y = 1_000;
    target.life = 100;
    target.life_max = 100;
    let target_id = player_entity_id(&target.name);
    world.online.insert(target.name.clone(), target);

    // Source RecvSpcBeAttack checks only the 128x64 box.
    assert!(world
        .validate_basic_player_target("阻挡比武地图", 1_000, 1_000, &target_id)
        .is_ok());
}

#[test]
fn snapshot_exposes_template_spawn_and_runtime_identity() {
    let npc = instance("花蝴蝶", "npc-spawn/华东/杭州城/001");
    let view = npc_view(&npc);

    assert_eq!(view.template_id, "npc-template/npc-list/花蝴蝶");
    assert_eq!(view.spawn_id, "npc-spawn/华东/杭州城/001");
    assert_eq!(view.id, "entity/npc-spawn/华东/杭州城/001");
    assert_eq!(view.entity_kind, EntityKind::Enemy);
    assert_eq!(view.chr_file, "/char/test.chr");
    assert_eq!(view.direction, 3);
    assert_eq!(view.state, EntityState::Stand);
    assert_eq!(view.interaction, EntityInteraction::PassiveAttack);
    assert_eq!((view.anchor_x, view.anchor_y), (160, 180));
    assert!(view.has_anchor);
    assert_eq!((view.home_x, view.home_y), (10, 20));
}

#[test]
fn nearby_snapshot_includes_other_players_with_source_boundaries() {
    let mut world = validation_world();
    world
        .maps
        .insert("杭州城".into(), MapInstance::new("杭州城".into()));

    let mut observer = PlayerState::default();
    observer.name = "观察者".into();
    observer.map = "杭州城".into();
    observer.x = 10_000;
    observer.y = 8_000;
    world.online.insert(observer.name.clone(), observer.clone());

    let mut visible = PlayerState::default();
    visible.name = "同伴".into();
    visible.map = "杭州城".into();
    visible.x = observer.x + SOURCE_NPC_VIEW_WIDTH - 1;
    visible.y = observer.y + SOURCE_NPC_VIEW_HEIGHT - 1;
    visible.profession = xlqy3_shared::models::Profession::Taoist;
    visible.gender = xlqy3_shared::models::Gender::Female;
    visible.level = 23;
    visible.speed = 6;
    visible.life = 321;
    visible.life_max = 400;
    world.online.insert(visible.name.clone(), visible);

    let mut boundary = PlayerState::default();
    boundary.name = "边界外".into();
    boundary.map = "杭州城".into();
    boundary.x = observer.x + SOURCE_NPC_VIEW_WIDTH;
    boundary.y = observer.y;
    world.online.insert(boundary.name.clone(), boundary);

    let entities = world.visible_entities_at("杭州城", observer.x, observer.y, &observer.name);
    assert_eq!(entities.len(), 1);
    let player = &entities[0];
    assert_eq!(player.id, player_entity_id("同伴"));
    assert_eq!(player.entity_kind, EntityKind::Player);
    assert_eq!(player.name, "同伴");
    assert_eq!(player.profession, 2);
    assert_eq!(player.gender, 1);
    assert_eq!(player.level, 23);
    assert_eq!(player.speed, 6);
    assert_eq!((player.hp, player.hp_max), (321, 400));
    assert_eq!(player.state, EntityState::Stand);

    let mut sitting = world.online["同伴"].clone();
    sitting.entity_state = EntityState::Sit;
    assert_eq!(player_view(&sitting, &world.data).state, EntityState::Sit);
}

#[test]
fn session_snapshot_introduces_distant_same_map_teammates_but_not_other_players() {
    // Arrange: source SendSpcToTeam supplements SendMapMpc after map entry.
    let mut world = validation_world();
    world
        .maps
        .insert("杭州城".into(), MapInstance::new("杭州城".into()));
    let observer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    world.online.insert(observer.name.clone(), observer.clone());
    world.parties.create(&observer).expect("source party");
    for (name, map, teammate) in [
        ("同图队友", "杭州城", true),
        ("异图队友", "太湖", true),
        ("同图非队友", "杭州城", false),
    ] {
        let peer = PlayerState {
            name: name.into(),
            map: map.into(),
            x: 5_000,
            y: 100,
            ..PlayerState::default()
        };
        if teammate {
            world
                .parties
                .accept_invite(&observer.name, &peer)
                .expect("existing teammate");
        }
        world.online.insert(name.into(), peer);
    }

    // Act
    let entities = world.visible_entities_at("杭州城", 100, 100, &observer.name);
    let visibility = SessionVisibility::new(&observer.name, "杭州城", 100, 100, &entities);

    // Assert: the client knows the distant teammate, while the map-event
    // near list remains strict and cannot leak arbitrary broadcasts.
    assert_eq!(entities.len(), 1);
    assert_eq!(entities[0].name, "同图队友");
    assert!(visibility.source_npc_visible("杭州城", &entities[0].id));
    assert!(visibility
        .clone()
        .filter_map_event(
            S2cMsg::NpcUpdate {
                id: entities[0].id.clone(),
                hp: 50,
            },
            "杭州城",
            100,
            100,
        )
        .is_none());
}

#[test]
fn former_teammate_does_not_receive_future_distant_run_relay() {
    // Arrange: a prior source team introduction is an actor-lifecycle
    // fact, but the relay population is the *current* party roster.
    let mut world = validation_world();
    let actor = PlayerState {
        name: "队长".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    let peer = PlayerState {
        name: "前队友".into(),
        map: actor.map.clone(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    world.online.insert(actor.name.clone(), actor.clone());
    world.online.insert(peer.name.clone(), peer.clone());
    world.parties.create(&actor).expect("source party");
    world
        .parties
        .accept_invite(&actor.name, &peer)
        .expect("source teammate");
    world.parties.leave(&peer.name).expect("leave source team");
    let (sender, mut receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.messages.attach(peer.name.clone(), sender);
    let run = S2cMsg::PlayerRun {
        id: player_entity_id(&actor.name),
        x: 100,
        y: 100,
        dest_x: 400,
        dest_y: 100,
        speed: 2,
    };

    // Act
    world.publish_same_map_team_event(&actor, &run);

    // Assert
    assert!(receiver.try_recv().is_err());
}

#[test]
fn nearby_and_party_views_project_the_same_source_passive_life_maximum() {
    let mut world = validation_world();
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    world.data_mut().skills = crate::skills::SkillCatalogue::load(&data);
    world
        .maps
        .insert("杭州城".into(), MapInstance::new("杭州城".into()));

    let mut player = PlayerState {
        name: "本命道友".into(),
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        life: 400,
        life_max: 400,
        dander_max: 400,
        profession: xlqy3_shared::models::Profession::Taoist,
        ..PlayerState::default()
    };
    player.skills.push(xlqy3_shared::models::SkillEntry {
        skill_id: "道家/符术/016".into(),
        name: "本命真源".into(),
        level: 0,
        exp: 0,
        cooldown_ticks: 0,
    });

    let base = player_view(&player, &world.data);
    assert_eq!(base.hp_max, 400);
    world
        .parties
        .create_with_life_max(&player, base.hp_max)
        .expect("create source party");
    world.online.insert(player.name.clone(), player.clone());

    player.skills[0].level = 1;
    world.online.insert(player.name.clone(), player.clone());
    let nearby = world.visible_entities_at("杭州城", 1_000, 1_000, "观察者");
    assert_eq!(nearby.len(), 1);
    assert_eq!(nearby[0].hp_max, 600);
    assert_eq!(
        player.life_max, 400,
        "public projection must not overwrite the equipment/base checkpoint",
    );

    let team = world
        .sync_party_player_projection(&player)
        .expect("refresh source party row");
    assert!(matches!(
        team,
        S2cMsg::TeamUpdate { ref members, .. }
            if members.len() == 1
                && members[0].name == player.name
                && members[0].life_max == 600
    ));
    assert!(
        world.sync_party_player_projection(&player).is_none(),
        "an unchanged derived projection must not rebroadcast the party row",
    );
}

#[test]
fn nearby_player_lifecycle_is_visible_only_after_introduction() {
    let mut player = PlayerState::default();
    player.name = "同伴".into();
    player.map = "杭州城".into();
    player.x = 1_000;
    player.y = 1_000;
    let view = player_view_with(&player, &crate::skills::SkillCatalogue::default(), None);
    let id = view.id.clone();
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[view]);

    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::PlayerRun {
                id: id.clone(),
                x: 1_000,
                y: 1_000,
                dest_x: 1_128,
                dest_y: 1_032,
                speed: 4,
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::PlayerRun { .. })
    ));
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::PlayerStand {
                id: id.clone(),
                x: 1_128,
                y: 1_032,
                direction: 7,
                appearance_action: 0,
                contact_name: String::new(),
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::PlayerStand { .. })
    ));
    assert!(matches!(
        visibility.filter_map_event(S2cMsg::PlayerSit { id: id.clone() }, "杭州城", 1_000, 1_000,),
        Some(S2cMsg::PlayerSit { .. })
    ));
    assert!(visibility
        .filter_map_event(
            S2cMsg::PlayerRun {
                id: player_entity_id("未知"),
                x: 0,
                y: 0,
                dest_x: 1,
                dest_y: 1,
                speed: 4,
            },
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            S2cMsg::PlayerRun {
                id: player_entity_id("观察者"),
                x: 0,
                y: 0,
                dest_x: 1,
                dest_y: 1,
                speed: 4,
            },
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            S2cMsg::PlayerRun {
                id: id.clone(),
                x: 1_000 + SOURCE_PLAYER_BROADCAST_WIDTH,
                y: 1_000,
                dest_x: 2_400,
                dest_y: 1_000,
                speed: 4,
            },
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            S2cMsg::PlayerStand {
                id,
                x: 1_000,
                y: 1_000 + SOURCE_PLAYER_BROADCAST_HEIGHT,
                direction: 0,
                appearance_action: 0,
                contact_name: String::new(),
            },
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
}

fn action_result(actor_id: &str, target_id: &str) -> S2cMsg {
    S2cMsg::ActionResult {
        kind: ActionKind::BasicAttack,
        result: ActionResultKind::Hit,
        actor_id: actor_id.into(),
        target_id: target_id.into(),
        ability: "普通攻击".into(),
        actor_x: 1_000,
        actor_y: 1_000,
        target_x: 1_064,
        target_y: 1_032,
        direction: 3,
        damage: 10,
        target_life: 90,
        target_life_max: 100,
        critical: false,
        item_name: String::new(),
        quantity: 0,
        map_id: "杭州城".into(),
        reason: String::new(),
        skill_id: String::new(),
        client_action_id: 0,
    }
}

fn skill_presentation(actor_id: &str, target_id: &str) -> S2cMsg {
    S2cMsg::SkillPresentation {
        kind: xlqy3_shared::models::SkillPresentationKind::Released,
        cast_id: "18446744073709551615".into(),
        geometry_seed: "9007199254740993".into(),
        actor_id: actor_id.into(),
        target_id: target_id.into(),
        skill_id: "儒家/火系/014".into(),
        level: 1,
        actor_x: 1_000,
        actor_y: 1_000,
        target_x: 1_064,
        target_y: 1_032,
        direction: 3,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: "杭州城".into(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

fn actor_effect_presentation(actor_id: &str, x: u16, y: u16) -> S2cMsg {
    S2cMsg::SkillPresentation {
        kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
        cast_id: "task-effect:actor:1".into(),
        geometry_seed: "task-effect:actor:1".into(),
        actor_id: actor_id.into(),
        target_id: String::new(),
        skill_id: "效果/烟花/001".into(),
        level: 1,
        actor_x: x,
        actor_y: y,
        target_x: x,
        target_y: y,
        direction: 3,
        geometry_phase: 0,
        retire_x: 0,
        retire_y: 0,
        explode: false,
        map_id: "杭州城".into(),
        timer_carry: 0,
        duration_ms: 0,
    }
}

#[test]
fn action_results_are_visible_only_for_known_actors_or_the_local_target() {
    let nearby = player_entity_id("同伴");
    let viewer = player_entity_id("观察者");
    let mut nearby_player = PlayerState::default();
    nearby_player.name = "同伴".into();
    nearby_player.map = "杭州城".into();
    nearby_player.x = 1_000;
    nearby_player.y = 1_000;
    let mut visibility = SessionVisibility::new(
        "观察者",
        "杭州城",
        1_000,
        1_000,
        &[player_view_with(
            &nearby_player,
            &crate::skills::SkillCatalogue::default(),
            None,
        )],
    );

    assert!(visibility
        .filter_map_event(
            action_result(&nearby, "entity/npc/target"),
            "杭州城",
            1_000,
            1_000,
        )
        .is_some());
    assert!(visibility
        .filter_map_event(
            action_result("entity/npc/unintroduced", &viewer),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    let mut accepted = action_result("entity/npc/unintroduced", &viewer);
    if let S2cMsg::ActionResult { result, .. } = &mut accepted {
        *result = ActionResultKind::Accepted;
    }
    assert!(visibility
        .filter_map_event(accepted, "杭州城", 1_000, 1_000)
        .is_some());
    assert!(visibility
        .filter_map_event(
            action_result("entity/npc/unintroduced", "entity/npc/target",),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            action_result(&viewer, "entity/npc/target"),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());

    let mut self_death = action_result(&viewer, &viewer);
    if let S2cMsg::ActionResult { kind, result, .. } = &mut self_death {
        *kind = ActionKind::Death;
        *result = ActionResultKind::Killed;
    }
    assert!(visibility
        .filter_map_event(self_death, "杭州城", 1_000, 1_000)
        .is_none());
}

#[test]
fn skill_presentations_are_visible_only_for_known_actors_or_the_local_target() {
    let nearby = player_entity_id("同伴");
    let viewer = player_entity_id("观察者");
    let mut nearby_player = PlayerState::default();
    nearby_player.name = "同伴".into();
    nearby_player.map = "杭州城".into();
    nearby_player.x = 1_000;
    nearby_player.y = 1_000;
    let mut visibility = SessionVisibility::new(
        "观察者",
        "杭州城",
        1_000,
        1_000,
        &[player_view_with(
            &nearby_player,
            &crate::skills::SkillCatalogue::default(),
            None,
        )],
    );

    assert!(visibility
        .filter_map_event(
            skill_presentation(&nearby, "entity/npc/target"),
            "杭州城",
            1_000,
            1_000,
        )
        .is_some());
    assert!(visibility
        .filter_map_event(
            skill_presentation("entity/player/远方", "entity/npc/target"),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            skill_presentation("entity/player/施术者", &viewer),
            "杭州城",
            1_000,
            1_000,
        )
        .is_some());
    assert!(visibility
        .filter_map_event(
            skill_presentation(&viewer, "entity/npc/target"),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
}

#[test]
fn actor_effects_require_the_known_owner_and_strict_source_send_rectangle() {
    let nearby = player_entity_id("同伴");
    let viewer = player_entity_id("观察者");
    let mut nearby_player = PlayerState::default();
    nearby_player.name = "同伴".into();
    nearby_player.map = "杭州城".into();
    nearby_player.x = 1_000;
    nearby_player.y = 1_000;
    let mut visibility = SessionVisibility::new(
        "观察者",
        "杭州城",
        1_000,
        1_000,
        &[player_view_with(
            &nearby_player,
            &crate::skills::SkillCatalogue::default(),
            None,
        )],
    );

    assert!(visibility
        .filter_map_event(
            actor_effect_presentation(
                &nearby,
                1_000 + SOURCE_PLAYER_BROADCAST_WIDTH - 1,
                1_000 + SOURCE_PLAYER_BROADCAST_HEIGHT - 1,
            ),
            "杭州城",
            1_000,
            1_000,
        )
        .is_some());
    assert!(visibility
        .filter_map_event(
            actor_effect_presentation(&nearby, 1_000 + SOURCE_PLAYER_BROADCAST_WIDTH, 1_000,),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            actor_effect_presentation(&nearby, 1_000, 1_000 + SOURCE_PLAYER_BROADCAST_HEIGHT,),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            actor_effect_presentation("entity/player/未知", 1_000, 1_000),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            actor_effect_presentation(&viewer, 1_000, 1_000),
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
}

#[test]
fn dead_player_views_are_never_rendered_as_mounted_stand() {
    let mut player = PlayerState::default();
    player.name = "倒下的少侠".into();
    player.life = 0;
    player.dead = true;
    player.mount_active = true;
    player.mount_id = 1;
    player.inventory.equip[8] = Some(xlqy3_shared::models::ItemSlot {
        name: "浮云".into(),
        quantity: 1,
        enchant: 0,
        bound: false,
        ..xlqy3_shared::models::ItemSlot::default()
    });

    let view = player_view_with(&player, &crate::skills::SkillCatalogue::default(), None);
    assert_eq!(view.state, EntityState::Dead);
    assert!(!view.mounted);
}

#[test]
fn client_player_snapshot_follows_the_retained_visibility_lifecycle() {
    let mut teammate = PlayerState {
        name: "队友".into(),
        map: "杭州城".into(),
        x: 1_100,
        y: 1_100,
        level: 41,
        gender: xlqy3_shared::models::Gender::Female,
        profession: xlqy3_shared::models::Profession::Scholar,
        asc_class: xlqy3_shared::models::AscClass::Second,
        ..PlayerState::default()
    };
    let catalogue = crate::skills::SkillCatalogue::default();
    let initial = player_view_with(&teammate, &catalogue, None);
    let id = initial.id.clone();
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[initial]);
    let mut viewer = PlayerState::default();
    viewer.task_state.source_values.insert(
        "好友列表".into(),
        std::collections::BTreeMap::from([("队友".into(), 137)]),
    );

    let mut snapshot = SourceConnectionSnapshot::default();
    snapshot.attach_client_visibility(&visibility, &viewer);
    assert_eq!(
        snapshot.client_players,
        Some(vec![SourceClientPlayerSnapshot {
            name: "队友".into(),
            gender: 1,
            level: 41,
            profession: 1,
            asc_class: 2,
        }])
    );
    assert_eq!(
        snapshot.client_friends,
        Some(vec![SourceClientFriendSnapshot {
            name: "队友".into(),
            favor: 137,
            other_favor: 137,
        }])
    );

    teammate.level = 42;
    teammate.profession = xlqy3_shared::models::Profession::Taoist;
    teammate.asc_class = xlqy3_shared::models::AscClass::Third;
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::NpcChanged {
                npc: player_view_with(&teammate, &catalogue, None)
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::NpcChanged { .. })
    ));
    snapshot.attach_client_visibility(&visibility, &viewer);
    assert_eq!(
        snapshot.client_players,
        Some(vec![SourceClientPlayerSnapshot {
            name: "队友".into(),
            gender: 1,
            level: 42,
            profession: 2,
            asc_class: 3,
        }])
    );

    assert!(matches!(
        visibility.filter_map_event(S2cMsg::NpcDespawned { id }, "杭州城", 1_000, 1_000,),
        Some(S2cMsg::NpcDespawned { .. })
    ));
    snapshot.attach_client_visibility(&visibility, &viewer);
    assert_eq!(snapshot.client_players, Some(Vec::new()));
}

#[test]
fn near_refresh_keeps_the_widest_zoomed_view_inside_the_introduction_box() {
    // Arrange: the 50% client view half extents plus the source margin.
    let margin_x = SOURCE_NPC_VIEW_WIDTH / 2 - 400;
    let margin_y = SOURCE_NPC_VIEW_HEIGHT / 2 - 300;
    let (origin_x, origin_y) = (5_000_u16, 5_000_u16);
    let visibility = SessionVisibility::new("观察者", "杭州城", origin_x, origin_y, &[]);

    // Act: the farthest a player gets from the origin without a refresh.
    let far_x = (origin_x..origin_x + 1_024)
        .take_while(|x| !visibility.needs_refresh("杭州城", *x, origin_y))
        .last()
        .unwrap();
    let far_y = (origin_y..origin_y + 768)
        .take_while(|y| !visibility.needs_refresh("杭州城", origin_x, *y))
        .last()
        .unwrap();

    // Assert: the zoomed view edge (+margin) is still introduced there,
    // and at 100% the source threshold margin is unchanged or larger.
    assert_eq!(WIDEST_CLIENT_VIEW_HALF_X, 800);
    assert_eq!(WIDEST_CLIENT_VIEW_HALF_Y, 600);
    assert!(far_x - origin_x + WIDEST_CLIENT_VIEW_HALF_X + margin_x <= SOURCE_NPC_VIEW_WIDTH);
    assert!(far_y - origin_y + WIDEST_CLIENT_VIEW_HALF_Y + margin_y <= SOURCE_NPC_VIEW_HEIGHT);
    assert_eq!((far_x - origin_x, far_y - origin_y), (112, 84));
}

#[test]
fn session_visibility_uses_source_refresh_and_view_boundaries() {
    let mut npc = instance("花蝴蝶", "npc-spawn/test/visible");
    npc.x = 1_000;
    npc.y = 1_000;
    let view = npc_view(&npc);
    let visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[view]);

    assert!(!visibility.needs_refresh("杭州城", 1_112, 1_000));
    assert!(visibility.needs_refresh("杭州城", 1_113, 1_000));
    assert!(!visibility.needs_refresh("杭州城", 1_000, 1_084));
    assert!(visibility.needs_refresh("杭州城", 1_000, 1_085));
    assert!(visibility.needs_refresh("太湖", 1_000, 1_000));

    let view = ClientView::player_centred(1_000, 1_000);
    assert!(!view.introduces(2_024, 1_000));
    assert!(!view.introduces(2_023, 1_768));
    assert!(view.introduces(2_023, 1_767));
}

#[test]
fn session_visibility_converts_map_wide_events_to_convergent_deltas() {
    let mut npc = instance("花蝴蝶", "npc-spawn/test/visible");
    npc.x = 1_000;
    npc.y = 1_000;
    let initial = npc_view(&npc);
    let id = initial.id.clone();
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 1_000, 1_000, &[initial]);

    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::NpcUpdate {
                id: id.clone(),
                hp: 50
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::NpcUpdate { hp: 50, .. })
    ));
    assert!(visibility
        .filter_map_event(
            S2cMsg::NpcUpdate {
                id: "not-visible".into(),
                hp: 50
            },
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());

    npc.x = 2_024;
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::NpcChanged { npc: npc_view(&npc) },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::NpcDespawned { id: ref removed }) if removed == &id
    ));

    npc.x = 2_023;
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::NpcChanged {
                npc: npc_view(&npc)
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::NpcSpawned { .. })
    ));
    npc.direction = 7;
    npc.state = EntityState::Run;
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::NpcChanged { npc: npc_view(&npc) },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::NpcChanged { npc }) if
            npc.direction == 7 && npc.state == EntityState::Run
    ));
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::NpcDespawned { id: id.clone() },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::NpcDespawned { .. })
    ));
    assert!(visibility
        .filter_map_event(S2cMsg::NpcDespawned { id }, "杭州城", 1_000, 1_000,)
        .is_none());
}

#[test]
fn team_introduction_survives_roster_leave_without_a_nearby_refresh() {
    // Arrange: source RecvMapMpc upserts a distant teammate.
    let leader = PlayerState {
        name: "队长".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    let teammate = PlayerState {
        name: "远队友".into(),
        map: leader.map.clone(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new(&leader.name, &leader.map, 100, 100, &[]);

    visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });

    // Act: source RecvTeamDel only removes the roster row; it does not
    // immediately delete the previously introduced map actor.
    visibility.observe_private_event(&crate::party::dissolved_msg());

    // Assert
    assert!(visibility.source_npc_visible(&leader.map, &view.id));
    assert!(visibility.visible_players.contains_key(&teammate.name));
}

#[test]
fn current_distant_teammate_survives_a_same_map_nearby_refresh() {
    // Arrange: source DeleteMapObject preserves far MPC actors still in
    // the client's TeamList.
    let teammate = PlayerState {
        name: "远队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);
    visibility.observe_private_event(&S2cMsg::TeamUpdate {
        leader: "观察者".into(),
        members: vec![TeamMember {
            name: teammate.name.clone(),
            level: teammate.level,
            profession: teammate.profession,
            life: teammate.life,
            life_max: teammate.life_max,
            online_client: Default::default(),
            gender: teammate.gender,
        }],
        exp_mode: 0,
        item_mode: 0,
        inspection: None,
    });
    visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });

    // Act
    let replacement = visibility.replace("杭州城", 100, 100, &[]);

    // Assert
    assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. }
        if npcs.len() == 1 && npcs[0].id == view.id));
    assert!(visibility.source_npc_visible("杭州城", &view.id));
}

#[test]
fn former_distant_teammate_is_removed_on_the_next_nearby_refresh() {
    // Arrange: RecvTeamDel alone leaves the actor in the client map, but
    // `更新附近` invokes DeleteMapObject, which prunes far non-TeamList MPCs.
    let teammate = PlayerState {
        name: "前队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);
    visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });
    visibility.observe_private_event(&crate::party::dissolved_msg());

    // Act
    let replacement = visibility.replace("杭州城", 100, 100, &[]);

    // Assert
    assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. } if npcs.is_empty()));
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
}

#[test]
fn former_teammate_at_source_far_boundary_survives_nearby_refresh() {
    // Arrange: client IsFarAway uses strict > 1024 and > 768, while
    // server SendMapMpc introduces only strictly inside that rectangle.
    let teammate = PlayerState {
        name: "边界前队友".into(),
        map: "杭州城".into(),
        x: 1_124,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);
    visibility.observe_private_event(&S2cMsg::NpcSpawned { npc: view.clone() });
    visibility.observe_private_event(&crate::party::dissolved_msg());

    // Act
    let replacement = visibility.replace("杭州城", 100, 100, &[]);

    // Assert
    assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. }
        if npcs.len() == 1 && npcs[0].id == view.id));
}

#[test]
fn private_actual_map_leave_removes_a_distant_team_introduction() {
    // Arrange
    let teammate = PlayerState {
        name: "远队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);

    // Act: source `RecvSpcLeaveMap` really removes the actor.
    visibility.observe_private_event(&S2cMsg::NpcDespawned {
        id: view.id.clone(),
    });

    // Assert
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
    assert!(!visibility.visible_players.contains_key(&teammate.name));
}

#[tokio::test]
async fn late_map_departure_cannot_erase_new_far_team_actor() {
    // Arrange: a same-map teleport sends old near departure on the map
    // channel and new far introduction on the private team channel.
    let near = PlayerState {
        name: "队友".into(),
        map: "杭州城".into(),
        x: 200,
        y: 100,
        ..PlayerState::default()
    };
    let mut far = near.clone();
    far.x = 5_000;
    let skills = crate::skills::SkillCatalogue::default();
    let near_view = player_view_with(&near, &skills, None);
    let far_view = player_view_with(&far, &skills, None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[near_view]);
    visibility.observe_private_event(&S2cMsg::TeamUpdate {
        leader: "观察者".into(),
        members: vec![TeamMember {
            name: far.name.clone(),
            level: far.level,
            profession: far.profession,
            life: far.life,
            life_max: far.life_max,
            online_client: Default::default(),
            gender: far.gender,
        }],
        exp_mode: 0,
        item_mode: 0,
        inspection: None,
    });
    let mut world_state = validation_world();
    world_state.online.insert(far.name.clone(), far.clone());
    let world = crate::world::share(world_state);
    let mut viewer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    let introduced = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcSpawned {
            npc: far_view.clone(),
        },
    )
    .await;
    assert!(matches!(introduced.as_slice(), [S2cMsg::NpcSpawned { .. }]));
    // A later ordinary position update crosses the near boundary again
    // before the old map departure drains.
    world.lease().await.online.get_mut(&far.name).unwrap().x = 240;

    // Act: cross-channel delivery reverses publication order.
    let late_departure = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcDespawned {
                id: far_view.id.clone(),
            },
            "杭州城",
            100,
            100,
            &world,
        )
        .await;

    // Assert: the old near membership is retired, not the new far actor.
    assert!(late_departure.is_none());
    assert!(visibility.source_npc_visible("杭州城", &far_view.id));
    assert_eq!(visibility.visible_players[&far.name].x, far.x);
    assert!(visibility.visible_ids.knows(&far_view.id));
}

#[tokio::test]
async fn late_private_departure_cannot_erase_new_near_team_actor() {
    // Arrange: the old far departure is private; the new near spawn is on
    // the map channel and may be selected first by the session loop.
    let far = PlayerState {
        name: "队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let mut near = far.clone();
    near.x = 200;
    let skills = crate::skills::SkillCatalogue::default();
    let far_view = player_view_with(&far, &skills, None);
    let near_view = player_view_with(&near, &skills, None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[far_view]);
    let mut viewer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    let mut world_state = validation_world();
    world_state
        .online
        .insert(viewer.name.clone(), viewer.clone());
    world_state.online.insert(near.name.clone(), near.clone());
    world_state.parties.create(&viewer).expect("source party");
    world_state
        .parties
        .accept_invite(&viewer.name, &near)
        .expect("source teammate");
    let world = crate::world::share(world_state);
    let new_spawn = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcSpawned {
                npc: near_view.clone(),
            },
            "杭州城",
            100,
            100,
            &world,
        )
        .await;
    assert!(matches!(new_spawn, Some(S2cMsg::NpcChanged { .. })));
    // A later ordinary position update crosses back to far before the
    // old private departure drains.
    world.lease().await.online.get_mut(&near.name).unwrap().x = 5_000;

    // Act
    let late_departure = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcDespawned {
            id: near_view.id.clone(),
        },
    )
    .await;

    // Assert
    assert!(late_departure.is_empty());
    assert!(visibility.source_npc_visible("杭州城", &near_view.id));
    assert_eq!(visibility.visible_players[&near.name].x, near.x);
}

#[tokio::test]
async fn two_rapid_same_map_teleports_cannot_erase_final_near_team_actor() {
    // Arrange: both map packets can drain before either private packet.
    // Source emits near departure / far introduction, then far departure /
    // near introduction on one ordered link; our two queues do not.
    let observer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    let near = PlayerState {
        name: "队友".into(),
        map: observer.map.clone(),
        x: 200,
        y: 100,
        ..PlayerState::default()
    };
    let mut far = near.clone();
    far.x = 5_000;
    let skills = crate::skills::SkillCatalogue::default();
    let near_view = player_view_with(&near, &skills, None);
    let far_view = player_view_with(&far, &skills, None);
    let mut world_state = validation_world();
    world_state
        .online
        .insert(observer.name.clone(), observer.clone());
    world_state.online.insert(near.name.clone(), near.clone());
    world_state.parties.create(&observer).expect("source party");
    world_state
        .parties
        .accept_invite(&observer.name, &near)
        .expect("source teammate");
    let world = crate::world::share(world_state);
    let mut viewer = observer.clone();
    let mut visibility = SessionVisibility::new(
        &observer.name,
        &observer.map,
        observer.x,
        observer.y,
        &[near_view.clone()],
    );

    // Act: final authority is near, but both old map events are selected
    // ahead of the two private source-team supplements.
    let _ = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcDespawned {
                id: near_view.id.clone(),
            },
            &observer.map,
            observer.x,
            observer.y,
            &world,
        )
        .await;
    let next_near_introduction = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcSpawned {
                npc: near_view.clone(),
            },
            &observer.map,
            observer.x,
            observer.y,
            &world,
        )
        .await;
    assert!(matches!(
        next_near_introduction,
        Some(S2cMsg::NpcChanged { .. })
    ));
    let _ = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcSpawned { npc: far_view },
    )
    .await;
    let old_far_departure = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcDespawned {
            id: near_view.id.clone(),
        },
    )
    .await;

    // Assert: a queued departure may not delete the final live actor.
    assert!(old_far_departure.is_empty());
    assert!(visibility.source_npc_visible(&observer.map, &near_view.id));
    assert_eq!(visibility.visible_players[&near.name].x, near.x);
}

#[tokio::test]
async fn early_map_departure_retains_team_actor_until_far_private_introduction() {
    // Arrange: a same-map near-to-far teleport publishes map departure
    // before the far source-team introduction. The map queue may drain
    // first, while the authoritative player is already far away.
    let observer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    let near = PlayerState {
        name: "队友".into(),
        map: observer.map.clone(),
        x: 200,
        y: 100,
        ..PlayerState::default()
    };
    let mut far = near.clone();
    far.x = 5_000;
    let skills = crate::skills::SkillCatalogue::default();
    let near_view = player_view_with(&near, &skills, None);
    let far_view = player_view_with(&far, &skills, None);
    let mut world_state = validation_world();
    world_state
        .online
        .insert(observer.name.clone(), observer.clone());
    world_state.online.insert(far.name.clone(), far.clone());
    world_state.parties.create(&observer).expect("source party");
    world_state
        .parties
        .accept_invite(&observer.name, &far)
        .expect("source teammate");
    let world = crate::world::share(world_state);
    let mut viewer = observer.clone();
    let mut visibility = SessionVisibility::new(
        &observer.name,
        &observer.map,
        observer.x,
        observer.y,
        &[near_view.clone()],
    );

    // Act: the old map departure arrives before the private far spawn.
    let old_departure = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcDespawned {
                id: near_view.id.clone(),
            },
            &observer.map,
            observer.x,
            observer.y,
            &world,
        )
        .await;
    let retained_before_private = visibility.source_npc_visible(&observer.map, &near_view.id);
    let introduction = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcSpawned { npc: far_view },
    )
    .await;

    // Assert: the far actor remains continuously addressable and its
    // eventual source-team introduction carries the current position.
    assert!(old_departure.is_none());
    assert!(retained_before_private);
    assert!(matches!(introduction.as_slice(), [S2cMsg::NpcSpawned { npc }] if npc.x == far.x));
    assert!(visibility.source_npc_visible(&observer.map, &near_view.id));
    assert_eq!(visibility.visible_players[&far.name].x, far.x);
    assert!(!visibility.visible_ids.knows(&near_view.id));
}

#[tokio::test]
async fn former_teammate_far_departure_is_not_hidden_by_old_map_marker() {
    // Arrange: an old private introduction may leave a one-shot map
    // marker behind when the corresponding map departure drained first.
    // Once the roster ends, a later near-to-far leave has no private
    // supplement and must actually delete the actor.
    let near = PlayerState {
        name: "前队友".into(),
        map: "杭州城".into(),
        x: 200,
        y: 100,
        ..PlayerState::default()
    };
    let mut far = near.clone();
    far.x = 5_000;
    let view = player_view_with(&near, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
    visibility
        .pending_old_map_departures
        .insert(view.id.clone());
    let mut world_state = validation_world();
    world_state.online.insert(far.name.clone(), far);
    let world = crate::world::share(world_state);

    // Act
    let departure = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcDespawned {
                id: view.id.clone(),
            },
            "杭州城",
            100,
            100,
            &world,
        )
        .await;

    // Assert
    assert!(matches!(departure, Some(S2cMsg::NpcDespawned { .. })));
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
}

#[tokio::test]
async fn real_cross_map_departure_is_not_suppressed_by_authoritative_map_filter() {
    // Arrange: even with a pending old-map departure marker, a subsequent
    // real cross-map leave must still remove the presented actor.
    let old = PlayerState {
        name: "队友".into(),
        map: "杭州城".into(),
        x: 200,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&old, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
    let mut far = old.clone();
    far.x = 5_000;
    let far_view = player_view_with(&far, &crate::skills::SkillCatalogue::default(), None);
    let mut world_state = validation_world();
    world_state.online.insert(far.name.clone(), far.clone());
    let world = crate::world::share(world_state);
    let mut viewer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcSpawned { npc: far_view },
    )
    .await;
    world.lease().await.online.get_mut(&old.name).unwrap().map = "太湖".into();

    // Act
    let departure = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcDespawned {
                id: view.id.clone(),
            },
            "杭州城",
            100,
            100,
            &world,
        )
        .await;

    // Assert
    assert!(matches!(departure, Some(S2cMsg::NpcDespawned { .. })));
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
}

#[tokio::test]
async fn offline_player_departure_is_not_suppressed_by_authoritative_map_filter() {
    // Arrange: no live projection exists after a true logout.
    let old = PlayerState {
        name: "队友".into(),
        map: "杭州城".into(),
        x: 200,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&old, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
    let world = crate::world::share(validation_world());

    // Act
    let departure = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcDespawned {
                id: view.id.clone(),
            },
            "杭州城",
            100,
            100,
            &world,
        )
        .await;

    // Assert
    assert!(matches!(departure, Some(S2cMsg::NpcDespawned { .. })));
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
}

#[tokio::test]
async fn real_cross_map_private_departure_removes_far_team_actor() {
    // Arrange: the newer map spawn creates a pending private-departure
    // marker, then the authoritative player really leaves this map.
    let old = PlayerState {
        name: "远队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&old, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
    let mut near = old.clone();
    near.x = 200;
    let near_view = player_view_with(&near, &crate::skills::SkillCatalogue::default(), None);
    let mut world_state = validation_world();
    world_state.online.insert(near.name.clone(), near);
    let world = crate::world::share(world_state);
    let mut viewer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    visibility
        .filter_map_event_with_world(
            S2cMsg::NpcSpawned { npc: near_view },
            "杭州城",
            100,
            100,
            &world,
        )
        .await;
    world.lease().await.online.get_mut(&old.name).unwrap().map = "太湖".into();

    // Act
    let departure = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcDespawned {
            id: view.id.clone(),
        },
    )
    .await;

    // Assert
    assert!(matches!(
        departure.as_slice(),
        [S2cMsg::NpcDespawned { .. }]
    ));
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
}

#[tokio::test]
async fn stale_join_introduction_uses_current_same_map_player_position() {
    // Arrange: a team intro was queued before the actor changed position.
    let stale = PlayerState {
        name: "队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let mut current = stale.clone();
    current.x = 5_300;
    let stale_view = player_view_with(&stale, &crate::skills::SkillCatalogue::default(), None);
    let mut world_state = validation_world();
    world_state
        .online
        .insert(current.name.clone(), current.clone());
    let world = crate::world::share(world_state);
    let mut viewer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);

    // Act
    let delivered = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcSpawned { npc: stale_view },
    )
    .await;

    // Assert
    assert!(matches!(delivered.as_slice(), [S2cMsg::NpcSpawned { npc }] if npc.x == current.x));
    assert_eq!(visibility.visible_players[&current.name].x, current.x);
}

#[tokio::test]
async fn stale_former_team_intro_cannot_undo_a_nearby_refresh_prune() {
    // Arrange: source roster leave retains the far actor until the next
    // DeleteMapObject-style refresh removes it.
    let former = PlayerState {
        name: "前队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&former, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
    visibility.observe_private_event(&crate::party::dissolved_msg());
    visibility.replace("杭州城", 100, 100, &[]);
    let mut world_state = validation_world();
    world_state
        .online
        .insert(former.name.clone(), former.clone());
    let world = crate::world::share(world_state);
    let mut viewer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };

    // Act: an older private introduction is selected after the refresh.
    let delivered = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcSpawned { npc: view.clone() },
    )
    .await;

    // Assert
    assert!(delivered.is_empty());
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
}

#[tokio::test]
async fn new_roster_join_allows_introduction_after_former_team_prune() {
    // Arrange
    let teammate = PlayerState {
        name: "重入队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
    visibility.observe_private_event(&crate::party::dissolved_msg());
    visibility.replace("杭州城", 100, 100, &[]);
    visibility.observe_private_event(&S2cMsg::TeamUpdate {
        leader: "观察者".into(),
        members: vec![TeamMember {
            name: teammate.name.clone(),
            level: teammate.level,
            profession: teammate.profession,
            life: teammate.life,
            life_max: teammate.life_max,
            online_client: Default::default(),
            gender: teammate.gender,
        }],
        exp_mode: 0,
        item_mode: 0,
        inspection: None,
    });
    let mut world_state = validation_world();
    world_state
        .online
        .insert(teammate.name.clone(), teammate.clone());
    let world = crate::world::share(world_state);
    let mut viewer = PlayerState {
        name: "观察者".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        ..PlayerState::default()
    };

    // Act
    let delivered = crate::session::prepare_private_session_messages_with_visibility(
        &mut viewer,
        &world,
        &mut visibility,
        S2cMsg::NpcSpawned { npc: view.clone() },
    )
    .await;

    // Assert
    assert!(matches!(delivered.as_slice(), [S2cMsg::NpcSpawned { .. }]));
    assert!(visibility.source_npc_visible("杭州城", &view.id));
}

#[tokio::test]
async fn delayed_first_near_map_introduction_is_not_lost_after_actor_runs_far() {
    // Arrange: no team/private supplement is guaranteed for a player who
    // was near when admitted and only ran away before map delivery.
    let near = PlayerState {
        name: "路人".into(),
        map: "杭州城".into(),
        x: 200,
        y: 100,
        ..PlayerState::default()
    };
    let mut far = near.clone();
    far.x = 5_000;
    let near_view = player_view_with(&near, &crate::skills::SkillCatalogue::default(), None);
    let mut world_state = validation_world();
    world_state.online.insert(far.name.clone(), far);
    let world = crate::world::share(world_state);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[]);

    // Act
    let introduction = visibility
        .filter_map_event_with_world(
            S2cMsg::NpcSpawned {
                npc: near_view.clone(),
            },
            "杭州城",
            100,
            100,
            &world,
        )
        .await;

    // Assert: retaining the first introduction preserves source order;
    // later Run/Changed/refresh packets may then move or remove it.
    assert!(matches!(introduction, Some(S2cMsg::NpcSpawned { npc }) if npc.x == near_view.x));
    assert!(visibility.source_npc_visible("杭州城", &near_view.id));
}

#[test]
fn team_introduction_is_cleared_when_the_viewer_enters_another_map() {
    // Arrange
    let teammate = PlayerState {
        name: "远队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view]);

    // Act
    let replacement = visibility.replace("太湖", 100, 100, &[]);

    // Assert
    assert!(matches!(replacement, S2cMsg::NpcVisibility { ref npcs, .. } if npcs.is_empty()));
    assert!(!visibility.source_npc_visible("太湖", &player_entity_id("远队友")));
}

#[test]
fn same_map_enter_resets_stale_introductions_but_nearby_refresh_does_not() {
    // Arrange: unlike UpdateNearList, source RecvSpcEnterMap explicitly
    // frees the current map actor list even when its map name is unchanged.
    let teammate = PlayerState {
        name: "前队友".into(),
        map: "杭州城".into(),
        x: 5_000,
        y: 100,
        ..PlayerState::default()
    };
    let view = player_view_with(&teammate, &crate::skills::SkillCatalogue::default(), None);
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 100, 100, &[view.clone()]);
    visibility.observe_private_event(&crate::party::dissolved_msg());

    // Act
    visibility.reset_with_items(
        "杭州城",
        crate::world::ClientView::player_centred(100, 100),
        &[],
        &[],
    );

    // Assert
    assert!(!visibility.source_npc_visible("杭州城", &view.id));
    assert!(!visibility.visible_players.contains_key(&teammate.name));
}

#[test]
fn session_visibility_tracks_only_nearby_floor_item_deltas() {
    let item = |id: &str, x: u16, y: u16| FloorItemView {
        id: id.into(),
        name: "狼皮".into(),
        x,
        y,
        owner: String::new(),
        item: ItemSlot {
            name: "狼皮".into(),
            quantity: 1,
            bound: true,
            ..ItemSlot::default()
        },
    };
    let initial = item("initial", 1_000, 1_000);
    let mut visibility = SessionVisibility::new_with_items(
        "观察者",
        "杭州城",
        crate::world::ClientView::player_centred(1_000, 1_000),
        &[],
        std::slice::from_ref(&initial),
    );

    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::FloorItem {
                item: initial.clone(),
                appeared: false,
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::FloorItem {
            appeared: false,
            ..
        })
    ));
    assert!(visibility
        .filter_map_event(
            S2cMsg::FloorItem {
                item: initial,
                appeared: false,
            },
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());
    assert!(visibility
        .filter_map_event(
            S2cMsg::FloorItem {
                item: item("outside", 2_024, 1_000),
                appeared: true,
            },
            "杭州城",
            1_000,
            1_000,
        )
        .is_none());

    let boundary = item("boundary", 2_023, 1_767);
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::FloorItem {
                item: boundary.clone(),
                appeared: true,
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::FloorItem {
            appeared: true,
            item: FloorItemView { ref id, .. },
        }) if id == "boundary"
    ));
    assert!(matches!(
        visibility.filter_map_event(
            S2cMsg::FloorItem {
                item: boundary,
                appeared: false,
            },
            "杭州城",
            1_000,
            1_000,
        ),
        Some(S2cMsg::FloorItem {
            appeared: false,
            ..
        })
    ));
}

#[test]
fn replacing_visibility_is_atomic_and_resets_the_refresh_origin() {
    let mut npc = instance("蓝蝴蝶", "npc-spawn/test/replacement");
    npc.x = 2_000;
    npc.y = 3_000;
    let replacement = npc_view(&npc);
    let replacement_id = replacement.id.clone();
    let item = FloorItemView {
        id: "drop/replacement".into(),
        name: "狼皮".into(),
        x: 2_000,
        y: 3_000,
        owner: String::new(),
        item: ItemSlot {
            name: "狼皮".into(),
            quantity: 1,
            ..ItemSlot::default()
        },
    };
    let mut visibility = SessionVisibility::new("观察者", "杭州城", 0, 0, &[]);

    let message = visibility.replace_with_items(
        "杭州城",
        crate::world::ClientView::player_centred(2_000, 3_000),
        &[replacement],
        std::slice::from_ref(&item),
    );
    assert!(matches!(
        message,
        S2cMsg::NpcVisibility {
            ref map_id,
            origin_x: 2_000,
            origin_y: 3_000,
            ref npcs,
            ref items,
            ..
        } if map_id == "杭州城"
            && npcs.len() == 1
            && items.len() == 1
            && items[0].id == "drop/replacement"
    ));
    assert!(!visibility.needs_refresh(
        "杭州城",
        2_000 + SOURCE_NEAR_REFRESH_X,
        3_000 + SOURCE_NEAR_REFRESH_Y
    ));
    assert!(visibility
        .filter_map_event(
            S2cMsg::NpcUpdate {
                id: replacement_id,
                hp: 75,
            },
            "杭州城",
            2_000,
            3_000,
        )
        .is_some());
    assert!(visibility
        .filter_map_event(
            S2cMsg::FloorItem {
                item,
                appeared: false,
            },
            "杭州城",
            2_000,
            3_000,
        )
        .is_some());
}

#[test]
fn replacing_visibility_keeps_locally_rejected_floor_item_hidden() {
    // Arrange
    let item = FloorItemView {
        id: "drop/rejected".into(),
        name: "狼皮".into(),
        x: 1_000,
        y: 1_000,
        owner: String::new(),
        item: ItemSlot {
            name: "狼皮".into(),
            quantity: 1,
            ..ItemSlot::default()
        },
    };
    let mut visibility = SessionVisibility::new_with_items(
        "观察者",
        "杭州城",
        crate::world::ClientView::player_centred(1_000, 1_000),
        &[],
        std::slice::from_ref(&item),
    );
    let removed = visibility.suppress_floor_item("杭州城", &item.id);

    // Act
    let replacement = visibility.replace_with_items(
        "杭州城",
        crate::world::ClientView::player_centred(1_000, 1_000),
        &[],
        std::slice::from_ref(&item),
    );

    // Assert
    assert!(matches!(
        removed,
        Some(S2cMsg::FloorItem {
            appeared: false,
            ..
        })
    ));
    assert!(matches!(
        replacement,
        S2cMsg::NpcVisibility { ref items, .. } if items.is_empty()
    ));
    assert!(visibility.source_floor_items("杭州城").is_empty());
}

#[test]
fn map_transform_and_removal_publish_complete_entity_deltas() {
    let mut map = MapInstance::new("杭州城".into());
    let npc = instance("花蝴蝶", "npc-spawn/test/dynamic");
    let id = npc.id.clone();
    map.npcs.push(npc);
    let mut events = map.observe();

    assert!(map.change_npc(&id, 640, 320, 6, EntityState::Attack));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcChanged { npc })
            if npc.id == id
                && (npc.x, npc.y) == (640, 320)
                && npc.direction == 6
                && npc.state == EntityState::Attack
    ));

    assert!(map.despawn_npc(&id));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcDespawned { id: removed }) if removed == id
    ));
    assert!(map.npcs.is_empty());
    assert!(!map.change_npc(&id, 0, 0, 0, EntityState::Stand));
    assert!(!map.despawn_npc(&id));
}

#[test]
fn source_noncombat_entities_are_visible_without_combat_life() {
    let mut map = MapInstance::new("杭州城".to_string());
    let mut npc = instance("东施", "npc-spawn/华东/杭州城/002");
    npc.entity_kind = EntityKind::FriendlyNpc;
    npc.template_mut().entity_kind = EntityKind::FriendlyNpc;
    npc.hp = 0;
    npc.template_mut().life_max = 0;
    map.npcs.push(npc);

    assert_eq!(map.alive_npcs().len(), 1);
    let original_position = (map.npcs[0].x, map.npcs[0].y);
    let passability = PassabilityMap::new();
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    assert!(map
        .process_source_npc_lifecycle(10, &passability, &mut rng)
        .is_empty());
    assert_eq!((map.npcs[0].x, map.npcs[0].y), original_position);
    assert_eq!(map.npcs[0].state, EntityState::Stand);
}

#[test]
fn source_visibility_snapshot_uses_strict_1024_by_768_rectangle() {
    let mut map = MapInstance::new("杭州城".to_string());
    let mut inside = instance("东施", "npc-spawn/inside");
    inside.x = 2_023;
    inside.y = 2_767;
    inside.hp = 0;
    inside.state = EntityState::Dead;
    map.npcs.push(inside);

    let mut x_boundary = instance("西施", "npc-spawn/x-boundary");
    x_boundary.x = 2_024;
    x_boundary.y = 2_000;
    map.npcs.push(x_boundary);

    let mut y_boundary = instance("南施", "npc-spawn/y-boundary");
    y_boundary.x = 2_000;
    y_boundary.y = 2_768;
    map.npcs.push(y_boundary);

    let visible = map.visible_npcs_in(&crate::world::ClientView::player_centred(1_000, 2_000));

    assert_eq!(visible.len(), 1);
    assert_eq!(visible[0].spawn_id, "npc-spawn/inside");
    assert_eq!(visible[0].state, EntityState::Dead);
}

#[test]
fn source_detection_filters_kind_action_safe_map_and_hidden_player() {
    let mut map = MapInstance::new("杭州城".to_string());
    let mut aggressive = instance("山鸡", "npc-spawn/华东/杭州城/003");
    aggressive.source_action = 2;
    aggressive.x = 100;
    aggressive.y = 100;
    map.npcs.push(aggressive);

    let mut passive = instance("野兔", "npc-spawn/华东/杭州城/004");
    passive.source_action = 1;
    passive.x = 100;
    passive.y = 100;
    map.npcs.push(passive);

    let mut friendly = instance("东施", "npc-spawn/华东/杭州城/005");
    friendly.entity_kind = EntityKind::FriendlyNpc;
    friendly.source_action = 2;
    friendly.x = 100;
    friendly.y = 100;
    map.npcs.push(friendly);

    let mut player = NpcPlayerSnapshot {
        name: "少侠".into(),
        map: "杭州城".into(),
        x: 100,
        y: 100,
        direction: 0,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: true,
    };
    assert!(map.acquire_active_npcs_for_player(&player).is_empty());
    player.hidden = false;
    map.pk_mode = 0;
    assert!(map.acquire_active_npcs_for_player(&player).is_empty());
    map.pk_mode = 1;

    let acquired = map.acquire_active_npcs_for_player(&player);

    assert_eq!(acquired, vec![map.npcs[0].id.clone()]);
    assert_eq!(map.npcs[0].target_player, "少侠");
    assert!(map.npcs[1].target_player.is_empty());
    assert!(map.npcs[2].target_player.is_empty());
}

#[tokio::test]
async fn source_detection_waits_ten_ticks_and_first_player_not_nearest_wins() {
    let mut world = validation_world();
    let mut map = MapInstance::new("杭州城".into());
    let mut aggressive = instance("山鸡", "npc-spawn/aggro/001");
    aggressive.source_action = 2;
    aggressive.x = 1_000;
    aggressive.y = 1_000;
    aggressive.template_mut().phys_atk = 30;
    map.npcs.push(aggressive);
    world.maps.insert("杭州城".into(), map);

    let mut first = PlayerState::default();
    first.name = "先到者".into();
    first.map = "杭州城".into();
    first.x = 1_290;
    first.y = 1_000;
    first.life = 5;
    let mut nearest = first.clone();
    nearest.name = "最近者".into();
    // Outside the one-second client aggro ellipse (200), still nearer
    // than the first player inside the ten-second 300×200 scan.
    nearest.x = 1_250;
    world.online.insert(first.name.clone(), first);
    world.online.insert(nearest.name.clone(), nearest);
    world.register_npc_detection_player("先到者", 0);
    world.register_npc_detection_player("最近者", 0);
    let world = crate::world::share(world);

    for _ in 0..9 {
        tick_once(&world).await;
    }
    assert!(world.lease().await.maps["杭州城"].npcs[0]
        .target_player
        .is_empty());

    tick_once(&world).await;

    let world = world.lease().await;
    assert_eq!(world.maps["杭州城"].npcs[0].target_player, "先到者",);
    assert_eq!(world.online["先到者"].life, 5);
    assert_eq!(world.online["最近者"].life, 5);
}

#[tokio::test]
async fn source_detection_ignores_walls_and_party_membership() {
    let mut world = validation_world();
    let mut cells = vec![0; 8 * 8];
    cells[8 + 2] = crate::passability::MAP_OBST;
    world
        .data_mut()
        .passability
        .insert_test_map("测试地图", 8, 8, cells);

    let mut map = MapInstance::new("测试地图".into());
    let mut enemy = instance("山鸡", "npc-spawn/detection/wall-party");
    enemy.source_action = 2;
    enemy.x = 96;
    enemy.y = 48;
    map.npcs.push(enemy);
    world.maps.insert("测试地图".into(), map);

    let mut leader = PlayerState::default();
    leader.name = "隔墙队长".into();
    leader.map = "测试地图".into();
    leader.x = 224;
    leader.y = 48;
    let mut member = leader.clone();
    member.name = "近处队员".into();
    member.x = 97;
    assert!(!world.data.passability.is_segment_passable(
        "测试地图",
        96,
        48,
        leader.x,
        leader.y,
        false,
    ));
    world.parties.create(&leader).expect("create source party");
    world
        .parties
        .accept_invite(&leader.name, &member)
        .expect("join source party");
    assert!(world.players_share_party(&leader.name, &member.name));
    world.online.insert(leader.name.clone(), leader);
    world.online.insert(member.name.clone(), member);
    world.register_npc_detection_player("隔墙队长", 0);
    world.register_npc_detection_player("近处队员", 0);
    let world = crate::world::share(world);

    for _ in 0..10 {
        tick_once(&world).await;
    }

    assert_eq!(
        world.lease().await.maps["测试地图"].npcs[0].target_player,
        "隔墙队长",
    );
}

#[test]
fn source_idle_heal_target_loss_and_rectangular_boundaries_match() {
    let mut map = MapInstance::new("杭州城".into());
    let mut npc = instance("山鸡", "npc-spawn/idle/001");
    npc.source_action = 2;
    npc.x = 1_000;
    npc.y = 1_000;
    npc.hp = 1;
    npc.state = EntityState::Attack;
    npc.record_contribution("先手", 5);
    let original_position = (npc.x, npc.y);
    map.npcs.push(npc);

    map.process_idle_npcs();
    assert_eq!(map.npcs[0].hp, 34);
    assert_eq!(map.npcs[0].state, EntityState::Stand);
    assert_eq!((map.npcs[0].x, map.npcs[0].y), original_position);
    map.process_idle_npcs();
    map.process_idle_npcs();
    assert_eq!(map.npcs[0].hp, 100);
    assert!(map.npcs[0].contributions.is_empty());

    let edge = NpcPlayerSnapshot {
        name: "边界玩家".into(),
        map: "杭州城".into(),
        x: 1_300,
        y: 1_200,
        direction: 0,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let acquired = map.acquire_active_npcs_for_player(&edge);
    assert_eq!(acquired.len(), 1, "detection includes dx=300, dy=200");
    let players = HashMap::from([(edge.name.clone(), edge)]);
    map.maintain_npc_targets(&players);
    assert!(
        map.npcs[0].target_player.is_empty(),
        "active AI immediately loses a target at dy=200"
    );

    map.npcs[0].target_player = "隐身后".into();
    map.npcs[0].active_ai = true;
    let hidden_after_acquisition = NpcPlayerSnapshot {
        name: "隐身后".into(),
        map: "杭州城".into(),
        x: 1_399,
        y: 1_199,
        direction: 0,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: true,
    };
    map.maintain_npc_targets(&HashMap::from([(
        hidden_after_acquisition.name.clone(),
        hidden_after_acquisition,
    )]));
    assert_eq!(map.npcs[0].target_player, "隐身后");
}

#[test]
fn active_npc_physical_and_magic_cadence_matches_source_timer_order() {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("测试地图", 8, 8, vec![0; 8 * 8]);
    let target = NpcPlayerSnapshot {
        name: "少侠".into(),
        map: "测试地图".into(),
        x: 130,
        y: 48,
        direction: 0,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let players = HashMap::from([(target.name.clone(), target)]);
    let mut map = MapInstance::new("测试地图".into());
    let mut npc = instance("山鸡", "npc-spawn/ai/cadence");
    npc.x = 96;
    npc.y = 48;
    npc.target_player = "少侠".into();
    npc.active_ai = true;
    npc.template_mut().attack_interval_secs = 2;
    map.npcs.push(npc);
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    let first = map.process_active_npcs(&players, &passability, &mut rng);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].attack_kind, NpcAttackKind::Physical);
    assert_eq!(map.npcs[0].state, EntityState::Attack);
    assert!(map
        .process_active_npcs(&players, &passability, &mut rng)
        .is_empty());
    let third = map.process_active_npcs(&players, &passability, &mut rng);
    assert_eq!(third.len(), 1);
    assert_eq!(third[0].attack_kind, NpcAttackKind::Physical);

    map.npcs[0].ai_timer = 0;
    map.npcs[0].template_mut().magic_count = 1;
    map.npcs[0].template_mut().magic_interval_secs = 2;
    map.npcs[0].template_mut().magic_files = vec!["\\Skill\\怪物\\百念雷动.txt".into()];
    let magic = map.process_active_npcs(&players, &passability, &mut rng);
    assert_eq!(magic.len(), 1);
    assert_eq!(magic[0].attack_kind, NpcAttackKind::Magic);
    assert_eq!(magic[0].ability, "\\Skill\\怪物\\百念雷动.txt");
    assert_eq!(map.npcs[0].state, EntityState::Magic);
}

#[test]
fn active_npc_effect_duration_decrements_once_per_one_second_ai_pass() {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map("测试地图", 8, 8, vec![0; 8 * 8]);
    let target = NpcPlayerSnapshot {
        name: "少侠".into(),
        map: "测试地图".into(),
        x: 130,
        y: 48,
        direction: 0,
        basic_attack_target: String::new(),
        life: 100,
        life_max: 100,
        dead: false,
        hidden: false,
    };
    let players = HashMap::from([(target.name.clone(), target)]);
    let mut map = MapInstance::new("测试地图".into());
    let mut npc = instance("山鸡", "npc-spawn/ai/effect-clock");
    npc.x = 96;
    npc.y = 48;
    npc.target_player = "少侠".into();
    npc.active_ai = true;
    npc.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
    map.npcs.push(npc);
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    map.process_active_npcs(&players, &passability, &mut rng);

    assert_eq!(
        map.npcs[0].effects.timers[crate::effects::TIMER_LOWER_ATTACK],
        39,
    );
}

#[test]
fn only_a_dead_npc_removed_from_the_active_list_clears_effects() {
    let mut map = MapInstance::new("测试地图".into());
    let mut active = instance("主动怪", "npc-spawn/death/active");
    active.hp = 0;
    active.state = EntityState::Dead;
    active.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
    active.death_effect_cleanup_pending = true;
    let mut idle = instance("待机怪", "npc-spawn/death/idle");
    idle.hp = 0;
    idle.state = EntityState::Dead;
    idle.effects.timers[crate::effects::TIMER_LOWER_ATTACK] = 40;
    map.npcs.extend([active, idle]);

    map.tick_realtime(1);

    assert_eq!(map.npcs[0].effects, Default::default());
    assert_eq!(
        map.npcs[1].effects.timers[crate::effects::TIMER_LOWER_ATTACK],
        40,
    );
}

#[test]
fn enemy_pet_and_summon_navigation_share_source_wall_and_flight_rules() {
    fn blocked_barrier(value: u16) -> PassabilityMap {
        let mut cells = vec![0; 7 * 5];
        for row in 0..5 {
            cells[row * 7 + 3] = value;
        }
        let mut passability = PassabilityMap::new();
        passability.insert_test_map("测试地图", 7, 5, cells);
        passability
    }

    let destination_x = 5 * crate::passability::CELL_WIDTH + crate::passability::CELL_WIDTH / 2;
    let y = 2 * crate::passability::CELL_HEIGHT + crate::passability::CELL_HEIGHT / 2;
    let start_x = crate::passability::CELL_WIDTH + crate::passability::CELL_WIDTH / 2;

    for entity_kind in [EntityKind::Enemy, EntityKind::Pet, EntityKind::Summon] {
        for barrier in [crate::passability::MAP_OBST, crate::passability::LOW_OBST] {
            let passability = blocked_barrier(barrier);
            let mut actor = NpcNavigationState {
                entity_kind,
                x: start_x,
                y,
                direction: 0,
                state: EntityState::Stand,
                speed: 4,
                flying: false,
            };
            for _ in 0..10 {
                advance_npc_navigation(&mut actor, "测试地图", destination_x, y, &passability);
                assert!(passability.is_passable("测试地图", actor.x, actor.y, false));
                assert!(actor.x < 3 * crate::passability::CELL_WIDTH);
            }
        }

        let low_obstacle = blocked_barrier(crate::passability::LOW_OBST);
        let mut flying = NpcNavigationState {
            entity_kind,
            x: start_x,
            y,
            direction: 0,
            state: EntityState::Stand,
            speed: 4,
            flying: true,
        };
        for _ in 0..3 {
            advance_npc_navigation(&mut flying, "测试地图", destination_x, y, &low_obstacle);
        }
        assert_eq!((flying.x, flying.y), (destination_x, y));

        let wall = blocked_barrier(crate::passability::MAP_OBST);
        let mut flying_at_wall = NpcNavigationState {
            x: start_x,
            ..flying
        };
        advance_npc_navigation(&mut flying_at_wall, "测试地图", destination_x, y, &wall);
        assert!(flying_at_wall.x < 3 * crate::passability::CELL_WIDTH);
    }
}

#[tokio::test]
async fn npc_attack_is_delivered_on_the_following_world_tick() {
    let mut world = validation_world();
    let mut map = MapInstance::new("测试地图".into());
    let mut npc = instance("山鸡", "npc-spawn/ai/delayed-hit");
    npc.x = 96;
    npc.y = 48;
    npc.target_player = "少侠".into();
    npc.active_ai = true;
    npc.template_mut().attack_interval_secs = 2;
    map.npcs.push(npc);
    world.maps.insert("测试地图".into(), map);

    let mut player = PlayerState::default();
    player.name = "少侠".into();
    player.map = "测试地图".into();
    player.x = 130;
    player.y = 48;
    player.life = 100;
    player.life_max = 100;
    world.online.insert(player.name.clone(), player);
    let (sender, mut receiver) = mpsc::channel(crate::world::mailboxes::LANE_CAPACITY);
    world.mailboxes.npc_hits.attach("少侠".into(), sender);
    let world = crate::world::share(world);

    tick_once(&world).await;
    assert!(receiver.try_recv().is_err());
    tick_once(&world).await;
    let hit = receiver.try_recv().expect("source delayed NPC hit");
    assert_eq!(hit.target_player, "少侠");
    assert_eq!(hit.attack_kind, NpcAttackKind::Physical);
    assert_eq!((hit.target_origin_x, hit.target_origin_y), (130, 48));
}

#[test]
fn respawn_preserves_runtime_and_spawn_identity() {
    let mut map = MapInstance::new("杭州城".to_string());
    let mut npc = instance("花蝴蝶", "npc-spawn/华东/杭州城/001");
    npc.template_mut().fixed_position = true;
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.relive_timer = 10;
    let id = npc.id.clone();
    let spawn_id = npc.spawn_id.clone();
    map.npcs.push(npc);

    let passability = PassabilityMap::new();
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);
    let respawned = map.process_source_npc_lifecycle(10, &passability, &mut rng);

    assert_eq!(respawned, vec![id.clone()]);
    assert_eq!(map.npcs[0].id, id);
    assert_eq!(map.npcs[0].spawn_id, spawn_id);
    assert_eq!(map.npcs[0].hp, map.npcs[0].template.life_max);
    assert_eq!(map.npcs[0].state, EntityState::Stand);
}

#[test]
fn fixed_respawn_publishes_delete_then_spawn_at_source_home() {
    let mut map = MapInstance::new("测试地图".to_string());
    let mut events = map.observe();
    let mut npc = instance("山贼", "npc-spawn/test/fixed-respawn");
    npc.template_mut().fixed_position = true;
    npc.home_x = 224;
    npc.home_y = 144;
    npc.x = 480;
    npc.y = 336;
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.relive_timer = 10;
    let id = npc.id.clone();
    map.npcs.push(npc);
    let passability = PassabilityMap::new();
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    let reset = map.process_source_npc_lifecycle(10, &passability, &mut rng);

    assert_eq!(reset, vec![id.clone()]);
    assert_eq!((map.npcs[0].x, map.npcs[0].y), (224, 144));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcDespawned { id: event_id }) if event_id == id
    ));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcSpawned { npc }) if npc.id == id && npc.state == EntityState::Stand
    ));
}

#[test]
fn temporary_npcs_expire_and_high_source_actions_bypass_lifecycle() {
    let mut map = MapInstance::new("测试地图".to_string());
    let mut temporary = instance("任务怪", "npc-spawn/test/temporary");
    temporary.template_mut().source_type = 1;
    temporary.temporary_lifetime_secs = 20;
    let temporary_id = temporary.id.clone();
    let mut bypassed = instance("脚本怪", "npc-spawn/test/script-owned");
    bypassed.source_action = 4;
    bypassed.hp = 0;
    bypassed.state = EntityState::Dead;
    bypassed.relive_timer = 10;
    let bypassed_id = bypassed.id.clone();
    map.npcs.extend([temporary, bypassed]);
    let passability = PassabilityMap::new();
    let mut rng = rand::rngs::mock::StepRng::new(0, 0);

    assert!(map
        .process_source_npc_lifecycle(10, &passability, &mut rng)
        .is_empty());
    assert_eq!(
        map.find_npc(&temporary_id).unwrap().temporary_lifetime_secs,
        10
    );
    let removed = map.process_source_npc_lifecycle(10, &passability, &mut rng);

    assert_eq!(removed, vec![temporary_id]);
    let bypassed = map
        .find_npc(&bypassed_id)
        .expect("script-owned NPC retained");
    assert_eq!(bypassed.relive_timer, 10);
    assert_eq!(bypassed.state, EntityState::Dead);
}

#[test]
fn random_respawn_uses_a_valid_non_city_source_cell() {
    let mut passability = PassabilityMap::new();
    passability.insert_test_map_with_city(
        "测试地图",
        16,
        32,
        vec![0; 16 * 32],
        [[320, 128], [128, 320], [320, 512], [512, 320]],
    );
    let mut map = MapInstance::new("测试地图".to_string());
    let mut npc = instance("山鸡", "npc-spawn/test/random-respawn");
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.relive_timer = 10;
    map.npcs.push(npc);
    let mut rng = rand::rngs::StdRng::seed_from_u64(0x584c_5159);

    map.process_source_npc_lifecycle(10, &passability, &mut rng);

    let npc = &map.npcs[0];
    assert!(npc.is_alive());
    assert!(passability.is_passable("测试地图", npc.x, npc.y, false));
    assert!(!passability.source_city_contains("测试地图", npc.x, npc.y));
    assert_eq!(npc.x % crate::passability::CELL_WIDTH, 32);
    assert_eq!(npc.y % crate::passability::CELL_HEIGHT, 16);
    assert!(npc.direction < 8);
}

#[tokio::test]
async fn npc_relive_timer_advances_only_on_the_tenth_world_tick() {
    let mut world = validation_world();
    let mut map = MapInstance::new("测试地图".to_string());
    let mut npc = instance("山贼", "npc-spawn/test/quantized-respawn");
    npc.template_mut().fixed_position = true;
    npc.hp = 0;
    npc.state = EntityState::Dead;
    npc.relive_timer = 10;
    let id = npc.id.clone();
    map.npcs.push(npc);
    world.maps.insert("测试地图".into(), map);
    let world = crate::world::share(world);

    for _ in 0..9 {
        tick_once(&world).await;
    }
    {
        let locked = world.lease().await;
        let npc = locked.maps["测试地图"].find_npc(&id).unwrap();
        assert_eq!(npc.relive_timer, 10);
        assert_eq!(npc.state, EntityState::Dead);
    }

    tick_once(&world).await;
    let locked = world.lease().await;
    let npc = locked.maps["测试地图"].find_npc(&id).unwrap();
    assert_eq!(npc.relive_timer, 0);
    assert_eq!(npc.state, EntityState::Stand);
    assert_eq!(npc.hp, npc.template.life_max);
}

#[test]
fn converted_source_catalogue_loads_without_identity_collisions() {
    // Arrange: preserve the original .npc/MapList corpus separately from
    // the actor recovered from Task/主线任务/玲珑宝盒之怪.txt:2.
    const RECOVERED_CHEST: &str = "npc-spawn/source-task-actor/奇石洞/玲珑宝盒/001";
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let fixed: HashMap<String, Vec<SpawnEntry>> = serde_json::from_str(
        &std::fs::read_to_string(data_dir.join("monsters").join("by_map.json"))
            .expect("read source spawns"),
    )
    .expect("decode source spawns");
    let populations: HashMap<String, Vec<PopulationSpawnEntry>> = serde_json::from_str(
        &std::fs::read_to_string(data_dir.join("monsters").join("population_by_map.json"))
            .expect("read population spawns"),
    )
    .expect("decode population spawns");
    let fixed_by_id: HashMap<&str, &SpawnEntry> = fixed
        .values()
        .flatten()
        .map(|entry| (entry.spawn_id.as_str(), entry))
        .collect();
    let population_by_id: HashMap<&str, &PopulationSpawnEntry> = populations
        .values()
        .flatten()
        .map(|entry| (entry.spawn_id.as_str(), entry))
        .collect();
    let source_spawn_ids: HashSet<&str> = fixed_by_id
        .keys()
        .chain(population_by_id.keys())
        .copied()
        .collect();
    let fixed_count: usize = fixed.values().map(Vec::len).sum();
    let static_fixed: Vec<&SpawnEntry> = fixed
        .values()
        .flatten()
        .filter(|entry| entry.source_file.ends_with(".npc"))
        .collect();
    let recovered: Vec<&SpawnEntry> = fixed
        .values()
        .flatten()
        .filter(|entry| !entry.source_file.ends_with(".npc"))
        .collect();
    let population_count: usize = populations.values().map(Vec::len).sum();
    let source_map_names: HashSet<&str> = fixed
        .keys()
        .chain(populations.keys())
        .map(String::as_str)
        .collect();
    let source_template_ids: HashSet<&str> = static_fixed
        .iter()
        .map(|entry| entry.template_id.as_str())
        .chain(
            populations
                .values()
                .flatten()
                .map(|entry| entry.template_id.as_str()),
        )
        .collect();
    let templates = load_npc_templates(&data_dir).expect("load templates");
    let passability = PassabilityMap::load(&data_dir);
    let mounts = MountCatalogue::load(&data_dir).expect("load mounts");
    let skills = crate::skills::SkillCatalogue::load(&data_dir);
    let mut world = World::new(templates, skills, passability, mounts);

    // Act
    load_and_spawn_all_maps(&mut world, &data_dir).expect("spawn source maps");

    // Assert: recovered task actors must have explicit provenance rather
    // than being folded into changed historical corpus totals.
    assert_eq!(static_fixed.len(), 1_962);
    assert_eq!(recovered.len(), 1);
    let chest = recovered[0];
    assert_eq!(chest.spawn_id, RECOVERED_CHEST);
    assert_eq!(chest.name, "玲珑宝盒");
    assert_eq!(chest.template_id, "npc-template/npc-list/玲珑宝盒");
    assert_eq!(chest.source_file, "Task/主线任务/玲珑宝盒之怪.txt");
    assert_eq!(chest.source_section, 2);
    assert_eq!(chest.map_name, "奇石洞");
    assert_eq!((chest.x, chest.y), (1_184, 17_872));
    assert_eq!(chest.entity_kind, EntityKind::FriendlyNpc);
    assert_eq!(chest.interaction, EntityInteraction::Talk);
    assert_eq!(chest.source_action, 0);
    assert!(!chest.has_anchor);
    assert!(!source_template_ids.contains(chest.template_id.as_str()));
    assert_eq!(world.data.source_map_npcs.fixed_count(), fixed_count);
    let custom_v3_maps = crate::passability::client_obstacles::CUSTOM_V3_MAPS;
    let custom_population_count: usize = populations
        .iter()
        .filter(|(map, _)| custom_v3_maps.contains(&map.as_str()))
        .map(|(_, entries)| entries.len())
        .sum();
    let legacy_population_count = population_count - custom_population_count;
    assert_eq!(legacy_population_count, 64_899);
    assert!(custom_population_count > 0);
    assert_eq!(
        world.data.source_map_npcs.population_count(),
        64_899 + custom_population_count
    );
    assert_eq!(
        world.data.source_map_npcs.map_names().len(),
        92 + custom_v3_maps.len()
    );

    assert_eq!(
        world
            .data
            .npc_templates
            .values()
            .filter(|template| template.flying)
            .count(),
        39,
    );

    // The remake quest-target overlay (quest_target_spawns.json) is not
    // part of the converted source corpus; it is checked separately.
    let (overlay_npcs, npcs): (Vec<&NpcInstance>, Vec<&NpcInstance>) = world
        .maps
        .values()
        .flat_map(|map| &map.npcs)
        .partition(|npc| npc.provenance.origin == NpcSpawnOrigin::QuestTargetOverlay);
    assert_eq!(
        overlay_npcs.len(),
        world.data.source_map_npcs.quest_target_count()
    );
    assert_eq!(overlay_npcs.len(), 62);
    let spawn_ids: HashSet<&str> = npcs.iter().map(|npc| npc.spawn_id.as_str()).collect();
    let runtime_ids: HashSet<&str> = npcs.iter().map(|npc| npc.id.as_str()).collect();
    let static_npcs: Vec<&NpcInstance> = npcs
        .iter()
        .copied()
        .filter(|npc| npc.spawn_id != RECOVERED_CHEST)
        .collect();

    let legacy_static_npcs: Vec<&NpcInstance> = world
        .maps
        .iter()
        .filter(|(map_name, _)| !custom_v3_maps.contains(&map_name.as_str()))
        .flat_map(|(_, map)| &map.npcs)
        .filter(|npc| {
            npc.provenance.origin != NpcSpawnOrigin::QuestTargetOverlay
                && npc.spawn_id != RECOVERED_CHEST
        })
        .collect();
    let legacy_source_template_ids: HashSet<&str> = static_fixed
        .iter()
        .map(|entry| entry.template_id.as_str())
        .chain(
            populations
                .iter()
                .filter(|(map, _)| !custom_v3_maps.contains(&map.as_str()))
                .flat_map(|(_, entries)| entries.iter().map(|entry| entry.template_id.as_str())),
        )
        .collect();

    assert_eq!(fixed_count, static_fixed.len() + recovered.len());
    assert_eq!(population_count, 64_899 + custom_population_count);
    assert_eq!(source_map_names.len(), 92 + custom_v3_maps.len());
    assert_eq!(legacy_source_template_ids.len(), 1_554);
    assert_eq!(source_spawn_ids.len(), fixed_count + population_count);
    assert_eq!(world.maps.len(), source_map_names.len());
    assert_eq!(npcs.len(), fixed_count + population_count);
    assert_eq!(spawn_ids.len(), npcs.len());
    assert_eq!(runtime_ids.len(), npcs.len());
    assert_eq!(static_npcs.len(), static_fixed.len() + population_count);
    assert_eq!(
        legacy_static_npcs.len(),
        static_fixed.len() + legacy_population_count
    );
    let recovered_npc = world.maps["奇石洞"]
        .npcs
        .iter()
        .find(|npc| npc.spawn_id == RECOVERED_CHEST)
        .expect("source-recovered task actor is present in its source map");
    assert_eq!(recovered_npc.entity_kind, EntityKind::FriendlyNpc);
    assert_eq!(recovered_npc.interaction, EntityInteraction::Talk);
    assert_eq!(recovered_npc.source_action, 0);
    assert!(!recovered_npc.has_anchor);
    let hangzhou = world.maps.get("杭州城").expect("Hangzhou source map");
    assert_eq!(hangzhou.npcs.len(), 3_248);
    assert_eq!(
        hangzhou.npcs.first().map(|npc| npc.spawn_id.as_str()),
        Some("npc-spawn/population/杭州城/蓝蝴蝶/0001")
    );
    assert!(hangzhou.npcs.first().unwrap().template.flying);
    assert_eq!(
        hangzhou.npcs.get(2_796).map(|npc| npc.spawn_id.as_str()),
        Some("npc-spawn/华东/杭州城/001")
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.entity_kind == EntityKind::Enemy)
            .count(),
        // 19 placement-only NPCs (大壮, 妖狐, 迷宫小妖) are ACT_TALK.
        58_948
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.entity_kind == EntityKind::FriendlyNpc)
            .count(),
        // + the five client-only 洞庭湖 NPCs (map1.big 洞庭湖.npc 5-9).
        1_407
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.entity_kind == EntityKind::TaskObject)
            .count(),
        6_506
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.source_action == 0)
            .count(),
        1_407
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.source_action == 1)
            .count(),
        16_965
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.source_action == 2)
            .count(),
        41_983
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.source_action == 3)
            .count(),
        2_106
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.source_action == 4)
            .count(),
        2_380
    );
    assert_eq!(
        legacy_static_npcs
            .iter()
            .filter(|npc| npc.source_action == 5)
            .count(),
        2_020
    );
    assert_eq!(
        legacy_static_npcs.iter().filter(|npc| npc.has_anchor).count(),
        66_861
    );
    assert!(npcs.iter().all(|npc| {
        npc.id == runtime_entity_id(&npc.spawn_id)
            && !npc.template.template_id.is_empty()
            && !npc.chr_file.is_empty()
            && npc.state == EntityState::Stand
            && npc.element != WuXing::Unspecified
            && (npc.home_x, npc.home_y) == (npc.x, npc.y)
    }));
    for npc in npcs {
        if let Some(source) = fixed_by_id.get(npc.spawn_id.as_str()) {
            assert_eq!(npc.provenance.origin, NpcSpawnOrigin::Fixed);
            assert_eq!(npc.provenance.source_file, source.source_file);
            assert_eq!(npc.provenance.source_index, source.source_section);
            assert_eq!(npc.provenance.source_slot, 0);
            assert_eq!(npc.template.template_id, source.template_id);
            assert_eq!(npc.chr_file, source.chr_file);
            assert_eq!(npc.direction, source.direction);
            assert_eq!(npc.interaction, source.interaction);
            assert_eq!(npc.source_action, source.source_action);
            assert_eq!(
                (npc.anchor_x, npc.anchor_y),
                (source.anchor_x, source.anchor_y)
            );
            assert_eq!((npc.home_x, npc.home_y), (source.home_x, source.home_y));
        } else {
            let source = population_by_id
                .get(npc.spawn_id.as_str())
                .expect("runtime spawn retains its source population slot");
            assert_eq!(npc.provenance.origin, NpcSpawnOrigin::MapList);
            assert_eq!(npc.provenance.source_file, source.source_file);
            assert_eq!(npc.provenance.source_index, source.source_row);
            assert_eq!(npc.provenance.source_slot, source.source_slot);
            assert_eq!(npc.template.template_id, source.template_id);
            assert_eq!(npc.direction, source.direction);
            assert_eq!(
                (npc.anchor_x, npc.anchor_y),
                (source.anchor_x, source.anchor_y)
            );
            assert_eq!((npc.home_x, npc.home_y), (source.x, source.y));
            assert_eq!(npc.entity_kind, npc.template.entity_kind);
            assert_eq!(npc.interaction, npc.template.interaction);
            assert_eq!(npc.source_action, npc.template.source_action);
        }
        assert_eq!(
            npc.template.behavior,
            if npc.entity_kind != EntityKind::Enemy {
                0
            } else if npc.template.source_class > 0 {
                2
            } else {
                1
            }
        );
    }
}

#[test]
fn source_map_replacement_retires_runtime_id_even_when_spawn_and_name_repeat() {
    // Arrange: the source placement and displayed name are unchanged by a
    // complete map reload, but each loaded KsNpc is a new entity.
    let map_name = "测试地图";
    let spawn_id = "npc-spawn/test/reloaded-monster";
    let mut world = validation_world();
    let mut map = MapInstance::new(map_name.into());
    let initial = instance("山贼", spawn_id);
    let initial_id = initial.id.clone();
    map.npcs.push(initial);
    let mut events = map.observe();
    world.maps.insert(map_name.into(), map);

    // Act: replace the whole source population twice at the same slot.
    let mut ids = vec![initial_id];
    let mut outcomes = Vec::new();
    for _ in 0..2 {
        let outcome = world
            .replace_source_map_npcs(vec![(map_name.into(), vec![instance("山贼", spawn_id)])])
            .expect("source map replacement");
        outcomes.push(outcome);
        ids.push(world.maps[map_name].npcs[0].id.clone());
    }

    // Assert: old command IDs must not resolve to a different incarnation.
    assert!(outcomes
        .iter()
        .all(|outcome| (outcome.removed, outcome.spawned) == (1, 1)));
    assert_eq!(ids.iter().collect::<HashSet<_>>().len(), 3);
    let current = &world.maps[map_name].npcs[0];
    assert_eq!(current.spawn_id, spawn_id);
    assert_eq!(current.template.name, "山贼");
    for old_id in &ids[..2] {
        assert_eq!(
            world
                .validate_entity_target(map_name, 10, 20, old_id, EntityIntent::Attack)
                .unwrap_err(),
            EntityTargetError::UnknownOrCrossMapEntity
        );
    }
    assert_eq!(
        world
            .validate_entity_target(map_name, 10, 20, &ids[2], EntityIntent::Attack)
            .expect("current source incarnation")
            .id,
        ids[2]
    );
    for pair in ids.windows(2) {
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcDespawned { id }) if id == pair[0]
        ));
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcSpawned { npc })
                if npc.id == pair[1] && npc.spawn_id == spawn_id && npc.name == "山贼"
        ));
    }
    assert!(events.try_recv().is_err());
}

#[test]
fn map_npc_reset_is_transactional_preserves_owned_entities_and_orders_visibility() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let map_name = "花雨洞二层";
    let mut world = validation_world();
    world.data_mut().source_portals =
        SourcePortalCatalogue::load(&data_dir).expect("source map-file catalogue");
    world
        .data_mut()
        .passability
        .insert_test_map(map_name, 64, 64, vec![0; 64 * 64]);

    let mut population_template = template("随机怪");
    population_template.npc_list_backed = true;
    let population_template_id = population_template.template_id.clone();
    let mut fixed_template = template("固定怪");
    fixed_template.fixed_position = true;
    let fixed_template_id = fixed_template.template_id.clone();
    world
        .data_mut()
        .npc_templates
        .insert(population_template_id.clone(), population_template.into());
    world
        .data_mut()
        .npc_templates
        .insert(fixed_template_id.clone(), fixed_template.into());

    let population = PopulationSpawnEntry {
        template_id: population_template_id.clone(),
        spawn_id: "npc-spawn/population/花雨洞二层/随机怪/0001".into(),
        name: "随机怪".into(),
        x: 608,
        y: 848,
        direction: 2,
        anchor_x: 43,
        anchor_y: 62,
        has_anchor: true,
        source_file: "Data/MapList.txt".into(),
        source_row: 1,
        source_slot: 1,
    };
    let fixed = SpawnEntry {
        template_id: fixed_template_id,
        spawn_id: "npc-spawn/华东/花雨洞二层/001".into(),
        entity_kind: EntityKind::Enemy,
        chr_file: "/char/test.chr".into(),
        direction: 7,
        interaction: EntityInteraction::PassiveAttack,
        source_action: 1,
        anchor_x: 159,
        anchor_y: 153,
        has_anchor: true,
        home_x: 1_288,
        home_y: 803,
        source_file: "华东/花雨洞二层.npc".into(),
        source_section: 1,
        name: "固定怪".into(),
        x: 1_288,
        y: 803,
        map_name: map_name.into(),
    };
    world.data_mut().source_map_npcs = SourceMapNpcCatalogue {
        populations: HashMap::from([(map_name.into(), vec![population])]),
        fixed: HashMap::from([(map_name.into(), vec![fixed])]),
        quest_targets: Default::default(),
    };

    let mut rng = rand::rngs::StdRng::seed_from_u64(7);
    let mut initial = world
        .data
        .source_map_npcs
        .instantiate_map(
            map_name,
            &world.data.npc_templates,
            &world.data.passability,
            false,
            &mut rng,
        )
        .expect("initial source instances");
    let old_population_id = initial[0].id.clone();
    let old_fixed_id = initial[1].id.clone();
    let mut dynamic = instance("脚本怪", "npc-spawn/runtime/event");
    dynamic.provenance.origin = NpcSpawnOrigin::Runtime;
    let dynamic_id = dynamic.id.clone();
    initial.push(dynamic);
    let mut owned = selected_summon_instance("主人", 900, 900, 3);
    owned.owned_target_id.clone_from(&old_population_id);
    let owned_id = owned.id.clone();
    initial.push(owned);

    let mut map = MapInstance::new(map_name.into());
    map.npcs = initial;
    map.drop_item_with_rng(
        ItemSlot {
            name: "保留地面物".into(),
            quantity: 1,
            ..ItemSlot::default()
        },
        1_000,
        1_000,
        String::new(),
        &mut rng,
    );
    let floor_id = map.floor_items[0].id.clone();
    let mut events = map.observe();
    world.maps.insert(map_name.into(), map);

    let mut player = PlayerState {
        name: "主人".into(),
        map: map_name.into(),
        basic_attack_target: old_population_id.clone(),
        ..PlayerState::default()
    };
    player.basic_attack_phase = 1;
    world.online.insert(player.name.clone(), player);
    let pending = |npc_id: &str| PendingNpcHit {
        remaining_ticks: 1,
        hit: NpcAggroHit {
            map_id: map_name.into(),
            npc_id: npc_id.into(),
            npc_name: "测试攻击者".into(),
            target_player: "主人".into(),
            target_kind: NpcTargetKind::Player,
            target_entity_id: player_entity_id("主人"),
            attack_kind: NpcAttackKind::Physical,
            ability: String::new(),
            target_origin_x: 900,
            target_origin_y: 900,
        },
    };
    world.pending_npc_hits = vec![pending(&old_population_id), pending(&owned_id)];

    // A bad retained definition fails before the live map changes or
    // publishes its first despawn.
    world
        .data_mut()
        .source_map_npcs
        .populations
        .get_mut(map_name)
        .unwrap()[0]
        .template_id = "npc-template/missing".into();
    let before_ids = world.maps[map_name]
        .npcs
        .iter()
        .map(|npc| npc.id.clone())
        .collect::<Vec<_>>();
    let error = world
        .reset_source_map_npcs_with_rng(map_name, true, &mut rng)
        .expect_err("missing replacement template");
    assert!(error.to_string().contains("no template"));
    assert_eq!(
        world.maps[map_name]
            .npcs
            .iter()
            .map(|npc| npc.id.clone())
            .collect::<Vec<_>>(),
        before_ids
    );
    assert!(events.try_recv().is_err());
    world
        .data_mut()
        .source_map_npcs
        .populations
        .get_mut(map_name)
        .unwrap()[0]
        .template_id = population_template_id;

    let outcome = world
        .reset_source_map_npcs_with_rng(map_name, true, &mut rng)
        .expect("selected source reload");
    assert_eq!(
        outcome,
        MapNpcResetOutcome {
            maps: vec![map_name.into()],
            removed: 3,
            spawned: 2,
        }
    );
    let map = &world.maps[map_name];
    assert_eq!(map.npcs.len(), 3);
    assert_eq!(map.npcs[0].id, owned_id);
    assert!(map.npcs[0].owned_target_id.is_empty());
    assert_eq!(map.npcs[1].provenance.origin, NpcSpawnOrigin::MapList);
    assert_eq!(map.npcs[2].provenance.origin, NpcSpawnOrigin::Fixed);
    assert_eq!(
        (map.npcs[2].x, map.npcs[2].y, map.npcs[2].direction),
        (1_288, 803, 7)
    );
    assert_eq!(map.floor_items[0].id, floor_id);
    assert!(world.online["主人"].basic_attack_target.is_empty());
    assert_eq!(world.online["主人"].basic_attack_phase, 0);
    assert_eq!(world.pending_npc_hits.len(), 1);
    assert_eq!(world.pending_npc_hits[0].hit.npc_id, owned_id);

    for expected in [&old_population_id, &old_fixed_id, &dynamic_id] {
        assert!(matches!(
            events.try_recv(),
            Ok(S2cMsg::NpcDespawned { id }) if id == *expected
        ));
    }
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcSpawned { npc })
            if npc.spawn_id.starts_with("npc-spawn/population/")
    ));
    assert!(matches!(
        events.try_recv(),
        Ok(S2cMsg::NpcSpawned { npc })
            if npc.spawn_id == "npc-spawn/华东/花雨洞二层/001"
    ));
    assert!(events.try_recv().is_err());

    let outcome = world
        .reset_source_map_npcs_with_rng(map_name, false, &mut rng)
        .expect("selected source free");
    assert_eq!((outcome.removed, outcome.spawned), (2, 0));
    assert_eq!(world.maps[map_name].npcs.len(), 1);
    assert_eq!(world.maps[map_name].npcs[0].id, owned_id);
    assert_eq!(world.maps[map_name].floor_items[0].id, floor_id);
}

#[test]
fn selected_maximum_map_reset_burst_does_not_lag_subscribers() {
    let data_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let map_name = "七星洞二层";
    let mut world = validation_world();
    world.data_mut().source_portals =
        SourcePortalCatalogue::load(&data_dir).expect("source map-file catalogue");
    world
        .data_mut()
        .passability
        .insert_test_map(map_name, 64, 64, vec![0; 64 * 64]);
    let source_template = template("批量怪");
    let template_id = source_template.template_id.clone();
    world
        .data_mut()
        .npc_templates
        .insert(template_id.clone(), source_template.into());
    let entries = (1..=340)
        .map(|slot| PopulationSpawnEntry {
            template_id: template_id.clone(),
            spawn_id: format!("npc-spawn/population/{map_name}/批量怪/{slot:04}"),
            name: "批量怪".into(),
            x: 608,
            y: 848,
            direction: 2,
            anchor_x: 43,
            anchor_y: 62,
            has_anchor: true,
            source_file: "Data/MapList.txt".into(),
            source_row: 1,
            source_slot: slot,
        })
        .collect::<Vec<_>>();
    world.data_mut().source_map_npcs = SourceMapNpcCatalogue {
        populations: HashMap::from([(map_name.into(), entries)]),
        fixed: HashMap::new(),
        quest_targets: Default::default(),
    };
    let mut rng = rand::rngs::StdRng::seed_from_u64(11);
    let initial = world
        .data
        .source_map_npcs
        .instantiate_map(
            map_name,
            &world.data.npc_templates,
            &world.data.passability,
            false,
            &mut rng,
        )
        .expect("initial population");
    let mut map = MapInstance::new(map_name.into());
    map.npcs = initial;
    let mut events = map.observe();
    world.maps.insert(map_name.into(), map);

    let outcome = world
        .reset_source_map_npcs_with_rng(map_name, true, &mut rng)
        .expect("maximum selected reset");
    assert_eq!((outcome.removed, outcome.spawned), (340, 340));
    for index in 0..680 {
        let event = events.try_recv().expect("complete reset burst");
        assert_eq!(matches!(event, S2cMsg::NpcDespawned { .. }), index < 340);
    }
    assert!(events.try_recv().is_err());
}

#[tokio::test]
async fn source_reward_log_clears_on_the_global_uptime_day_tick() {
    let mut source_world = validation_world();
    source_world.source_reward_timer_ticks = 86_399;
    assert!(source_world.source_death_scripts.record_task_reward(
        "测试者",
        "奖励脚本",
        10,
        0,
        0,
        0,
    ));
    let world = crate::world::share(source_world);

    tick_once(&world).await;

    let world = world.lease().await;
    assert_eq!(world.source_reward_timer_ticks, 0);
    assert_eq!(world.source_death_scripts.task_reward_count(), 0);
}

#[test]
fn selected_minute_script_global_experience_window_is_inclusive_once() {
    let time = |hour, minute, second| {
        chrono::NaiveTime::from_hms_opt(hour, minute, second).expect("valid fixture time")
    };
    assert_eq!(source_global_experience_at(time(19, 59, 59)), None);
    assert_eq!(source_global_experience_at(time(20, 0, 0)), Some(100));
    assert_eq!(source_global_experience_at(time(21, 59, 59)), Some(100));
    assert_eq!(source_global_experience_at(time(22, 0, 0)), Some(100));
    assert_eq!(source_global_experience_at(time(22, 0, 1)), None);
}

fn monster_siege_world() -> World {
    let mut world = validation_world();
    world
        .data_mut()
        .passability
        .insert_test_map("杭州城", 700, 900, vec![0; 700 * 900]);
    world
        .maps
        .insert("杭州城".into(), MapInstance::new("杭州城".into()));
    for name in ["鬼兵头目", "鬼兵精锐"] {
        let source = template(name);
        world
            .data_mut()
            .npc_templates
            .insert(source.template_id.clone(), source.into());
    }
    for name in ["幽冥鬼王分身", "鬼王援兵"] {
        let mut source = template(name);
        source.entity_kind = EntityKind::FriendlyNpc;
        source.interaction = EntityInteraction::Talk;
        source.source_action = 0;
        world
            .data_mut()
            .npc_templates
            .insert(source.template_id.clone(), source.into());
    }
    world
}

fn source_sunday(hour: u32, minute: u32, second: u32) -> chrono::DateTime<chrono::Local> {
    chrono::Local
        .with_ymd_and_hms(2026, 9, 6, hour, minute, second)
        .single()
        .expect("unambiguous source Sunday fixture")
}

#[test]
fn monster_siege_first_sunday_wave_spawns_the_exact_four_gate_population_once() {
    // Arrange
    let mut world = monster_siege_world();
    let mut events = world.maps["杭州城"].observe();

    // Act
    world.run_source_monster_siege_minute(source_sunday(9, 1, 0));

    // Assert
    let map = &world.maps["杭州城"];
    assert_eq!(world.source_monster_siege_state, 1);
    assert_eq!(
        map.npcs
            .iter()
            .filter(|npc| npc.template.name == "鬼兵头目")
            .count(),
        4
    );
    assert_eq!(
        map.npcs
            .iter()
            .filter(|npc| npc.template.name == "鬼兵精锐")
            .count(),
        36
    );
    assert!(map.npcs.iter().all(|npc| npc.template.source_type == 1));
    assert!(map
        .npcs
        .iter()
        .any(|npc| { npc.template.name == "鬼兵头目" && (npc.x, npc.y) == (20035, 5087) }));
    let mut messages = Vec::new();
    while let Ok(event) = events.try_recv() {
        if let S2cMsg::Chat { text, .. } | S2cMsg::SystemLine { text, .. } = event {
            messages.push(text);
        }
    }
    assert_eq!(messages.len(), 5);
    assert_eq!(messages[0], "『怪物攻城』活动开始！");
    assert_eq!(
        &messages[1..],
        &[
            "杭州城北门出现大批鬼王精锐！请将士们奋勇抗敌！",
            "杭州城南门出现大批鬼王精锐！请将士们奋勇抗敌！",
            "杭州城西门出现大批鬼王精锐！请将士们奋勇抗敌！",
            "杭州城东门出现大批鬼王精锐！请将士们奋勇抗敌！",
        ]
    );
}

#[test]
fn monster_siege_second_wave_waits_while_a_first_wave_guard_is_alive() {
    // Arrange
    let mut world = monster_siege_world();
    world.source_monster_siege_state = 1;
    world.maps.get_mut("杭州城").unwrap().npcs.push(instance(
        "鬼兵头目",
        "npc-spawn/source-script/remaining-head",
    ));

    // Act
    world.run_source_monster_siege_minute(source_sunday(9, 6, 0));

    // Assert
    assert_eq!(world.source_monster_siege_state, 1);
    assert_eq!(world.maps["杭州城"].npcs.len(), 1);
    assert!(world.maps["杭州城"].npcs.iter().all(|npc| {
        !matches!(npc.template.name.as_str(), "幽冥鬼王分身" | "鬼王援兵")
    }));
}

#[test]
fn monster_siege_cleared_first_wave_spawns_proxies_and_repeats_four_gate_guards() {
    // Arrange
    let mut world = monster_siege_world();
    world.source_monster_siege_state = 1;

    // Act
    world.run_source_monster_siege_minute(source_sunday(9, 6, 0));

    // Assert
    let map = &world.maps["杭州城"];
    assert_eq!(world.source_monster_siege_state, 2);
    for (name, expected) in [
        ("幽冥鬼王分身", 10),
        ("鬼王援兵", 130),
        ("鬼兵头目", 4),
        ("鬼兵精锐", 36),
    ] {
        assert_eq!(
            map.npcs
                .iter()
                .filter(|npc| npc.template.name == name)
                .count(),
            expected,
            "selected source count for {name}"
        );
    }
    assert!(map
        .npcs
        .iter()
        .filter(|npc| matches!(npc.template.name.as_str(), "幽冥鬼王分身" | "鬼王援兵"))
        .all(|npc| {
            npc.entity_kind == EntityKind::FriendlyNpc && npc.interaction == EntityInteraction::Talk
        }));
}

#[test]
fn monster_siege_does_not_run_on_saturday() {
    // Arrange
    let mut world = monster_siege_world();
    let saturday = chrono::Local
        .with_ymd_and_hms(2026, 9, 5, 9, 1, 0)
        .single()
        .expect("unambiguous source Saturday fixture");

    // Act
    world.run_source_monster_siege_minute(saturday);

    // Assert
    assert_eq!(world.source_monster_siege_state, 0);
    assert!(world.maps["杭州城"].npcs.is_empty());
}

#[test]
fn lazy_public_maps_start_unpopulated_and_populate_on_demand() {
    let data_dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let templates = load_npc_templates(&data_dir).expect("npc templates");
    let passability = crate::passability::PassabilityMap::load(&data_dir);
    let mut world = World::new(
        templates,
        crate::skills::SkillCatalogue::default(),
        passability,
        MountCatalogue::default(),
    );

    load_maps_lazy(&mut world, &data_dir).expect("lazy map load");
    assert!(!world.maps.is_empty(), "lazy load must register map shells");
    assert!(
        world
            .maps
            .values()
            .all(|m| !m.populated && m.npcs.is_empty()),
        "lazy maps must start unpopulated with 0 NPCs"
    );

    // First entry populates on demand; second call is idempotent.
    assert!(world.ensure_map_populated("杭州城"));
    let count = world.maps["杭州城"].npcs.len();
    assert!(count > 0, "杭州城 must have NPCs after lazy population");
    assert!(world.maps["杭州城"].populated);
    assert!(!world.ensure_map_populated("杭州城"));
    assert_eq!(world.maps["杭州城"].npcs.len(), count);
}

#[test]
fn idle_public_map_eviction_respects_the_timeout_and_private_maps() {
    let mut world = World::new(
        HashMap::new(),
        crate::skills::SkillCatalogue::default(),
        crate::passability::PassabilityMap::new(),
        MountCatalogue::default(),
    );
    let mut map = MapInstance::new("测试公图".into());
    map.npcs.push(NpcInstance {
        id: "npc-1".into(),
        spawn_id: "spawn-1".into(),
        owner_name: String::new(),
        entity_kind: EntityKind::Enemy,
        chr_file: "monster.chr".into(),
        direction: 0,
        state: EntityState::Stand,
        interaction: EntityInteraction::PassiveAttack,
        source_action: 0,
        anchor_x: 10,
        anchor_y: 10,
        has_anchor: true,
        home_x: 10,
        home_y: 10,
        provenance: NpcSpawnProvenance::default(),
        element: WuXing::from_u8(1),
        hp: 100,
        x: 10,
        y: 10,
        relive_timer: 0,
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
        pet_species: String::new(),
        transmog_skin: String::new(),
        template: Arc::new(NpcTemplate::default()),
    });
    world.maps.insert("测试公图".into(), map);

    // Private dungeon instance must never be evicted by public-map idle eviction.
    let mut dungeon = MapInstance::new("通天塔@tower:1".into());
    dungeon.npcs.push(world.maps["测试公图"].npcs[0].clone());
    world.maps.insert("通天塔@tower:1".into(), dungeon);

    let t0 = Instant::now();
    // First observation records empty_since; does not evict yet.
    assert_eq!(world.evict_idle_public_maps(t0), 0);
    assert!(world.maps["测试公图"].populated);

    // Before timeout: still populated.
    let t_before = t0 + std::time::Duration::from_secs(PUBLIC_MAP_IDLE_EVICT_SECS - 1);
    assert_eq!(world.evict_idle_public_maps(t_before), 0);
    assert!(world.maps["测试公图"].populated);

    // Past timeout: public map evicted, private dungeon untouched.
    let t_after = t0 + std::time::Duration::from_secs(PUBLIC_MAP_IDLE_EVICT_SECS + 1);
    assert_eq!(world.evict_idle_public_maps(t_after), 1);
    assert!(!world.maps["测试公图"].populated);
    assert!(world.maps["测试公图"].npcs.is_empty());
    assert!(world.maps["通天塔@tower:1"].populated);
    assert_eq!(world.maps["通天塔@tower:1"].npcs.len(), 1);
}
