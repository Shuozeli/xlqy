#![cfg(test)]

use super::*;

#[test]
fn goto_player_uses_the_process_list_and_preserves_source_rejection_order() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");

    let execute = |task_name: Option<&str>,
                   target: Option<crate::world::SourceOnlinePlayerSnapshot>,
                   target_map: Option<u8>| {
        let mut actor_map = crate::world::MapInstance::new("起点".into());
        // GotoPlayer has no actor-map PK gate.
        actor_map.pk_mode = 4;
        let mut maps = HashMap::from([("起点".into(), actor_map)]);
        if let Some(pk_mode) = target_map {
            let mut map = crate::world::MapInstance::new("杭州城".into());
            map.pk_mode = pk_mode;
            maps.insert("杭州城".into(), map);
        }
        let mut online = source_connections(1, Vec::new());
        online.player_list.players.extend(target);
        let mut actor = PlayerState {
            name: "传送者".into(),
            map: "起点".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            dead: true,
            on_sale: true,
            ..PlayerState::default()
        };
        actor.source_flags[crate::source_flags::PUNISH] = 3_600;
        if let Some(task_name) = task_name {
            actor.task_strings.insert("Name".into(), task_name.into());
        }
        let before = actor.clone();
        let mut host = PlayerTaskHost::with_runtime(
            &mut actor,
            None,
            None,
            None,
            None,
            Some(&portals),
            None,
            None,
            false,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        host.passability = Some(&passability);
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "GotoPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, actions)
    };

    let mut target = online_player(
        "被传送到的人",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        6_496,
        8_432,
    );
    // None of these target states is a GotoPlayer gate.
    target.dead = true;
    target.on_sale = true;
    target.punished = true;
    let (actor, before, mutated, effects, actions) =
        execute(Some("被传送到的人"), Some(target.clone()), Some(1));
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
    assert_eq!(actions, [TaskWorldAction::TaskTravelBarrier]);
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        ("杭州城", 6_496, 8_432, before.move_direction, false),
    );

    let (_, _, mutated, effects, actions) = execute(None, Some(target.clone()), Some(1));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) = execute(Some("被传送到的人"), None, Some(1));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let mut wrong_case = target.clone();
    wrong_case.name = "Target".into();
    let (_, _, mutated, effects, actions) = execute(Some("target"), Some(wrong_case), Some(1));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let mut mapless = target.clone();
    mapless.map = "未加载地图".into();
    let (_, _, mutated, effects, actions) = execute(Some("被传送到的人"), Some(mapless), None);
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) =
        execute(Some("被传送到的人"), Some(target), Some(2));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["对方所在的地图不能传送"]);
    assert!(actions.is_empty());
}
#[test]
fn goto_player_validates_the_target_anchor_with_the_moving_actors_mount() {
    use xlqy3_shared::models::ItemSlot;

    const LOW_ANCHOR: (u16, u16) = (5_216, 16);
    const SOURCE_BIRTH_POINTS: [(u16, u16); 4] = [
        (18_184, 5_944),
        (10_015, 11_534),
        (17_218, 11_741),
        (8_142, 7_777),
    ];
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(
        passability.collision_at("杭州城", LOW_ANCHOR.0, LOW_ANCHOR.1),
        crate::passability::CollisionClass::LowObstacle,
    );
    let map = crate::world::MapInstance::new("杭州城".into());
    let maps = HashMap::from([("杭州城".into(), map)]);
    let target = online_player(
        "坐骑目标",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        LOW_ANCHOR.0,
        LOW_ANCHOR.1,
    );
    let mut online = source_connections(0, Vec::new());
    online.player_list.players.push(target);

    let execute = |mounted: bool| {
        let mut actor = PlayerState {
            name: "移动者".into(),
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            move_direction: 3,
            task_strings: std::collections::HashMap::from([("Name".into(), "坐骑目标".into())])
                .into(),
            ..PlayerState::default()
        };
        if mounted {
            actor.inventory.equip[8] = Some(ItemSlot::default());
            actor.mount_id = 1;
            actor.mount_active = true;
        }
        let mut host = PlayerTaskHost::with_runtime(
            &mut actor,
            None,
            None,
            None,
            None,
            Some(&portals),
            None,
            None,
            false,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        host.passability = Some(&passability);
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "GotoPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        (host.player.clone(), std::mem::take(&mut host.effects))
    };

    let (foot, foot_effects) = execute(false);
    assert!(SOURCE_BIRTH_POINTS.contains(&(foot.x, foot.y)));
    assert_eq!(foot.return_map, "杭州城");
    assert_eq!((foot.return_x, foot.return_y), (foot.x, foot.y));
    assert_eq!(
        foot_effects.presentations,
        [TaskPresentationEvent::SystemMessage("地图位置非法".into())],
    );

    let (mounted, mounted_effects) = execute(true);
    assert_eq!((mounted.x, mounted.y), LOW_ANCHOR);
    assert!(mounted_effects.presentations.is_empty());
    assert_eq!(mounted.move_direction, 3);
}
#[test]
fn production_goto_player_item_prompts_consumes_effects_then_relocates() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let item_script = ir
        .script("task/物品/通灵传送符.txt")
        .expect("goto-player item script");
    let client_script = ir
        .script("talk/主角/通灵传送符.txt")
        .expect("goto-player client input");
    let server_script = ir
        .script("task/特殊道具/通灵传送符.txt")
        .expect("goto-player server task");
    assert!(item_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "UseItem"
            && instruction.arguments[0].integer() == Some(0)
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "InputValue"
            && instruction.arguments[0].string() == Some("输入玩家名称")
            && instruction.arguments[1].integer() == Some(16)
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 7
            && instruction.host_name == "TakeItem"
            && instruction.arguments[0].string() == Some("通灵传送符")
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 8
            && instruction.host_name == "AddEffect"
            && instruction.arguments[0].string() == Some(r"\Skill\效果\升级\001.txt")
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "GotoPlayer"
            && instruction.arguments[0].variable() == Some("Name")
    }));

    let mut actor_map = crate::world::MapInstance::new("起点".into());
    actor_map.pk_mode = 4;
    let mut target_map = crate::world::MapInstance::new("杭州城".into());
    target_map.pk_mode = 1;
    let maps = HashMap::from([("起点".into(), actor_map), ("杭州城".into(), target_map)]);
    let mut online = source_connections(1, Vec::new());
    online.player_list.players.push(online_player(
        "传送目标",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        6_496,
        8_432,
    ));
    let selected_item = items
        .new_slot("通灵传送符", 1)
        .expect("production goto-player item");

    let run = |input: &str| {
        let mut actor = PlayerState {
            name: "传送者".into(),
            map: "起点".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        actor.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item: selected_item.clone(),
            script_file: item_script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session = TaskDialogueSession::new_item_script(item_script, &actor, &intent)
            .expect("item VM");
        let runtime = || TaskRuntime {
            items: Some(&items),
            skills: Some(&skills),
            ir: Some(&ir),
            portals: Some(&portals),
            passability: Some(&passability),
            online_players: Some(&online),
            maps: Some(&maps),
            ..TaskRuntime::default()
        };
        let prompt = session
            .start_inner(&mut actor, runtime())
            .expect("goto-player input prompt");
        let (interaction_id, node_id) = match prompt.message {
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind: DialogueNodeKind::Input,
                text,
                input_max_bytes: 16,
                ..
            }) if text == "输入玩家名称" => (interaction_id, node_id),
            other => panic!("unexpected goto-player prompt: {other:#?}"),
        };
        assert!(!prompt.complete);
        assert_eq!(
            actor.inventory.bag[0].as_ref().map(|item| item.quantity),
            Some(1),
        );
        let advance = session
            .respond_inner(
                &interaction_id,
                &node_id,
                DialogueResponseKind::SubmitInput,
                "",
                input,
                &mut actor,
                runtime(),
            )
            .expect("goto-player server handoff");
        (actor, advance)
    };

    let (empty_actor, empty) = run("");
    assert!(empty.complete);
    assert!(!empty.mutated);
    assert_eq!(
        empty_actor.inventory.bag[0]
            .as_ref()
            .map(|item| item.quantity),
        Some(1),
    );
    assert!(empty.world_actions.is_empty());

    let (actor, advance) = run("传送目标");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert!(advance.effects.travel_changed);
    assert!(actor.inventory.bag[0].is_none());
    assert_eq!(
        actor.task_strings.get("Name").map(String::as_str),
        Some("传送目标"),
    );
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        ("杭州城", 6_496, 8_432, 6, false),
    );
    let [TaskPresentationEvent::ActorEffect(private)] =
        advance.effects.presentations.as_slice()
    else {
        panic!("expected old-location actor effect");
    };
    let [TaskWorldAction::ActorEffect(public), TaskWorldAction::TaskTravelBarrier] =
        advance.world_actions.as_slice()
    else {
        panic!("expected effect before the task travel barrier");
    };
    assert_eq!(private, public);
    assert_eq!(
        (
            private.skill_id.as_str(),
            private.map_id.as_str(),
            private.x,
            private.y,
            private.direction,
        ),
        ("效果/升级/001", "起点", 1_024, 1_056, 6),
    );
}
#[test]
fn dormant_paid_goto_player_server_script_rechecks_gold_npc_and_never_refunds() {
    use xlqy3_shared::models::EntityState;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let script = ir
        .script("task/活动/通灵传送.txt")
        .expect("dormant paid GotoPlayer server script");
    assert_eq!(script.runtime, "server");

    let execute = |gold: u64, near_npc: bool, target_present: bool| {
        let mut actor_map = crate::world::MapInstance::new("起点".into());
        if near_npc {
            actor_map
                .npcs
                .push(task_test_npc("茅山道士", 1_120, 1_104, EntityState::Stand));
        }
        let target_map = crate::world::MapInstance::new("杭州城".into());
        let maps = HashMap::from([("起点".into(), actor_map), ("杭州城".into(), target_map)]);
        let mut online = source_connections(0, Vec::new());
        if target_present {
            online.player_list.players.push(online_player(
                "付费目标",
                xlqy3_shared::models::Gender::Female,
                "",
                "杭州城",
                6_496,
                8_432,
            ));
        }
        let mut actor = PlayerState {
            name: "付费传送者".into(),
            map: "起点".into(),
            x: 1_024,
            y: 1_056,
            gold,
            task_strings: std::collections::HashMap::from([("Name".into(), "付费目标".into())])
                .into(),
            ..PlayerState::default()
        };
        let mut session =
            TaskDialogueSession::new(script, "fixture/paid-goto-player".into(), &actor)
                .expect("paid GotoPlayer VM");
        let advance = session
            .start_inner(
                &mut actor,
                TaskRuntime {
                    skills: Some(&skills),
                    ir: Some(&ir),
                    portals: Some(&portals),
                    passability: Some(&passability),
                    online_players: Some(&online),
                    maps: Some(&maps),
                    ..TaskRuntime::default()
                },
            )
            .expect("paid GotoPlayer script execution");
        (actor, advance)
    };

    let (poor, poor_advance) = execute(9_999, true, true);
    assert_eq!(poor.gold, 9_999);
    assert_eq!(poor.map, "起点");
    assert_eq!(
        poor_advance.effects.system_messages,
        ["您身上的金钱不足1万"],
    );
    assert!(poor_advance.world_actions.is_empty());

    let (far, far_advance) = execute(10_000, false, true);
    assert_eq!(far.gold, 10_000);
    assert_eq!(far.map, "起点");
    assert_eq!(
        far_advance.effects.system_messages,
        ["您没有在相应的NPC附近"],
    );
    assert!(far_advance.world_actions.is_empty());

    let (missing, missing_advance) = execute(10_000, true, false);
    assert_eq!(missing.gold, 0, "target failure happens after the charge");
    assert_eq!(missing.map, "起点");
    assert_eq!(
        missing_advance.effects.system_messages,
        ["你要传送的角色不在线"],
    );
    assert!(missing_advance.effects.gold_changed);
    assert!(matches!(
        missing_advance.world_actions.as_slice(),
        [TaskWorldAction::ActorEffect(effect)]
            if effect.skill_id == "效果/升级/001"
                && effect.map_id == "起点"
                && (effect.x, effect.y) == (1_024, 1_056)
    ));

    let (success, success_advance) = execute(10_000, true, true);
    assert_eq!(
        (success.gold, success.map.as_str(), success.x, success.y),
        (0, "杭州城", 6_496, 8_432),
    );
    assert!(success_advance.effects.gold_changed);
    assert!(success_advance.effects.travel_changed);
    assert!(matches!(
        success_advance.world_actions.as_slice(),
        [
            TaskWorldAction::ActorEffect(effect),
            TaskWorldAction::TaskTravelBarrier,
        ] if effect.skill_id == "效果/升级/001"
            && effect.map_id == "起点"
            && (effect.x, effect.y) == (1_024, 1_056)
    ));
}
#[test]
fn goto_npc_selects_the_first_unowned_source_map_row_without_state_or_pk_gates() {
    use xlqy3_shared::models::{EntityKind, EntityState};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut owned = task_test_npc("月老", 5_216, 16, EntityState::Stand);
    owned.owner_name = "其他玩家".into();
    owned.entity_kind = EntityKind::Summon;
    let source = task_test_npc("月老", 6_496, 8_432, EntityState::Dead);
    let later = task_test_npc("月老", 6_304, 8_496, EntityState::Stand);
    let mut map = crate::world::MapInstance::new("杭州城".into());
    map.pk_mode = 4;
    map.npcs = vec![owned, source, later];
    let maps = HashMap::from([("杭州城".into(), map)]);
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        move_direction: 6,
        task_strings: std::collections::HashMap::from([("Name".into(), "月老".into())]).into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::with_runtime(
        &mut player,
        None,
        None,
        None,
        None,
        Some(&portals),
        None,
        None,
        false,
        TaskItemProfile::default(),
        TaskTravelProfile::default(),
        None,
    );
    host.maps = Some(&maps);
    host.passability = Some(&passability);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GotoNpc",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );

    assert_eq!(
        (host.player.map.as_str(), host.player.x, host.player.y),
        ("杭州城", 6_496, 8_432),
    );
    assert_eq!(host.player.move_direction, 6);
    assert!(host.mutated);
    assert!(host.effects.travel_changed);
    assert!(host.effects.system_messages.is_empty());
}
#[test]
fn goto_npc_miss_ignores_an_owned_only_match_and_does_not_relocate() {
    use xlqy3_shared::models::{EntityKind, EntityState};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let mut owned = task_test_npc("月老", 6_496, 8_432, EntityState::Stand);
    owned.owner_name = "玩家".into();
    owned.entity_kind = EntityKind::Pet;
    let mut map = crate::world::MapInstance::new("杭州城".into());
    map.npcs.push(owned);
    let maps = HashMap::from([("杭州城".into(), map)]);
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        task_strings: std::collections::HashMap::from([("Name".into(), "月老".into())]).into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.maps = Some(&maps);
    host.passability = Some(&passability);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GotoNpc",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );

    assert_eq!((host.player.x, host.player.y), (1_000, 1_000));
    assert!(!host.mutated);
    assert!(!host.effects.travel_changed);
    assert_eq!(
        host.effects.presentations,
        [TaskPresentationEvent::SystemMessage(
            "你要寻找的NPC不存在".into(),
        )],
    );
}
#[test]
fn goto_npc_applies_mount_aware_collision_and_exact_hangzhou_fallback() {
    use xlqy3_shared::models::{EntityState, ItemSlot};

    const LOW_ANCHOR: (u16, u16) = (5_216, 16);
    const WALL_ANCHOR: (u16, u16) = (26_272, 176);
    const SOURCE_BIRTH_POINTS: [(u16, u16); 4] = [
        (18_184, 5_944),
        (10_015, 11_534),
        (17_218, 11_741),
        (8_142, 7_777),
    ];

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(
        passability.collision_at("杭州城", LOW_ANCHOR.0, LOW_ANCHOR.1),
        crate::passability::CollisionClass::LowObstacle,
    );
    assert_eq!(
        passability.collision_at("杭州城", WALL_ANCHOR.0, WALL_ANCHOR.1),
        crate::passability::CollisionClass::MapObstacle,
    );

    let execute = |anchor: (u16, u16), mounted: bool| {
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.npcs.push(task_test_npc(
            "测试NPC",
            anchor.0,
            anchor.1,
            EntityState::Stand,
        ));
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            move_direction: 3,
            task_strings: std::collections::HashMap::from([("Name".into(), "测试NPC".into())])
                .into(),
            ..PlayerState::default()
        };
        if mounted {
            player.inventory.equip[8] = Some(ItemSlot::default());
            player.mount_id = 1;
            player.mount_active = true;
        }
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::with_runtime(
            &mut player,
            None,
            None,
            None,
            None,
            Some(&portals),
            None,
            None,
            false,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        host.maps = Some(&maps);
        host.passability = Some(&passability);
        invoke_player_host(
            &mut host,
            &mut variables,
            "GotoNpc",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        (host.player.clone(), std::mem::take(&mut host.effects))
    };

    let (foot, foot_effects) = execute(LOW_ANCHOR, false);
    assert_eq!(foot.map, "杭州城");
    assert!(SOURCE_BIRTH_POINTS.contains(&(foot.x, foot.y)));
    assert_eq!((foot.return_x, foot.return_y), (foot.x, foot.y));
    assert_eq!(foot.return_map, "杭州城");
    assert_eq!(foot.move_direction, 3);
    assert_eq!(
        foot_effects.presentations,
        [TaskPresentationEvent::SystemMessage("地图位置非法".into(),)],
    );
    assert!(foot_effects.travel_changed);

    let (mounted_low, mounted_low_effects) = execute(LOW_ANCHOR, true);
    assert_eq!((mounted_low.x, mounted_low.y), LOW_ANCHOR);
    assert!(mounted_low_effects.presentations.is_empty());

    let (mounted_wall, mounted_wall_effects) = execute(WALL_ANCHOR, true);
    assert!(SOURCE_BIRTH_POINTS.contains(&(mounted_wall.x, mounted_wall.y)));
    assert_eq!(
        mounted_wall_effects.presentations,
        [TaskPresentationEvent::SystemMessage("地图位置非法".into(),)],
    );
}
#[test]
fn add_effect_stages_one_identical_private_and_map_actor_presentation() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        name: "施法者".into(),
        map: "杭州城".into(),
        x: 6_496,
        y: 8_432,
        move_direction: 6,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::with_runtime(
        &mut player,
        None,
        None,
        None,
        Some(&skills),
        None,
        None,
        None,
        false,
        TaskItemProfile::default(),
        TaskTravelProfile::default(),
        None,
    );

    invoke_player_host(
        &mut host,
        &mut variables,
        "AddEffect",
        vec![argument(
            "string",
            r"\Skill\效果\升级\001.txt",
            serde_json::json!(r"\Skill\效果\升级\001.txt"),
        )],
    );

    let [TaskPresentationEvent::ActorEffect(private)] = host.effects.presentations.as_slice()
    else {
        panic!("expected one private actor effect presentation");
    };
    let [TaskWorldAction::ActorEffect(public)] = host.world_actions.as_slice() else {
        panic!("expected one deferred map actor effect publication");
    };
    assert_eq!(private, public);
    assert_eq!(private.skill_id, "效果/升级/001");
    assert_eq!(private.actor_name, "施法者");
    assert_eq!(private.map_id, "杭州城");
    assert_eq!((private.x, private.y, private.direction), (6_496, 8_432, 6));
    assert!(private.cast_id.parse::<u64>().is_ok());
    assert!(matches!(
        private.message(),
        S2cMsg::SkillPresentation {
            kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
            ref cast_id,
            ref geometry_seed,
            ref actor_id,
            ref target_id,
            ref skill_id,
            level: 1,
            actor_x: 6_496,
            actor_y: 8_432,
            target_x: 6_496,
            target_y: 8_432,
            direction: 6,
            ref map_id,
            ..
        } if cast_id == &private.cast_id
            && geometry_seed == &private.cast_id
            && actor_id == &crate::world::player_entity_id("施法者")
            && target_id.is_empty()
            && skill_id == "效果/升级/001"
            && map_id == "杭州城"
    ));

    host.effects = TaskMutationEffects::default();
    host.world_actions.clear();
    for path in [r"\Skill\效果\天气\001.txt", r"\Skill\效果\不存在\001.txt"] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "AddEffect",
            vec![argument("string", path, serde_json::json!(path))],
        );
    }
    assert!(host.effects.presentations.is_empty());
    assert!(host.world_actions.is_empty());
}
#[test]
fn selected_map_presentation_hosts_stage_only_typed_canonical_events() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        name: "婚礼主持".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::with_skills(&mut player, &skills);

    invoke_player_host(
        &mut host,
        &mut variables,
        "AddEffectToMap",
        vec![argument(
            "string",
            r"\Skill\效果\结婚\005.txt",
            serde_json::json!(r"\Skill\效果\结婚\005.txt"),
        )],
    );
    for weather in ["001", "010"] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "SendCommandToMap",
            vec![
                argument("string", "天气效果", serde_json::json!("天气效果")),
                argument(
                    "string",
                    &format!(r"\Skill\效果\天气\{weather}.txt"),
                    serde_json::json!(format!(r"\Skill\效果\天气\{weather}.txt")),
                ),
            ],
        );
    }

    assert!(host.effects.presentations.is_empty());
    let [TaskWorldAction::MapPresentation(wedding), TaskWorldAction::MapPresentation(first), TaskWorldAction::MapPresentation(tenth)] =
        host.world_actions.as_slice()
    else {
        panic!("expected three ordered typed map presentations");
    };
    assert_eq!(
        (
            wedding.kind,
            wedding.definition_id.as_str(),
            wedding.map_id.as_str(),
        ),
        (
            xlqy3_shared::models::MapPresentationKind::SelfAttachedEffect,
            "效果/结婚/005",
            "杭州城",
        )
    );
    assert_eq!(
        (first.kind, first.definition_id.as_str()),
        (
            xlqy3_shared::models::MapPresentationKind::WeatherLayer,
            "效果/天气/001",
        )
    );
    assert_eq!(
        (tenth.kind, tenth.definition_id.as_str()),
        (
            xlqy3_shared::models::MapPresentationKind::WeatherLayer,
            "效果/天气/010",
        )
    );
    assert_ne!(wedding.event_id, first.event_id);
    assert_ne!(first.event_id, tenth.event_id);
    assert!(matches!(
        wedding.message(),
        S2cMsg::MapPresentation {
            kind: xlqy3_shared::models::MapPresentationKind::SelfAttachedEffect,
            ref definition_id,
            ref map_id,
            ..
        } if definition_id == "效果/结婚/005" && map_id == "杭州城"
    ));

    host.world_actions.clear();
    host.player.map.clear();
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddEffectToMap",
        vec![argument(
            "string",
            r"\Skill\效果\结婚\005.txt",
            serde_json::json!(r"\Skill\效果\结婚\005.txt"),
        )],
    );
    assert!(
        host.world_actions.is_empty(),
        "a source actor without a map produces no presentation"
    );
}
#[test]
fn selected_send_msg_to_map_calls_preserve_the_one_argument_silent_defect() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut player = PlayerState {
        name: "红宝石验证者".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut string_variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut calls = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.host_name != "SendMsgToMap" {
                continue;
            }
            let amount = 100 * (calls.len() + 1);
            let expected = format!("恭喜『%s』获得幸运红宝石经验奖励{amount}");
            assert_eq!(script.virtual_path, r"\Task\活动\删除\宝石奖励.txt");
            assert_eq!(
                instruction.source_line,
                21 + u32::try_from(calls.len()).expect("selected call count fits u32") * 5
            );
            assert_eq!(instruction.arguments.len(), 1);
            assert_eq!(instruction.arguments[0].string(), Some(expected.as_str()));
            assert_eq!(instruction.raw, format!("SendMsgToMap(\"{expected}\")"));

            let (map_query, message_format) =
                source_send_msg_to_map_parameters(&instruction.raw);
            assert_eq!(map_query, expected.as_bytes()[..19]);
            assert_eq!(message_format, b")");
            assert_eq!(
                host.invoke_maps(instruction, &mut variables, &mut string_variables)
                    .expect("selected malformed SendMsgToMap"),
                HostControl::Continue
            );
            assert!(!host.mutated);
            assert_eq!(host.effects, TaskMutationEffects::default());
            assert!(host.world_actions.is_empty());
            calls.push(amount);
        }
    }

    assert_eq!(
        calls,
        (1usize..=10).map(|value| value * 100).collect::<Vec<_>>()
    );
}
#[test]
fn selected_send_command_calls_preserve_the_exact_private_client_effects() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let expected = [
        (
            r"task\杭州城\删夺取蜂王浆.txt",
            r"\Task\杭州城\删夺取蜂王浆.txt",
            7,
            r#"SendCommand("删除任务","夺取蜂王浆") "#,
            "删除任务",
            "夺取蜂王浆",
            Some("夺取蜂王浆"),
        ),
        (
            r"task\杭州城\删寻找乐谱.txt",
            r"\Task\杭州城\删寻找乐谱.txt",
            7,
            r#"SendCommand("删除任务","寻找乐谱")"#,
            "删除任务",
            "寻找乐谱",
            Some("寻找乐谱"),
        ),
        (
            r"task\杭州城\删寻找虎骨.txt",
            r"\Task\杭州城\删寻找虎骨.txt",
            7,
            r#"SendCommand("删除任务","寻找虎骨")"#,
            "删除任务",
            "寻找虎骨",
            Some("寻找虎骨"),
        ),
        (
            r"task\杭州城\删少林叛僧.txt",
            r"\Task\杭州城\删少林叛僧.txt",
            7,
            r#"SendCommand("删除任务","【八仙】贪婪的叛僧") "#,
            "删除任务",
            "【八仙】贪婪的叛僧",
            None,
        ),
        (
            r"task\杭州城\删手足情深.txt",
            r"\Task\杭州城\删手足情深.txt",
            7,
            r#"SendCommand("删除任务","【八仙】手足情深") "#,
            "删除任务",
            "【八仙】手足情深",
            None,
        ),
        (
            r"task\杭州城\删断水流.txt",
            r"\Task\杭州城\删断水流.txt",
            7,
            r#"SendCommand("删除任务","【八仙】手足情深") "#,
            "删除任务",
            "【八仙】手足情深",
            None,
        ),
        (
            r"task\活动\删除\收取百问券.txt",
            r"\Task\活动\删除\收取百问券.txt",
            31,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\活动\删除\猜灯谜.txt",
            r"\Task\活动\删除\猜灯谜.txt",
            12,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\活动\收取开心券.txt",
            r"\Task\活动\收取开心券.txt",
            2,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\物品\开心卷.txt",
            r"\Task\物品\开心卷.txt",
            2,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\物品\百问卷.txt",
            r"\Task\物品\百问卷.txt",
            2,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
    ];
    let selected = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script
                .instructions
                .iter()
                .filter(|instruction| instruction.host_name == "SendCommand")
                .map(move |instruction| (script, instruction))
        })
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), expected.len());

    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut string_variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut event_ids = HashSet::new();
    for ((script, instruction), expected) in selected.into_iter().zip(expected) {
        let (script_id, virtual_path, line, raw, command, parameter, deletion) = expected;
        assert_eq!(script.id, script_id);
        assert_eq!(script.virtual_path, virtual_path);
        assert_eq!(instruction.source_line, line);
        assert_eq!(instruction.raw, raw);
        assert_eq!(
            instruction
                .arguments
                .iter()
                .map(|argument| argument.string().expect("selected string argument"))
                .collect::<Vec<_>>(),
            [command, parameter]
        );

        let (scanned_command, scanned_parameter) =
            source_send_command_parameters(&instruction.raw);
        assert_eq!(scanned_command, command.as_bytes());
        assert_eq!(
            scanned_parameter,
            parameter.as_bytes()[..parameter.len().min(19)]
        );
        if parameter.as_bytes().len() > 19 {
            assert_eq!(scanned_parameter.len(), 19);
            assert!(
                std::str::from_utf8(&scanned_parameter).is_err(),
                "legacy long parameter must end mid-character"
            );
        }

        assert_eq!(
            host.invoke_maps(instruction, &mut variables, &mut string_variables)
                .expect("selected SendCommand"),
            HostControl::Continue
        );
        assert!(!host.mutated);
        assert!(host.world_actions.is_empty());
        match deletion {
            Some(task_id) => {
                let [TaskPresentationEvent::VisibleTaskLogDeletion(event)] =
                    host.effects.presentations.as_slice()
                else {
                    panic!("expected one typed visible-task deletion");
                };
                assert_eq!(event.task_id, task_id);
                assert!(event.event_id.starts_with("task-log-delete/"));
                assert!(event_ids.insert(event.event_id.clone()));
                assert!(matches!(
                    event.message(),
                    S2cMsg::VisibleTaskLogDeleted {
                        ref event_id,
                        task_id: ref message_task_id,
                    } if event_id == &event.event_id && message_task_id == task_id
                ));
            }
            None => assert!(host.effects.presentations.is_empty()),
        }
        host.effects = TaskMutationEffects::default();
    }
    assert_eq!(event_ids.len(), 3);
}
#[test]
fn production_delete_task_scripts_preserve_short_long_and_wrong_name_behavior() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    for (script_name, checked_task, mutated_task, expected_deletion) in [
        (
            "删夺取蜂王浆",
            "夺取蜂王浆",
            "夺取蜂王浆",
            Some("夺取蜂王浆"),
        ),
        ("删寻找乐谱", "寻找乐谱", "寻找乐谱", Some("寻找乐谱")),
        ("删寻找虎骨", "寻找虎骨", "寻找虎骨", Some("寻找虎骨")),
        (
            "删少林叛僧",
            "【八仙】贪婪的叛僧",
            "【八仙】贪婪的叛僧",
            None,
        ),
        ("删手足情深", "【八仙】手足情深", "【八仙】手足情深", None),
        ("删断水流", "【八仙】断水流", "【八仙】手足情深", None),
    ] {
        let script = ir
            .script(&format!("task/杭州城/{script_name}.txt"))
            .unwrap_or_else(|| panic!("production script {script_name}"));
        let mut player = PlayerState::default();
        player.task_state.source_logs.insert(checked_task.into(), 2);
        if checked_task != mutated_task {
            player.task_state.source_logs.insert(mutated_task.into(), 5);
        }
        let mut session =
            TaskDialogueSession::new(script, format!("test/{script_name}"), &player)
                .expect("production delete-task VM");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect("production delete-task execution");

        assert!(advance.complete, "{script_name}");
        assert!(advance.mutated, "{script_name}");
        assert_eq!(
            player.task_state.source_logs.get(mutated_task),
            Some(&0),
            "{script_name}"
        );
        if checked_task != mutated_task {
            assert_eq!(
                player.task_state.source_logs.get(checked_task),
                Some(&2),
                "删断水流 must retain the separately checked task"
            );
        }
        match expected_deletion {
            Some(task_id) => assert!(matches!(
                advance.effects.presentations.as_slice(),
                [TaskPresentationEvent::VisibleTaskLogDeletion(event)]
                    if event.task_id == task_id
            )),
            None => assert!(
                advance.effects.presentations.is_empty(),
                "{script_name} truncated parameter must hide nothing"
            ),
        }
        assert!(advance.world_actions.is_empty(), "{script_name}");
    }
}
#[test]
fn production_lucky_ruby_reward_completes_without_inventing_a_map_message() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let script = ir
        .script("task/活动/删除/宝石奖励.txt")
        .expect("production lucky-ruby reward script");
    let mut player = PlayerState {
        name: "红宝石验证者".into(),
        level: 1,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(
        items
            .new_slot("幸运红宝石", 1)
            .expect("production lucky ruby"),
    );
    let mut session = TaskDialogueSession::new(script, "item/lucky-ruby".into(), &player)
        .expect("lucky-ruby VM");
    let advance = session
        .start_inner(
            &mut player,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("production lucky-ruby execution");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(player.inventory.bag[0].is_none());
    assert_eq!(player.task_vars.get("红宝石奖励"), Some(&1));
    assert!((100..=1_000).contains(&player.exp));
    assert_eq!(player.exp % 100, 0);
    assert!(
        advance.world_actions.is_empty(),
        "the selected one-argument Windows call never reaches a map"
    );
}
#[test]
fn production_weather_items_preserve_layer_order_and_consumption() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);

    for (item_name, expected_ids) in [
        ("桃舞飘香", &["效果/天气/001", "效果/天气/002"][..]),
        (
            "星光灿烂",
            &["效果/天气/003", "效果/天气/004", "效果/天气/005"][..],
        ),
        (
            "雪纷飞",
            &[
                "效果/天气/006",
                "效果/天气/007",
                "效果/天气/008",
                "效果/天气/009",
            ][..],
        ),
        ("荧光点点", &["效果/天气/010"][..]),
    ] {
        let script = ir
            .script(&format!("task/物品/{item_name}.txt"))
            .unwrap_or_else(|| panic!("production weather item script {item_name}"));
        let selected_item = items
            .new_slot(item_name, 1)
            .unwrap_or_else(|_| panic!("production weather item {item_name}"));
        let mut player = PlayerState {
            name: "天气道具验证者".into(),
            map: "杭州城".into(),
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session = TaskDialogueSession::new_item_script(script, &player, &intent)
            .expect("weather item VM");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    skills: Some(&skills),
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect("production weather item execution");

        assert!(advance.complete, "{item_name}");
        assert!(advance.mutated, "{item_name}");
        assert_eq!(session.item_was_consumed(), Some(true), "{item_name}");
        assert!(player.inventory.bag[0].is_none(), "{item_name}");
        assert_eq!(
            advance
                .world_actions
                .iter()
                .filter_map(|action| match action {
                    TaskWorldAction::MapPresentation(presentation) => {
                        Some(presentation.definition_id.as_str())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>(),
            expected_ids,
            "{item_name}",
        );
    }
}
#[test]
fn production_wedding_reaches_the_exact_actor_map_and_weather_suffix() {
    use xlqy3_shared::models::{Gender, MapPresentationKind};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let script = ir
        .script("task/结婚/结婚.txt")
        .expect("production wedding script");

    let mut actor_token = items.new_slot("同心锁", 1).expect("actor wedding token");
    actor_token.source_instance_id = 8_001;
    let mut teammate_token = items.new_slot("同心结", 1).expect("teammate wedding token");
    teammate_token.source_instance_id = 8_002;
    let mut actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        favor: 30_000,
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(actor_token);

    let mut teammate = online_player("青岚", Gender::Female, "玄川", "杭州城", 900, 700);
    teammate.favor = 30_000;
    teammate.teammate_query.carry_items = vec![crate::world::SourceCarryItemSnapshot {
        source_instance_id: teammate_token.source_instance_id,
        name: teammate_token.name.clone(),
        quantity: teammate_token.quantity,
        expires_at_day: teammate_token.expires_at_day,
        bound: teammate_token.bound,
        audit: crate::world::SourceItemAuditSnapshot::from_item(&teammate_token),
    }];
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/production-wedding".into(),
        leader: actor.name.clone(),
        members: vec![actor.name.clone(), "青岚".into()],
    });

    let mut session = TaskDialogueSession::new(script, "npc/production-wedding".into(), &actor)
        .expect("wedding VM");
    let advance = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                online_players: Some(&online),
                ..TaskRuntime::default()
            },
        )
        .expect("production wedding execution");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(actor.married);
    assert_eq!(actor.partner, "青岚");
    assert!(actor
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "君子"));
    assert!(!actor
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "同心锁"));
    assert_eq!(actor.task_state.source_logs.get("结婚戒指"), Some(&2));

    let actor_effect_ids = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::ActorEffect(effect) => Some(effect.skill_id.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actor_effect_ids,
        ["效果/任务/001", "效果/烟花/015", "效果/结婚/007"],
        "missing source fireworks 016 and 017 remain silent no-draw calls",
    );
    assert_eq!(
        advance
            .effects
            .presentations
            .iter()
            .filter_map(|presentation| match presentation {
                TaskPresentationEvent::ActorEffect(effect) => Some(effect.skill_id.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        actor_effect_ids,
        "the actor receives no separate private copy of map presentation events",
    );
    assert_eq!(
        advance
            .world_actions
            .iter()
            .filter_map(|action| match action {
                TaskWorldAction::MapPresentation(presentation) => {
                    Some((presentation.kind, presentation.definition_id.as_str()))
                }
                _ => None,
            })
            .collect::<Vec<_>>(),
        [
            (MapPresentationKind::SelfAttachedEffect, "效果/结婚/005"),
            (MapPresentationKind::WeatherLayer, "效果/天气/001"),
            (MapPresentationKind::WeatherLayer, "效果/天气/002"),
        ],
    );
}
