#![cfg(test)]

use super::*;

#[test]
fn source_candle_consumes_then_yields_ghost_dialogue_and_spawn() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let crafting = crate::crafting::CraftingCatalogue::load(&data, &items).expect("crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let passability = crate::passability::PassabilityMap::new();
    let script = ir
        .script(r"\Task\物品\凤烛.txt")
        .expect("source candle script");
    assert!(!ir.script_requires_character_catalogue(&script.virtual_path));
    assert!(ir.script_requires_character_catalogue("missing/item-script.txt"));
    assert!(ir
        .server_scripts
        .iter()
        .any(TaskDialogueSession::script_requires_character_catalogue));
    let mut actor = PlayerState {
        name: "点烛人".into(),
        map: "杭州城".into(),
        x: 10_528,
        y: 8_567,
        ..PlayerState::default()
    };
    actor.task_vars.insert("柳家大院".into(), 3);
    actor.task_state.source_logs.insert("柳家大院".into(), 1);
    actor.task_state.records.insert(
        "柳家大院".into(),
        xlqy3_shared::models::TaskLifecycleRecord {
            id: "柳家大院".into(),
            title: "柳家大院".into(),
            status: xlqy3_shared::models::TaskLifecycleStatus::Active,
            step: 1,
            cycle: 1,
            ..xlqy3_shared::models::TaskLifecycleRecord::default()
        },
    );
    actor.task_state.objectives.insert(
        "柳家大院/鬼魂".into(),
        xlqy3_shared::models::TaskObjectiveRecord {
            id: "柳家大院/鬼魂".into(),
            task_id: "柳家大院".into(),
            cycle: 1,
            step: 1,
            kind: xlqy3_shared::models::TaskObjectiveKind::Kill,
            target: "鬼魂".into(),
            required: 1,
            ..xlqy3_shared::models::TaskObjectiveRecord::default()
        },
    );
    actor.task_state.source_kill_counts.insert("鬼魂".into(), 0);
    actor.inventory.bag[11] = Some(items.new_slot("凤烛", 1).expect("source candle"));
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 11,
        selected_item: actor.inventory.bag[11].clone().unwrap(),
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut maps = HashMap::new();
    maps.insert(
        "杭州城".into(),
        crate::world::MapInstance::new("杭州城".into()),
    );
    let mut session =
        TaskDialogueSession::new_item_script(script, &actor, &intent).expect("candle VM");
    let mut drops = crate::loot::SourceDropCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let advance = session
        .start_with_authoritative_world_runtime(
            &mut actor,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &source_connections(1, vec![]),
            &maps,
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("source candle activation");

    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode { ref text, .. })
            if text == "点燃柳叔交给自己的蜡烛，只觉得突然一阵阴风吹起。不由得打了一个寒颤"
    ));
    assert!(advance.mutated);
    assert_eq!(session.item_was_consumed(), Some(true));
    assert!(actor.inventory.bag[11].is_none());
    assert!(advance.world_actions.iter().any(|action| matches!(
        action,
        TaskWorldAction::Spawn(intent)
            if intent.npc_name == "鬼魂"
                && matches!(
                    intent.location,
                    crate::death_scripts::SourceSpawnLocation::FixedMap {
                        ref map_id,
                        x: 10_840,
                        y: 8_383,
                    } if map_id == "杭州城"
                )
    )));
}
#[test]
fn recall_team_member_uses_source_leader_region_and_roster_order() {
    fn execute(
        actor_pk: u8,
        party: Option<crate::party::SourcePartySnapshot>,
    ) -> (
        PlayerState,
        PlayerState,
        bool,
        TaskMutationEffects,
        Vec<TaskWorldAction>,
    ) {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let portals =
            crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
        let mut actor_map = crate::world::MapInstance::new("杭州城".into());
        actor_map.pk_mode = actor_pk;
        let mut blocked_member_map = crate::world::MapInstance::new("仙霞岭".into());
        blocked_member_map.pk_mode = 2;
        let maps = HashMap::from([
            ("杭州城".into(), actor_map),
            ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
            ("仙霞岭".into(), blocked_member_map),
            (
                "江陵府".into(),
                crate::world::MapInstance::new("江陵府".into()),
            ),
        ]);
        let mut first = online_player(
            "同区甲",
            xlqy3_shared::models::Gender::Female,
            "",
            "太湖",
            2_048,
            2_080,
        );
        first.on_sale = true;
        first.punished = true;
        let second = online_player(
            "同区乙",
            xlqy3_shared::models::Gender::Male,
            "",
            "仙霞岭",
            3_072,
            3_104,
        );
        let cross_region = online_player(
            "跨区成员",
            xlqy3_shared::models::Gender::Female,
            "",
            "江陵府",
            4_096,
            4_128,
        );
        // Deliberately differ from roster order: the source host traverses
        // `m_Member`, not the global online-player list.
        let mut online = source_connections(4, vec![second, cross_region, first]);
        online.parties = party.into_iter().collect();

        let mut actor = PlayerState {
            name: "队长".into(),
            map: "杭州城".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        let before = actor.clone();
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.portals = Some(&portals);
        host.online_players = Some(&online);
        host.source_script_name = Some(r"\Task\物品\组队召唤符.txt".into());
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "RecallTeamMember",
            Vec::new(),
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let world_actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, world_actions)
    }

    let (_, _, mutated, effects, actions) = execute(0, None);
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你没有组队"]);
    assert!(actions.is_empty());

    let roster = vec![
        "队长".into(),
        "同区甲".into(),
        "离线成员".into(),
        "跨区成员".into(),
        "同区乙".into(),
    ];
    let (_, _, mutated, effects, actions) = execute(
        0,
        Some(crate::party::SourcePartySnapshot {
            id: "party/source-team".into(),
            leader: "其他队长".into(),
            members: roster.clone(),
        }),
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你不是队长"]);
    assert!(actions.is_empty());

    let leader_party = crate::party::SourcePartySnapshot {
        id: "party/source-team".into(),
        leader: "队长".into(),
        members: roster,
    };
    let (_, _, mutated, effects, actions) = execute(2, Some(leader_party.clone()));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (actor, before, mutated, effects, actions) = execute(0, Some(leader_party));
    assert_eq!(
        serde_json::to_value(&actor).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "team recall mutates only eligible member owners",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert_eq!(
        actions,
        [
            TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
                target_name: "同区甲".into(),
                destination_map: "杭州城".into(),
                destination_x: 1_024,
                destination_y: 1_056,
                interaction_id: r"\Task\物品\组队召唤符.txt".into(),
                unavailable_message: String::new(),
                policy: TaskRemoteRecallPolicy::TeamMember {
                    party_id: "party/source-team".into(),
                },
            }),
            TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
                target_name: "同区乙".into(),
                destination_map: "杭州城".into(),
                destination_x: 1_024,
                destination_y: 1_056,
                interaction_id: r"\Task\物品\组队召唤符.txt".into(),
                unavailable_message: String::new(),
                policy: TaskRemoteRecallPolicy::TeamMember {
                    party_id: "party/source-team".into(),
                },
            }),
        ],
        "offline, self, and cross-region roster entries are silent skips; \
         member PK, vending, and punishment do not filter",
    );
}
#[test]
fn selected_team_recall_item_consumes_and_stages_the_source_roster() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let script = ir
        .script("task/物品/组队召唤符.txt")
        .expect("team-recall item script");
    assert_eq!(script.virtual_path, r"\Task\物品\组队召唤符.txt");
    assert!(script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "AddEffect"
            && instruction.arguments[0].string() == Some(r"\Skill\效果\升级\001.txt")
    }));
    assert!(script.instructions.iter().any(|instruction| {
        instruction.source_line == 3
            && instruction.host_name == "RecallTeamMember"
            && instruction.arguments.is_empty()
    }));
    let calls = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "RecallTeamMember")
                    .then_some((
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.trim(),
                    ))
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [(r"\Task\物品\组队召唤符.txt", 3, "RecallTeamMember()")],
    );

    let definition = items.definition("组队召唤符").expect("team-recall item");
    assert_eq!(
        (
            definition.behavior.script_file.as_deref(),
            definition.behavior.client_use_mode,
            definition.behavior.duration_seconds,
        ),
        (Some(r"\task\物品\组队召唤符.txt"), Some(1), 1),
    );

    let maps = HashMap::from([
        (
            "杭州城".into(),
            crate::world::MapInstance::new("杭州城".into()),
        ),
        ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
    ]);
    let mut online = source_connections(
        2,
        vec![online_player(
            "队员",
            xlqy3_shared::models::Gender::Female,
            "",
            "太湖",
            2_048,
            2_080,
        )],
    );
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/production-team".into(),
        leader: "队长".into(),
        members: vec!["队长".into(), "队员".into()],
    });

    let selected_item = items
        .new_slot("组队召唤符", 2)
        .expect("production team-recall item");
    let mut actor = PlayerState {
        name: "队长".into(),
        map: "杭州城".into(),
        x: 1_024,
        y: 1_056,
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item,
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(script, &actor, &intent).expect("item VM");
    let advance = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                ir: Some(&ir),
                online_players: Some(&online),
                maps: Some(&maps),
                portals: Some(&portals),
                skills: Some(&skills),
                ..TaskRuntime::default()
            },
        )
        .expect("source team-recall item");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert_eq!(session.item_was_consumed(), Some(true));
    assert_eq!(
        actor.inventory.bag[0]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("组队召唤符", 1)),
    );
    assert_eq!(advance.world_actions.len(), 2);
    assert_actor_effect(&advance.world_actions[0], "效果/升级/001");
    assert_eq!(
        advance.world_actions[1],
        TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "队员".into(),
            destination_map: "杭州城".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: "组队召唤符".into(),
            unavailable_message: String::new(),
            policy: TaskRemoteRecallPolicy::TeamMember {
                party_id: "party/production-team".into(),
            },
        }),
    );
}
#[test]
fn selected_actor_only_shared_teleport_surface_and_item_consumption_are_exact() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable
                && matches!(instruction.host_name.as_str(), "BothFly" | "RandomTransmit")
            {
                assert_eq!(instruction.op, "host_call");
                assert!(instruction.arguments.is_empty());
                calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.host_name.as_str(),
                    instruction.raw.trim(),
                ));
            }
        }
    }
    assert_eq!(
        calls,
        [
            (
                r"\Task\杭州城\一线牵.txt",
                18,
                "RandomTransmit",
                "RandomTransmit()",
            ),
            (
                r"\Task\活动\庞龙活动1.txt",
                9,
                "RandomTransmit",
                "RandomTransmit()",
            ),
            (r"\Task\物品\仙侣定情戒.txt", 3, "BothFly", "BothFly()"),
            (r"\Task\物品\比翼双飞卷轴.txt", 3, "BothFly", "BothFly()"),
            (r"\Task\物品\比翼双飞符.txt", 3, "BothFly", "BothFly()"),
            (r"\Task\物品\连理相依符.txt", 3, "BothFly", "BothFly()"),
        ],
    );

    let maps = HashMap::from([
        ("起点".into(), crate::world::MapInstance::new("起点".into())),
        ("远方".into(), crate::world::MapInstance::new("远方".into())),
    ]);
    let online = source_connections(
        2,
        vec![
            online_player("云峥", Gender::Male, "青岚", "起点", 1_000, 2_000),
            online_player("青岚", Gender::Female, "云峥", "远方", 7_104, 8_208),
        ],
    );
    for (item_name, consumed) in [
        ("仙侣定情戒", false),
        ("比翼双飞卷轴", false),
        ("比翼双飞符", true),
        ("连理相依符", true),
    ] {
        let script = ir
            .script(&format!("task/物品/{item_name}.txt"))
            .unwrap_or_else(|| panic!("source item script {item_name}"));
        let selected_item = items
            .new_slot(item_name, 1)
            .unwrap_or_else(|_| panic!("source item {item_name}"));
        let mut player = PlayerState {
            name: "云峥".into(),
            gender: Gender::Male,
            partner: "青岚".into(),
            map: "起点".into(),
            x: 1_000,
            y: 2_000,
            move_direction: 5,
            move_running: true,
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
            .expect("partner item session");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    online_players: Some(&online),
                    maps: Some(&maps),
                    skills: Some(&skills),
                    ..TaskRuntime::default()
                },
            )
            .expect("source partner teleport item");
        assert!(advance.complete);
        assert!(advance.effects.travel_changed);
        assert_eq!(session.item_was_consumed(), Some(consumed), "{item_name}");
        assert_eq!(player.inventory.bag[0].is_none(), consumed, "{item_name}");
        assert_eq!(
            (
                player.map.as_str(),
                player.x,
                player.y,
                player.move_direction,
                player.move_running,
            ),
            ("远方", 7_104, 8_208, 5, false),
            "{item_name}",
        );
    }
}
#[test]
fn script_promoted_artifact_keeps_the_scripted_quality_and_bits() {
    // Arrange: 提升神器 scripts call SetItemClass(4) on the craft item.
    // The 满buff policy is gone (decision 22): the source values stand.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let item = items
        .new_task_reward_slot("启缘钻戒", 3, 1, 1 << 20, true, 0)
        .expect("source ring");
    let mut player = PlayerState::default();
    player.inventory.craft[0] = Some(item);
    let (mut variables, mut strings) = (HashMap::new(), HashMap::new());
    let mut host = PlayerTaskHost::with_runtime(
        &mut player,
        None,
        None,
        Some(&items),
        None,
        None,
        None,
        None,
        false,
        TaskItemProfile::default(),
        TaskTravelProfile::default(),
        None,
    );

    // Act
    for (name, value) in [("SetItemClass", 4), ("SetItemQuality", 1)] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("integer", "", serde_json::json!(value))],
        );
    }
    drop(host);

    // Assert
    let item = player.inventory.craft[0].as_ref().unwrap();
    assert_eq!((item.item_class, item.quality), (4, 1));
    assert_eq!(item.appearance_flags, 1 << 20);
}
#[test]
fn source_combination_item_hosts_use_the_first_occupied_source_slot() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut item = items.new_slot("古铜甲", 1).expect("source equipment");
    item.enchant = 5;
    let mut player = PlayerState::default();
    player.inventory.craft[7] = Some(item);
    let mut variables = HashMap::new();
    let mut strings = HashMap::new();
    let mut host = PlayerTaskHost::with_runtime(
        &mut player,
        None,
        None,
        Some(&items),
        None,
        None,
        None,
        None,
        false,
        TaskItemProfile::default(),
        TaskTravelProfile::default(),
        None,
    );

    for (name, value) in [
        ("SetItemClass", 3),
        ("SetItemQuality", 4),
        ("SetItemMaster", 1),
        ("AddItemAppe", 16),
        ("SetItemWuXing", 1),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("integer", "", serde_json::json!(value))],
        );
    }
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "SetItemName",
        vec![argument(
            "string",
            "泣鬼封魔刀",
            serde_json::json!("泣鬼封魔刀"),
        )],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "TurnItemWuXing",
        Vec::new(),
    );
    for (name, target) in [
        ("GetCombItemNum", "count"),
        ("GetCombItemKind", "kind"),
        ("GetItemClass", "class"),
        ("GetItemQuality", "quality"),
        ("GetItemMaster", "master"),
        ("GetItemStar", "star"),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetItemAppe",
        vec![
            argument("variable", "appearance", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(16)),
        ],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetItemName",
        vec![argument("variable", "item_name", serde_json::Value::Null)],
    );

    let item = source_comb_item(host.player).expect("combination item");
    assert_eq!(strings["item_name"], "泣鬼封魔刀");
    assert_eq!(variables["count"], 1);
    assert_eq!(variables["kind"], 6);
    assert_eq!(variables["class"], 3);
    assert_eq!(variables["quality"], 4);
    assert_eq!(variables["master"], 1);
    assert_eq!(variables["star"], 5);
    assert_eq!(variables["appearance"], 1);
    assert_ne!(item.appearance_flags & 16, 0);
    assert_eq!(item.wear_max, 319);
    assert_eq!(
        item.wu_xing,
        xlqy3_shared::wu_xing::WuXing::Fire,
        "source TurnWuXing maps 金 to 火"
    );
    assert!(host.mutated);
    assert!(host.effects.inventory_changed);

    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "SetItemName",
        vec![argument("string", "止血散", serde_json::json!("止血散"))],
    );
    let item = source_comb_item(host.player).expect("renamed combination item");
    assert_eq!(item.kind, 11);
    assert_eq!((item.item_class, item.quality), (0, 0));
    assert_eq!(item.appearance_flags, 0);
    assert_eq!(item.wu_xing, xlqy3_shared::wu_xing::WuXing::None);
    assert_eq!(item.wear_max, 0);
}
#[test]
fn empty_source_combination_queries_preserve_the_windows_defaults() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::from([("kind".into(), 77), ("master".into(), 88)]);
    let mut strings = HashMap::from([("name".into(), "旧值".into())]);
    let mut host = PlayerTaskHost::new(&mut player);
    for (name, target) in [
        ("GetCombItemKind", "kind"),
        ("GetItemMaster", "master"),
        ("GetItemClass", "class"),
        ("GetItemQuality", "quality"),
        ("GetItemStar", "star"),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetItemName",
        vec![argument("variable", "name", serde_json::Value::Null)],
    );

    assert_eq!(variables["kind"], 77);
    assert_eq!(variables["master"], 88);
    assert_eq!(variables["class"], 0);
    assert_eq!(variables["quality"], 0);
    assert_eq!(variables["star"], 0);
    assert_eq!(strings["name"], "");
    assert!(!host.mutated);
}
#[test]
fn source_npc_queries_use_world_ranges_state_map_order_and_scanner() {
    use xlqy3_shared::models::EntityState;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(portals.resolve_source_map_name("杭州城"), Some("杭州城"));
    assert_eq!(portals.resolve_source_map_name(""), None);

    let mut hangzhou = crate::world::MapInstance::new("杭州城".into());
    hangzhou
        .npcs
        .push(task_test_npc("近处", 1_255, 1_127, EntityState::Stand));
    hangzhou
        .npcs
        .push(task_test_npc("横边界", 1_256, 1_000, EntityState::Stand));
    hangzhou
        .npcs
        .push(task_test_npc("纵边界", 1_000, 1_128, EntityState::Stand));
    hangzhou
        .npcs
        .push(task_test_npc("死者", 1_001, 1_001, EntityState::Dead));
    let mut taihu = crate::world::MapInstance::new("太湖".into());
    taihu
        .npcs
        .push(task_test_npc("火融兽", 8_000, 8_000, EntityState::Dead));
    let maps = HashMap::from([("杭州城".into(), hangzhou), ("太湖".into(), taihu)]);

    let mut player = PlayerState {
        name: "青岚".into(),
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    let mut variables = HashMap::from([("cy".into(), 9)]);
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

    for (name, target, expected) in [
        ("近处", "near", 1),
        ("横边界", "x_boundary", 0),
        ("纵边界", "y_boundary", 0),
        ("死者", "dead_near", 0),
        ("近處", "case_sensitive", 0),
    ] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "GetNpcNum",
            vec![
                argument("string", name, serde_json::json!(name)),
                argument("variable", target, serde_json::Value::Null),
            ],
        );
        assert_eq!(variables[target], expected, "near query for {name}");
    }

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpc",
        vec![
            argument("string", "死者", serde_json::json!("死者")),
            argument("variable", "dead_on_map", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetMapNpc",
        vec![
            argument("string", "太湖", serde_json::json!("太湖")),
            argument("string", "火融兽", serde_json::json!("火融兽")),
            argument("variable", "remote_dead", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetMapNpc",
        vec![
            argument("string", "杭州城", serde_json::json!("杭州城")),
            argument("string", "近处", serde_json::json!("近处")),
            argument("variable", "exact_map", serde_json::Value::Null),
        ],
    );
    assert_eq!(variables["dead_on_map"], 1);
    assert_eq!(variables["remote_dead"], 1);
    assert_eq!(variables["exact_map"], 1);

    // The staged overlay retains source-immediate observations even though
    // public entity changes wait for the owning character commit.
    invoke_player_host(
        &mut host,
        &mut variables,
        "DeleteNpc",
        vec![argument("string", "近处", serde_json::json!("近处"))],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpcNum",
        vec![
            argument("string", "近处", serde_json::json!("近处")),
            argument("variable", "after_delete", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddPosNpc",
        vec![
            argument("string", "近处", serde_json::json!("近处")),
            argument("integer", "1001", serde_json::json!(1001)),
            argument("integer", "1001", serde_json::json!(1001)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpcNum",
        vec![
            argument("string", "近处", serde_json::json!("近处")),
            argument("variable", "after_spawn", serde_json::Value::Null),
        ],
    );
    assert_eq!(variables["after_delete"], 0);
    assert_eq!(variables["after_spawn"], 1);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpcNum",
        vec![
            argument("raw", "月老", serde_json::Value::Null),
            argument("variable", "cy", serde_json::Value::Null),
        ],
    );
    assert_eq!(variables["cy"], 9, "cursor exhaustion leaves $cy untouched");
    assert_eq!(variables[""], 0, "source writes the empty variable name");
    assert!(!host.mutated);
}
#[test]
fn check_npc_pos_uses_first_exact_display_name_and_strict_client_rectangle() {
    use xlqy3_shared::models::EntityState;

    let execute = |npcs: Vec<xlqy3_shared::models::NpcInstance>| {
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.npcs = npcs;
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            ..PlayerState::default()
        };
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut player);
        host.maps = Some(&maps);
        invoke_player_host(
            &mut host,
            &mut variables,
            "CheckNpcPos",
            vec![
                argument("string", "钟步庭", serde_json::json!("钟步庭")),
                argument("variable", "near", serde_json::Value::Null),
            ],
        );
        (
            variables["near"],
            host.mutated,
            std::mem::take(&mut host.effects),
            std::mem::take(&mut host.world_actions),
        )
    };

    let (value, mutated, effects, actions) = execute(vec![
        task_test_npc("钟步庭", 1_800, 1_000, EntityState::Stand),
        task_test_npc("钟步庭", 1_001, 1_001, EntityState::Stand),
    ]);
    assert_eq!(
        value, 0,
        "the x=800 first match fails and later duplicates are not searched",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert!(actions.is_empty());

    let (value, mutated, effects, actions) = execute(vec![task_test_npc(
        "钟步庭",
        1_799,
        1_599,
        EntityState::Dead,
    )]);
    assert_eq!(
        value, 1,
        "the client query ignores death state inside the strict rectangle",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert!(actions.is_empty());

    let (value, _, _, _) = execute(vec![task_test_npc(
        "钟步庭",
        1_799,
        1_600,
        EntityState::Stand,
    )]);
    assert_eq!(value, 0, "the y=600 edge is outside the source rectangle");

    let (value, _, _, _) = execute(vec![task_test_npc(
        "钟步修",
        1_001,
        1_001,
        EntityState::Stand,
    )]);
    assert_eq!(value, 0, "display-name comparison is exact");
}
#[test]
fn selected_check_npc_pos_query_drives_the_real_zhong_buting_script_gate() {
    use xlqy3_shared::models::EntityState;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let script = ir
        .script("talk/杭州城/钟步庭.txt")
        .expect("selected Zhong Buting script");
    let execute = |x: u16, y: u16, state: EntityState| {
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.npcs.push(task_test_npc("钟步庭", x, y, state));
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            ..PlayerState::default()
        };
        let checkpoint = serde_json::to_value(&player).unwrap();
        let mut session = TaskDialogueSession::new(script, "钟步庭".into(), &player)
            .expect("selected CheckNpcPos dialogue");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    ir: Some(&ir),
                    maps: Some(&maps),
                    ..TaskRuntime::default()
                },
            )
            .expect("execute selected CheckNpcPos gate");
        assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);
        assert!(!advance.mutated);
        assert_eq!(advance.effects, TaskMutationEffects::default());
        assert!(advance.world_actions.is_empty());
        advance
    };

    let far = execute(1_800, 1_000, EntityState::Stand);
    assert!(far.complete);
    assert!(matches!(
        far.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::End,
            ..
        })
    ));

    let near_dead = execute(1_799, 1_599, EntityState::Dead);
    assert!(!near_dead.complete);
    assert!(matches!(
        near_dead.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ref speaker,
            ref text,
            ..
        }) if speaker == "钟步庭" && text.starts_with("我是钟步庭")
    ));
}
#[test]
fn selected_check_npc_pos_surface_pins_client_source_and_four_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let client_functions =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Function.cpp"))
            .expect("selected Windows client task-host implementation");
    let start = client_functions
        .find("BOOL GmFuncCheckNpcPos()")
        .expect("source CheckNpcPos client host");
    let end = client_functions[start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| start + offset)
        .expect("source CheckNpcPos client host boundary");
    let body = &client_functions[start..end];
    let ordered = [
        "GpScript->GetParamStr(Name, 39);",
        "GpScript->GetParamVar(Var);",
        "GpMap->m_NpcList.FindDispName(Name)",
        "abs(Npc->m_X - GpSpc->m_X) < 800",
        "abs(Npc->m_Y - GpSpc->m_Y) < 600",
        "GpScript->m_VarList.SetInteger(Var, 1);",
        "return TRUE;",
        "GpScript->m_VarList.SetInteger(Var, 0);",
    ]
    .map(|needle| body.find(needle).expect("source CheckNpcPos step"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "CheckNpcPos order diverged from the selected Windows client",
    );

    let object_lists =
        std::fs::read_to_string(repository.join("originalxlqy2/blade2/src/KmObjList.cpp"))
            .expect("selected Windows object-list implementation");
    let find_start = object_lists
        .find("KmObj* KmObjList::FindDispName(char* Name)")
        .expect("source display-name lookup");
    let find_end = object_lists[find_start..]
        .find("//*****************************************************************************")
        .map(|offset| find_start + offset)
        .expect("source display-name lookup boundary");
    let find_body = &object_lists[find_start..find_end];
    let find_order = [
        "KmObj* Obj = (KmObj*)GetHead();",
        "while (Obj)",
        "strcmp(Obj->m_DispName, Name) == 0",
        "break;",
        "Obj = (KmObj*)Obj->GetNext();",
        "return Obj;",
    ]
    .map(|needle| {
        find_body
            .find(needle)
            .expect("source first display-name lookup step")
    });
    assert!(
        find_order.windows(2).all(|pair| pair[0] < pair[1]),
        "FindDispName no longer returns the first source-list match",
    );

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = ir
        .client_scripts
        .iter()
        .chain(&ir.server_scripts)
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "CheckNpcPos")
                    .then(|| {
                        (
                            script.virtual_path.as_str(),
                            instruction.source_line,
                            instruction.raw.trim(),
                            instruction.arguments[0].string(),
                            instruction.arguments[1].variable(),
                        )
                    })
            })
        })
        .collect::<Vec<_>>();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            (
                r"\Talk\杭州城\工作二.txt",
                3,
                r#"CheckNpcPos("钟步庭",$aa)"#,
                Some("钟步庭"),
                Some("aa"),
            ),
            (
                r"\Talk\杭州城\钟步庭.txt",
                3,
                r#"CheckNpcPos("钟步庭",$aa)"#,
                Some("钟步庭"),
                Some("aa"),
            ),
            (
                r"\Talk\江陵府\工作二.txt",
                3,
                r#"CheckNpcPos("钟步修",$aa)"#,
                Some("钟步修"),
                Some("aa"),
            ),
            (
                r"\Talk\江陵府\钟步修.txt",
                3,
                r#"CheckNpcPos("钟步修",$aa)"#,
                Some("钟步修"),
                Some("aa"),
            ),
        ],
    );
}
#[test]
fn task_dialogue_adapter_fields_retain_selected_capped_cp936_results() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");

    let panglong_script = ir
        .script("talk/杭州城/庞龙.txt")
        .expect("selected 庞龙 client script");
    assert_eq!(
        panglong_script.source.sha256,
        "a0c323ef6ea6cfb7722b74eaa4a1aa14f2f075683a649c8c0774dc1a3b31b6ac"
    );
    assert!(panglong_script.source.path.contains("talk2.big::"));
    let panglong = panglong_script
        .instructions
        .iter()
        .find(|instruction| instruction.op == "dialogue" && instruction.source_line == 10)
        .expect("selected patched 庞龙 Talk");
    assert_eq!(
        panglong.text,
        panglong.arguments[2]
            .string()
            .expect("lossless generic 庞龙 text argument"),
        "the selected patch replaces the oversized base dialogue"
    );
    assert_eq!(encoding_rs::GBK.encode(&panglong.text).0.len(), 262);

    let libaozheng = ir
        .script("talk/武夷山秘道/李保正.txt")
        .expect("selected 李保正 client script")
        .instructions
        .iter()
        .find(|instruction| instruction.op == "dialogue" && instruction.source_line == 123)
        .expect("selected 李保正 cursor-drift Talk");
    assert_eq!(
        libaozheng.speaker,
        "我们的兄弟在这里浴血奋战,他们的家人都很担心，希望"
    );
    assert_eq!(libaozheng.text, ")");
}
#[test]
fn task_screen_fade_suspends_client_vm_until_capability_and_exact_deadline() {
    let script = fade_fixture("client", "FadeOut", true);
    let mut player = PlayerState::default();
    let checkpoint = serde_json::to_value(&player).unwrap();
    let mut session = TaskDialogueSession::new(&script, "fade/test".into(), &player).unwrap();

    let before = Instant::now();
    let suspended = session.start(&mut player).expect("start full FadeOut");
    let after = Instant::now();
    let (interaction_id, fade_id, deadline) = {
        let pending = session
            .pending_screen_fade
            .as_ref()
            .expect("pending screen-fade capability");
        assert_eq!(pending.from_level, 32);
        assert_eq!(pending.target_level, 0);
        assert!(!pending.acknowledged);
        (
            pending.interaction_id.clone(),
            pending.fade_id.clone(),
            pending.deadline,
        )
    };
    assert!(deadline >= before + Duration::from_millis(1_240));
    assert!(deadline <= after + Duration::from_millis(1_240));
    assert!(matches!(
        suspended.message,
        Some(S2cMsg::ScreenFade {
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
            ..
        })
    ));
    assert!(suspended.presentation_messages.is_empty());
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);

    let wrong = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            "forged-fade",
            &mut player,
            TaskRuntime::default(),
            deadline,
        )
        .expect_err("forged capability must be rejected");
    assert!(wrong
        .to_string()
        .contains("screen-fade completion capability mismatch"));

    let early = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            deadline - Duration::from_millis(1),
        )
        .expect("record early matching completion");
    assert!(matches!(early, ScreenFadeCompletion::Waiting));
    assert_eq!(session.screen_fade_deadline(), Some(deadline));

    let duplicate_early = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            deadline - Duration::from_millis(1),
        )
        .expect("repeat early completion is idempotent");
    assert!(matches!(duplicate_early, ScreenFadeCompletion::Waiting));

    let continued = session
        .resume_screen_fade_inner(&mut player, TaskRuntime::default(), deadline)
        .expect("resume at exact source continuation deadline");
    assert!(matches!(
        continued.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ref text,
            ..
        }) if text == "画面转换完成"
    ));
    assert!(session.pending_screen_fade.is_none());
    assert_eq!(session.connection_screen_fade().level_at(deadline), 0);

    let duplicate = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            deadline,
        )
        .expect("completed capability is idempotent");
    assert!(matches!(duplicate, ScreenFadeCompletion::Duplicate));
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);
}
#[test]
fn task_screen_fade_uses_partial_distance_endpoint_noops_and_server_noops() {
    let fade_out = fade_fixture("client", "FadeOut", true);
    let mut player = PlayerState::default();
    let mut partial =
        TaskDialogueSession::new(&fade_out, "fade/partial".into(), &player).unwrap();
    partial.apply_connection_screen_fade(&SourceScreenFadeState::from_level(12).unwrap());
    let before = Instant::now();
    let advance = partial.start(&mut player).expect("start partial FadeOut");
    let after = Instant::now();
    let pending = partial.pending_screen_fade.as_ref().unwrap();
    assert_eq!((pending.from_level, pending.target_level), (12, 0));
    assert!(pending.deadline >= before + Duration::from_millis(440));
    assert!(pending.deadline <= after + Duration::from_millis(440));
    assert!(matches!(advance.message, Some(S2cMsg::ScreenFade { .. })));

    let fade_in = fade_fixture("client", "FadeIn", true);
    let mut endpoint =
        TaskDialogueSession::new(&fade_in, "fade/endpoint".into(), &player).unwrap();
    let advance = endpoint
        .start(&mut player)
        .expect("FadeIn at level 32 is a same-run no-op");
    assert!(endpoint.pending_screen_fade.is_none());
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ..
        })
    ));

    let server_fade = fade_fixture("server", "FadeOut", true);
    let mut server =
        TaskDialogueSession::new(&server_fade, "fade/server".into(), &player).unwrap();
    let advance = server
        .start(&mut player)
        .expect("selected server fade is an immediate compatibility no-op");
    assert!(server.pending_screen_fade.is_none());
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ..
        })
    ));
}
#[test]
fn task_screen_fade_holds_dark_dialogue_then_runs_explicit_fade_in() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut fade_out = row("host_call", 2);
    fade_out.host_name = "FadeOut".into();
    let mut dialogue = row("dialogue", 3);
    dialogue.id = "dark-dialogue".into();
    dialogue.speaker = "记忆".into();
    dialogue.text = "黑暗中的对白".into();
    let mut fade_in = row("host_call", 4);
    fade_in.host_name = "FadeIn".into();
    let script = fixture_script(vec![proc, fade_out, dialogue, fade_in, row("end_proc", 5)]);
    let mut player = PlayerState::default();
    let mut session =
        TaskDialogueSession::new(&script, "fade/dialogue".into(), &player).unwrap();

    let first = session.start(&mut player).expect("start paired FadeOut");
    let (interaction_id, fade_out_id) = match first.message {
        Some(S2cMsg::ScreenFade {
            interaction_id,
            fade_id,
            ..
        }) => (interaction_id, fade_id),
        other => panic!("unexpected paired FadeOut: {other:#?}"),
    };
    session.pending_screen_fade.as_mut().unwrap().deadline = Instant::now();
    let faded = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_out_id,
            &mut player,
            TaskRuntime::default(),
            Instant::now(),
        )
        .expect("finish paired FadeOut");
    let ScreenFadeCompletion::Advanced(dark_dialogue) = faded else {
        panic!("paired FadeOut did not reach dialogue");
    };
    let node_id = match dark_dialogue.message {
        Some(S2cMsg::DialogueNode {
            node_id,
            kind: DialogueNodeKind::Line,
            ..
        }) => node_id,
        other => panic!("unexpected dark dialogue: {other:#?}"),
    };
    assert_eq!(
        session
            .connection_screen_fade()
            .level_at(Instant::now() + Duration::from_secs(60)),
        0,
        "a running client dialogue must pause automatic recovery"
    );

    let fade_in = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Continue,
            "",
            "",
            &mut player,
            TaskRuntime::default(),
        )
        .expect("continue dark dialogue into FadeIn");
    assert!(matches!(
        fade_in.message,
        Some(S2cMsg::ScreenFade {
            from_level: 0,
            target_level: 32,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
            ..
        })
    ));
    assert!(fade_in.presentation_messages.is_empty());
}
