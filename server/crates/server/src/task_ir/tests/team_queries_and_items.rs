#![cfg(test)]

use super::*;

#[test]
fn selected_server_get_player_num_surface_is_exactly_twelve_arena_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let game_functions = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameFunc.cpp"),
    )
    .expect("selected Windows server task hosts");
    assert!(
        game_functions.contains(r#"GmScript->RegFunc("GetPlayerNum", GmFuncGetPlayerNum);"#),
        "selected server must register GetPlayerNum"
    );
    let function_start = game_functions
        .find("void GmFuncGetPlayerNum()")
        .expect("source GetPlayerNum host");
    let function_end = game_functions[function_start..]
        .find("//*****************************************************************************")
        .map(|offset| function_start + offset)
        .expect("source GetPlayerNum boundary");
    let function = &game_functions[function_start..function_end];
    let ordered = [
        "GmScript->GetParamStr(MapName, 20);",
        "GmScript->GetParamVar(VarName);",
        "GmScript->GetParamInt(&Level1);",
        "GmScript->GetParamInt(&Level2);",
        "KsMap* Map = MainForm->GetMapByName(MapName);",
        "KsSpc* Spc = (KsSpc*)Map->m_SpcList.GetHead();",
        "Spc->m_Level >= Level1 && Spc->m_Level <= Level2 && Spc->m_State != NPC_DIE",
        "Spc = (KsSpc*)Spc->GetNext();",
        "GmScript->m_VarList.SetInteger(VarName, Num);",
    ]
    .map(|needle| function.find(needle).expect("source player-count step"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "selected GetPlayerNum scanner/count/write order changed"
    );

    let game_main = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows map lookup");
    let lookup_start = game_main
        .find("KsMap* __fastcall TMainForm::GetMapByName(char* Name)")
        .expect("source GetMapByName");
    let lookup_end = game_main[lookup_start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| lookup_start + offset)
        .expect("source GetMapByName boundary");
    let lookup = &game_main[lookup_start..lookup_end];
    let lookup_order = [
        "KsMap* Map = (KsMap*)m_MapList.GetHead();",
        "while (Map)",
        "if (AnsiStrPos(Map->m_Name, Name))",
        "break;",
        "Map = (KsMap*)Map->GetNext();",
        "return Map;",
    ]
    .map(|needle| lookup.find(needle).expect("source map-lookup step"));
    assert!(
        lookup_order.windows(2).all(|pair| pair[0] < pair[1]),
        "selected map lookup is no longer first case-sensitive substring match"
    );

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = HashMap::<&str, Vec<(u32, i64, i64)>>::new();
    let mut unreachable = Vec::new();
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if instruction.host_name != "GetPlayerNum" {
                continue;
            }
            assert_eq!(script.runtime, "server");
            if !instruction.source_vm_reachable {
                unreachable.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.arguments.len(),
                ));
                continue;
            }
            assert_eq!(instruction.arguments.len(), 4);
            assert_eq!(instruction.arguments[0].string(), Some("小比武场"));
            assert_eq!(instruction.arguments[1].variable(), Some("Num"));
            calls
                .entry(script.virtual_path.as_str())
                .or_default()
                .push((
                    instruction.source_line,
                    instruction.arguments[2]
                        .integer()
                        .expect("minimum arena level"),
                    instruction.arguments[3]
                        .integer()
                        .expect("maximum arena level"),
                ));
        }
    }

    assert_eq!(
        calls,
        HashMap::from([
            (
                r"\Task\活动\个人比武奖励.txt",
                vec![
                    (24, 30, 59),
                    (52, 60, 89),
                    (81, 90, 120),
                    (119, 30, 59),
                    (145, 60, 89),
                    (172, 90, 120),
                ],
            ),
            (
                r"\Task\自动运行\原始文件\每分钟脚本.txt",
                vec![(261, 30, 59), (276, 60, 89), (291, 90, 120)],
            ),
            (
                r"\Task\自动运行\每分钟脚本.txt",
                vec![(244, 30, 59), (259, 60, 89), (274, 90, 120)],
            ),
        ])
    );
    assert_eq!(calls.values().map(Vec::len).sum::<usize>(), 12);
    assert_eq!(
        unreachable,
        vec![(r"\Task\活动\删除\自动运行\自动运行脚本.txt", 597, 2)],
        "retain the malformed call behind the source VM's earlier stop"
    );
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(
        portals.resolve_loaded_map_name("小比武场"),
        Some("小比武场")
    );
}
#[test]
fn get_team_level_reads_only_the_other_exact_two_member_same_map_player() {
    use xlqy3_shared::models::Gender;

    let execute = |online: crate::world::SourceConnectionSnapshot, actor_map: &str| {
        let mut actor = PlayerState {
            name: "求级者".into(),
            map: actor_map.into(),
            level: 99,
            ..PlayerState::default()
        };
        let before = actor.clone();
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut actor);
        host.online_players = Some(&online);
        invoke_player_host(
            &mut host,
            &mut variables,
            "GetTeamLevel",
            vec![argument(
                "variable",
                "teammate_level",
                serde_json::Value::Null,
            )],
        );
        assert_eq!(
            serde_json::to_value(&*host.player).unwrap(),
            serde_json::to_value(&before).unwrap()
        );
        assert!(!host.mutated);
        assert_eq!(host.effects, TaskMutationEffects::default());
        assert!(host.world_actions.is_empty());
        assert!(host.database_actions.is_empty());
        variables["teammate_level"]
    };

    let party = crate::party::SourcePartySnapshot {
        id: "party/level".into(),
        leader: "队友".into(),
        members: vec!["队友".into(), "求级者".into()],
    };
    let mut teammate = online_player("队友", Gender::Female, "", "小比武场", 20, 20);
    teammate.level = 42;
    teammate.dead = true;
    let mut actor_snapshot = online_player("求级者", Gender::Male, "", "杭州城", 10, 10);
    actor_snapshot.level = 1;
    let mut online = source_connections(2, vec![actor_snapshot, teammate.clone()]);
    online.parties.push(party.clone());
    assert_eq!(
        execute(online, "小比武场"),
        42,
        "death is not a GetTeamMember rejection"
    );

    assert_eq!(
        execute(source_connections(2, vec![teammate.clone()]), "小比武场"),
        0,
        "no team returns the initialized zero"
    );

    let mut three_member = source_connections(3, vec![teammate.clone()]);
    three_member
        .parties
        .push(crate::party::SourcePartySnapshot {
            members: vec!["求级者".into(), "队友".into(), "第三人".into()],
            ..party.clone()
        });
    assert_eq!(execute(three_member, "小比武场"), 0);

    let mut offline = source_connections(2, Vec::new());
    offline.parties.push(party.clone());
    assert_eq!(execute(offline, "小比武场"), 0);

    teammate.map = "杭州城".into();
    let mut cross_map = source_connections(2, vec![teammate]);
    cross_map.parties.push(party);
    assert_eq!(execute(cross_map, "小比武场"), 0);
    assert_eq!(
        execute(source_connections(0, Vec::new()), ""),
        0,
        "a source player without a map has no team member"
    );

    let mut client_online = source_connections(2, Vec::new());
    client_online
        .parties
        .push(crate::party::SourcePartySnapshot {
            id: "party/client-level".into(),
            leader: "队友".into(),
            members: vec!["队友".into(), "求级者".into()],
        });
    client_online.client_players = Some(vec![crate::world::SourceClientPlayerSnapshot {
        name: "队友".into(),
        gender: Gender::Female as u8,
        level: 42,
        profession: 2,
        asc_class: 3,
    }]);
    let mut client_player = PlayerState {
        name: "求级者".into(),
        ..PlayerState::default()
    };
    let mut client = PlayerTaskHost::new(&mut client_player);
    client.persist_current_time = false;
    client.online_players = Some(&client_online);
    let mut instruction = row("host_call", 9);
    instruction.host_name = "GetTeamLevel".into();
    instruction.arguments = vec![argument(
        "variable",
        "teammate_level",
        serde_json::Value::Null,
    )];
    let mut client_variables = HashMap::new();
    client
        .invoke_maps(&instruction, &mut client_variables, &mut HashMap::new())
        .expect("visible client teammate");
    assert_eq!(client_variables["teammate_level"], 42);
}
#[test]
fn teammate_scalar_queries_preserve_the_windows_client_server_split() {
    use xlqy3_shared::models::{AscClass, Gender};

    let party = crate::party::SourcePartySnapshot {
        id: "party/scalars".into(),
        leader: "队友".into(),
        members: vec!["队友".into(), "主角".into()],
    };
    let mut teammate = online_player("队友", Gender::Female, "主角", "杭州城", 900, 700);
    teammate.level = 47;
    teammate.dead = true;
    teammate.favor = 321;
    teammate.asc_class = AscClass::Fourth;
    teammate.fame = 654;
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(party.clone());
    online.client_players = Some(vec![crate::world::SourceClientPlayerSnapshot {
        name: "队友".into(),
        gender: Gender::Female as u8,
        level: 46,
        profession: 2,
        asc_class: AscClass::Third as u8,
    }]);

    let mut server_actor = PlayerState {
        name: "主角".into(),
        partner: "队友".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let server_before = server_actor.clone();
    let mut server_values = HashMap::new();
    let mut server = PlayerTaskHost::new(&mut server_actor);
    server.online_players = Some(&online);
    for (name, target) in [
        ("GetTeamNum", "num"),
        ("GetTeamSex", "sex"),
        ("GetTeamLevel", "level"),
        ("GetTeamClassLevel", "class"),
        ("GetTeamFavor", "favor"),
        ("GetTeamFame", "fame"),
        ("GetTeamPartner", "partner"),
    ] {
        invoke_player_host(
            &mut server,
            &mut server_values,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    assert_eq!(
        server_values,
        HashMap::from([
            ("num".into(), 2),
            ("sex".into(), 1),
            ("level".into(), 47),
            ("class".into(), 4),
            ("favor".into(), 321),
            ("fame".into(), 654),
            ("partner".into(), 1),
        ])
    );
    assert_eq!(
        serde_json::to_value(&*server.player).unwrap(),
        serde_json::to_value(&server_before).unwrap()
    );
    assert!(!server.mutated);
    assert_eq!(server.effects, TaskMutationEffects::default());
    assert!(server.world_actions.is_empty());
    assert!(server.database_actions.is_empty());

    let mut client_actor = server_before.clone();
    let client_before = client_actor.clone();
    let mut client_values = HashMap::new();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    client.online_players = Some(&online);
    for (name, target) in [
        ("GetTeamNum", "num"),
        ("GetTeamSex", "sex"),
        ("GetTeamLevel", "level"),
        ("GetTeamProfession", "profession"),
        ("GetTeamClassLevel", "class"),
        ("GetTeamPartner", "partner"),
    ] {
        invoke_player_host(
            &mut client,
            &mut client_values,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    assert_eq!(
        client_values,
        HashMap::from([
            ("num".into(), 2),
            ("sex".into(), 1),
            ("level".into(), 46),
            ("profession".into(), 2),
            ("class".into(), 3),
            ("partner".into(), 1),
        ])
    );
    assert_eq!(
        serde_json::to_value(&*client.player).unwrap(),
        serde_json::to_value(&client_before).unwrap()
    );
    assert!(!client.mutated);
    assert_eq!(client.effects, TaskMutationEffects::default());
    assert!(client.world_actions.is_empty());
    assert!(client.database_actions.is_empty());

    let mut hidden_online = online.clone();
    hidden_online.client_players = Some(Vec::new());
    let mut hidden_actor = client_before.clone();
    let mut hidden = PlayerTaskHost::new(&mut hidden_actor);
    hidden.persist_current_time = false;
    hidden.online_players = Some(&hidden_online);
    let mut hidden_values = HashMap::new();
    for (name, target) in [
        ("GetTeamNum", "num"),
        ("GetTeamSex", "sex"),
        ("GetTeamPartner", "partner"),
    ] {
        invoke_player_host(
            &mut hidden,
            &mut hidden_values,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    assert_eq!(
        hidden_values,
        HashMap::from([("num".into(), 0), ("sex".into(), 0), ("partner".into(), 0),])
    );

    let mut three_member_online = online.clone();
    three_member_online.parties[0]
        .members
        .push("离线第三人".into());
    let mut three_member_actor = server_before.clone();
    let mut three_member = PlayerTaskHost::new(&mut three_member_actor);
    three_member.online_players = Some(&three_member_online);
    let mut three_values = HashMap::new();
    invoke_player_host(
        &mut three_member,
        &mut three_values,
        "GetTeamNum",
        vec![argument("variable", "num", serde_json::Value::Null)],
    );
    invoke_player_host(
        &mut three_member,
        &mut three_values,
        "GetTeamSex",
        vec![argument("variable", "sex", serde_json::Value::Null)],
    );
    assert_eq!(three_values["num"], 3);
    assert_eq!(
        three_values["sex"], 0,
        "server count accepts any roster size but GetTeamMember requires exactly two"
    );

    let mut missing_view_online = online.clone();
    missing_view_online.client_players = None;
    let mut missing_view_actor = client_before.clone();
    let mut missing_view = PlayerTaskHost::new(&mut missing_view_actor);
    missing_view.persist_current_time = false;
    missing_view.online_players = Some(&missing_view_online);
    let mut instruction = row("host_call", 9);
    instruction.host_name = "GetTeamNum".into();
    instruction.arguments = vec![argument("variable", "num", serde_json::Value::Null)];
    assert!(missing_view
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("client lookup cannot use an unattached world snapshot")
        .to_string()
        .contains("retained nearby-player snapshot"));

    let no_party_online = source_connections(0, Vec::new());
    let mut no_party_actor = client_before.clone();
    let mut no_party = PlayerTaskHost::new(&mut no_party_actor);
    no_party.persist_current_time = false;
    no_party.online_players = Some(&no_party_online);
    let mut no_party_values = HashMap::new();
    no_party
        .invoke_maps(&instruction, &mut no_party_values, &mut HashMap::new())
        .expect("a missing party does not consult the client player list");
    assert_eq!(no_party_values["num"], 0);

    instruction.host_name = "GetTeamFavor".into();
    assert!(missing_view
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("server-only favor host")
        .to_string()
        .contains("registered only by the selected server VM"));

    let mut server_runtime_actor = server_before;
    let mut server_runtime = PlayerTaskHost::new(&mut server_runtime_actor);
    server_runtime.online_players = Some(&online);
    instruction.host_name = "GetTeamProfession".into();
    assert!(server_runtime
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("client-only profession host")
        .to_string()
        .contains("registered only by the selected client VM"));
}
#[test]
fn teammate_state_queries_preserve_windows_lookup_and_result_semantics() {
    use xlqy3_shared::models::Gender;

    let today = crate::inventory::source_local_day();
    let party = crate::party::SourcePartySnapshot {
        id: "party/state-queries".into(),
        leader: "队友".into(),
        members: vec!["队友".into(), "主角".into()],
    };
    let mut teammate = online_player("队友", Gender::Female, "", "杭州城", 900, 700);
    teammate.teammate_query = crate::world::SourceTeammateQuerySnapshot {
        flower: String::new(),
        couple_consent: None,
        had_apprentice_reward: false,
        carry_items: vec![
            crate::world::SourceCarryItemSnapshot {
                source_instance_id: 1,
                name: "同心结".into(),
                quantity: 99,
                expires_at_day: today - 1,
                bound: false,
                audit: Default::default(),
            },
            crate::world::SourceCarryItemSnapshot {
                source_instance_id: 2,
                name: "同心结".into(),
                quantity: 7,
                expires_at_day: today,
                bound: false,
                audit: Default::default(),
            },
            crate::world::SourceCarryItemSnapshot {
                source_instance_id: 3,
                name: "并蒂莲".into(),
                quantity: 10,
                expires_at_day: 0,
                bound: false,
                audit: Default::default(),
            },
            crate::world::SourceCarryItemSnapshot {
                source_instance_id: 4,
                name: "并蒂莲".into(),
                quantity: 2,
                expires_at_day: 0,
                bound: false,
                audit: Default::default(),
            },
        ],
        task_variables: std::collections::BTreeMap::from([("结婚礼服".into(), 23)]),
        task_logs: std::collections::BTreeMap::from([("结婚戒指".into(), 4)]),
        kill_counts: std::collections::BTreeMap::from([("护宝小妖".into(), 6)]),
        friend_favors: std::collections::BTreeMap::from([("主角".into(), 222)]),
    };
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(party.clone());
    online.client_players = Some(vec![crate::world::SourceClientPlayerSnapshot {
        name: "队友".into(),
        gender: Gender::Female as u8,
        level: 1,
        profession: 1,
        asc_class: 0,
    }]);
    online.client_friends = Some(vec![crate::world::SourceClientFriendSnapshot {
        name: "队友".into(),
        favor: 111,
        other_favor: 222,
    }]);

    let mut server_actor = PlayerState {
        name: "主角".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    server_actor.task_state.source_values.insert(
        "好友列表".into(),
        std::collections::BTreeMap::from([("队友".into(), 111)]),
    );
    let server_before = server_actor.clone();
    let mut server_values = HashMap::new();
    let mut server = PlayerTaskHost::new(&mut server_actor);
    server.online_players = Some(&online);
    for (host_name, target) in [
        ("GetFriendFavor", "friend"),
        ("GetTeamFriendFavor", "team_friend"),
        ("GetTeamTaskVar", "结婚礼服"),
        ("GetTeamTaskLog", "结婚戒指"),
        ("GetTeamKillNum", "护宝小妖"),
    ] {
        invoke_player_host(
            &mut server,
            &mut server_values,
            host_name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    for (item_name, minimum, target) in [
        ("同心结", 5, "item"),
        ("并蒂莲", 11, "split_stacks"),
        ("不存在", 1, "missing_item"),
    ] {
        invoke_player_host(
            &mut server,
            &mut server_values,
            "GetTeamItem",
            vec![
                argument("string", item_name, serde_json::json!(item_name)),
                argument("integer", &minimum.to_string(), serde_json::json!(minimum)),
                argument("variable", target, serde_json::Value::Null),
            ],
        );
    }
    assert_eq!(server_values["friend"], 111);
    assert_eq!(server_values["team_friend"], 222);
    assert_eq!(server_values["结婚礼服"], 23);
    assert_eq!(server_values["结婚戒指"], 4);
    assert_eq!(server_values["护宝小妖"], 6);
    assert_eq!(
        server_values["item"], 7,
        "skip an expired first match and return the full first valid stack"
    );
    assert_eq!(
        server_values["split_stacks"], 12,
        "every stack of the teammate counts"
    );
    assert_eq!(server_values["missing_item"], 0);
    assert_eq!(
        serde_json::to_value(&*server.player).unwrap(),
        serde_json::to_value(&server_before).unwrap()
    );
    assert!(!server.mutated);
    assert_eq!(server.effects, TaskMutationEffects::default());
    assert!(server.world_actions.is_empty());
    assert!(server.database_actions.is_empty());

    let mut client_actor = server_before.clone();
    let client_before = client_actor.clone();
    let mut client_values = HashMap::new();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    client.online_players = Some(&online);
    for (host_name, target) in [
        ("GetFriendFavor", "friend"),
        ("GetTeamFriendFavor", "team_friend"),
    ] {
        invoke_player_host(
            &mut client,
            &mut client_values,
            host_name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    assert_eq!(
        client_values,
        HashMap::from([("friend".into(), 111), ("team_friend".into(), 222)])
    );
    assert_eq!(
        serde_json::to_value(&*client.player).unwrap(),
        serde_json::to_value(&client_before).unwrap()
    );
    assert!(!client.mutated);

    let mut hidden_online = online.clone();
    hidden_online.client_players = Some(Vec::new());
    hidden_online.client_friends = None;
    let mut hidden_actor = client_before.clone();
    let mut hidden = PlayerTaskHost::new(&mut hidden_actor);
    hidden.persist_current_time = false;
    hidden.online_players = Some(&hidden_online);
    let mut hidden_values = HashMap::new();
    invoke_player_host(
        &mut hidden,
        &mut hidden_values,
        "GetTeamFriendFavor",
        vec![argument("variable", "team_friend", serde_json::Value::Null)],
    );
    assert_eq!(
        hidden_values["team_friend"], 0,
        "an unretained teammate never consults the client friend list"
    );

    let mut missing_friends = online.clone();
    missing_friends.client_friends = None;
    let mut missing_friend_actor = client_before.clone();
    let mut missing_friend = PlayerTaskHost::new(&mut missing_friend_actor);
    missing_friend.persist_current_time = false;
    missing_friend.online_players = Some(&missing_friends);
    let mut friend_instruction = row("host_call", 17);
    friend_instruction.host_name = "GetTeamFriendFavor".into();
    friend_instruction.arguments = vec![argument("variable", "好感", serde_json::Value::Null)];
    assert!(missing_friend
        .invoke_maps(
            &friend_instruction,
            &mut HashMap::new(),
            &mut HashMap::new()
        )
        .expect_err("a visible teammate requires the retained client friend list")
        .to_string()
        .contains("retained client friend-list snapshot"));

    let mut no_member_online = online.clone();
    no_member_online.parties.clear();
    let mut no_member_actor = server_before;
    let mut no_member = PlayerTaskHost::new(&mut no_member_actor);
    no_member.online_players = Some(&no_member_online);
    let mut failure_values = HashMap::from([
        ("item".into(), 77),
        ("结婚礼服".into(), 88),
        ("结婚戒指".into(), 99),
    ]);
    invoke_player_host(
        &mut no_member,
        &mut failure_values,
        "GetTeamItem",
        vec![
            argument("string", "同心结", serde_json::json!("同心结")),
            argument("integer", "1", serde_json::json!(1)),
            argument("variable", "item", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut no_member,
        &mut failure_values,
        "GetTeamTaskVar",
        vec![argument("variable", "结婚礼服", serde_json::Value::Null)],
    );
    invoke_player_host(
        &mut no_member,
        &mut failure_values,
        "GetTeamTaskLog",
        vec![argument("variable", "结婚戒指", serde_json::Value::Null)],
    );
    assert_eq!(
        failure_values["item"], 77,
        "GetTeamItem skips result scanning and preserves the old value without a member"
    );
    assert_eq!(failure_values["结婚礼服"], 0);
    assert_eq!(failure_values["结婚戒指"], 0);

    let mut client_only_actor = PlayerState::default();
    let mut client_only = PlayerTaskHost::new(&mut client_only_actor);
    client_only.persist_current_time = false;
    client_only.online_players = Some(&online);
    let mut item_instruction = row("host_call", 23);
    item_instruction.host_name = "GetTeamItem".into();
    item_instruction.arguments = vec![
        argument("string", "并蒂莲", serde_json::json!("并蒂莲")),
        argument("integer", "11", serde_json::json!(11)),
        argument("variable", "tmp", serde_json::Value::Null),
    ];
    assert!(client_only
        .invoke_maps(&item_instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("server-only teammate inventory host")
        .to_string()
        .contains("registered only by the selected server VM"));
}
#[test]
fn a_teammate_gives_from_all_his_stacks_or_none() {
    // Arrange
    let stack = |source_instance_id, quantity, bound| crate::world::SourceCarryItemSnapshot {
        source_instance_id,
        name: "并蒂莲".into(),
        quantity,
        bound,
        ..Default::default()
    };
    let mut teammate = online_player("队友", Gender::Female, "", "杭州城", 900, 700);
    teammate.teammate_query.carry_items = vec![stack(1, 6, false), stack(2, 7, true)];
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/stacks".into(),
        leader: "队友".into(),
        members: vec!["队友".into(), "主角".into()],
    });
    let mut actor = PlayerState {
        name: "主角".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.online_players = Some(&online);
    let mut variables = HashMap::new();
    let lotus = || argument("string", "并蒂莲", "并蒂莲".into());

    // Act
    for (minimum, answer) in [(11, "enough"), (14, "short")] {
        let minimum = argument("integer", &minimum.to_string(), minimum.into());
        let answer = argument("variable", answer, serde_json::Value::Null);
        let asked = vec![lotus(), minimum, answer];
        invoke_player_host(&mut host, &mut variables, "GetTeamItem", asked);
    }
    for quantity in [14, 11] {
        let units = argument("integer", &quantity.to_string(), quantity.into());
        let taken = vec![lotus(), units];
        invoke_player_host(&mut host, &mut variables, "TakeTeamItem", taken);
    }

    // Assert
    assert_eq!((variables["enough"], variables["short"]), (13, 0));
    let taken: Vec<_> = (host.world_actions.iter())
        .filter_map(|action| match action {
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                mutation: TaskTeammateMutation::ConsumeCarryItem { expected, quantity },
                ..
            }) => Some((expected.source_instance_id, *quantity)),
            _ => None,
        })
        .collect();
    assert_eq!(taken, [(2, 7), (1, 4)]);
}
#[test]
fn teammate_inventory_hosts_use_process_map_order_and_materialize_exact_intents() {
    use xlqy3_shared::models::Gender;

    let data = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let today = crate::inventory::source_local_day();
    let mut teammate = online_player("队友", Gender::Female, "", "杭州城", 900, 700);
    teammate.dead = true;
    teammate.teammate_query.carry_items = vec![
        crate::world::SourceCarryItemSnapshot {
            source_instance_id: 10,
            name: "并蒂莲".into(),
            quantity: 10,
            expires_at_day: 0,
            bound: false,
            audit: crate::world::SourceItemAuditSnapshot {
                item_class: 3,
                ..Default::default()
            },
        },
        crate::world::SourceCarryItemSnapshot {
            source_instance_id: 11,
            name: "并蒂莲".into(),
            quantity: 12,
            expires_at_day: today,
            bound: false,
            audit: crate::world::SourceItemAuditSnapshot {
                item_class: 3,
                ..Default::default()
            },
        },
    ];
    let mut online = source_connections(2, vec![teammate]);
    online.players.clear();
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/inventory".into(),
        leader: "队友".into(),
        members: vec!["队友".into(), "主角".into()],
    });

    let mut actor = PlayerState {
        name: "主角".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let before = actor.clone();
    let mut host = PlayerTaskHost::new(&mut actor);
    host.items = Some(&items);
    host.online_players = Some(&online);
    let mut variables = HashMap::new();
    invoke_player_host(
        &mut host,
        &mut variables,
        "GiveTeamItem",
        vec![
            argument("string", "玫瑰花束", serde_json::json!("玫瑰花束")),
            argument("integer", "1", serde_json::json!(1)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GiveTeamTaskItem",
        vec![
            argument("string", "淑女", serde_json::json!("淑女")),
            argument("integer", "3", serde_json::json!(3)),
            argument("integer", "4", serde_json::json!(4)),
            argument("integer", "7340319", serde_json::json!(7_340_319)),
            argument("integer", "1", serde_json::json!(1)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "TakeTeamItem",
        vec![
            argument("string", "并蒂莲", serde_json::json!("并蒂莲")),
            argument("integer", "11", serde_json::json!(11)),
        ],
    );

    assert_eq!(
        serde_json::to_value(&*host.player).unwrap(),
        serde_json::to_value(before).unwrap()
    );
    assert!(!host.mutated);
    assert_eq!(host.world_actions.len(), 5);
    match &host.world_actions[0] {
        TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
            target_name,
            actor_map,
            party_id,
            mutation: TaskTeammateMutation::GrantSourceItem { item },
        }) => {
            assert_eq!(
                (target_name.as_str(), actor_map.as_str(), party_id.as_str()),
                ("队友", "杭州城", "party/inventory"),
            );
            assert_eq!(
                (item.name.as_str(), item.quantity, item.bound),
                ("玫瑰花束", 1, true)
            );
        }
        other => panic!("unexpected ordinary teammate grant: {other:#?}"),
    }
    match &host.world_actions[1] {
        TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
            mutation: TaskTeammateMutation::GrantTaskItem { item },
            ..
        }) => {
            assert_eq!(
                (
                    item.name.as_str(),
                    item.item_class,
                    item.quality,
                    item.appearance_flags,
                    item.bound,
                    item.enchant,
                    item.quantity,
                ),
                ("淑女", 3, 4, 7_340_319, true, 0, 1),
            );
            assert_eq!(item.wear, item.wear_max);
        }
        other => panic!("unexpected profiled teammate grant: {other:#?}"),
    }
    match &host.world_actions[2] {
        TaskWorldAction::RemoteTeammateAudits {
            target_name,
            audits,
        } => {
            assert_eq!(target_name, "队友");
            assert!(matches!(
                audits.as_slice(),
                [TaskAuditIntent {
                    category,
                    actor,
                    text,
                }] if category == "任务奖励"
                    && actor == "队友"
                    && text.contains("物品=淑女,数量=1,类别=3,品质=4")
                    && text.ends_with("强化=0")
            ));
        }
        other => panic!("unexpected profiled teammate audit: {other:#?}"),
    }
    assert!(matches!(
        &host.world_actions[3],
        TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
            mutation: TaskTeammateMutation::ConsumeCarryItem {
                expected: crate::world::SourceCarryItemSnapshot {
                    source_instance_id: 11,
                    quantity: 12,
                    ..
                },
                quantity: 11,
            },
            ..
        })
    ));
    assert!(matches!(
        &host.world_actions[4],
        TaskWorldAction::RemoteTeammateAudits {
            target_name,
            audits,
        } if target_name == "队友"
            && matches!(
                audits.as_slice(),
                [TaskAuditIntent {
                    category,
                    actor,
                    text,
                }] if category == "任务收回"
                    && actor == "队友"
                    && text.contains("物品=并蒂莲,数量=12,类别=3")
            )
    ));
}
#[test]
fn teammate_task_mutations_stage_only_the_exact_live_target_owner() {
    use xlqy3_shared::models::Gender;

    let mut teammate = online_player("队友", Gender::Female, "", "杭州城", 900, 700);
    teammate.dead = true;
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/mutation".into(),
        leader: "队友".into(),
        members: vec!["队友".into(), "主角".into()],
    });
    let mut actor = PlayerState {
        name: "主角".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let before = serde_json::to_value(&actor).unwrap();
    let mut host = PlayerTaskHost::new(&mut actor);
    host.online_players = Some(&online);
    let mut variables = HashMap::new();
    for (host_name, name, value) in [
        ("SetTeamVar", "同行进度", Some(3)),
        ("AddTeamLog", "同行任务", None),
        ("SetTeamLog", "同行任务", Some(4)),
        ("DeleTeamTaskLog", "旧同行任务", None),
    ] {
        let mut arguments = vec![argument("variable", name, serde_json::Value::Null)];
        if let Some(value) = value {
            arguments.push(argument(
                "integer",
                &value.to_string(),
                serde_json::json!(value),
            ));
        }
        invoke_player_host(&mut host, &mut variables, host_name, arguments);
    }
    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "队友".into(),
                actor_map: "杭州城".into(),
                party_id: "party/mutation".into(),
                mutation: TaskTeammateMutation::SetVariable {
                    name: "同行进度".into(),
                    value: 3,
                },
            },),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "队友".into(),
                actor_map: "杭州城".into(),
                party_id: "party/mutation".into(),
                mutation: TaskTeammateMutation::AddLog {
                    name: "同行任务".into(),
                },
            },),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "队友".into(),
                actor_map: "杭州城".into(),
                party_id: "party/mutation".into(),
                mutation: TaskTeammateMutation::SetLog {
                    name: "同行任务".into(),
                    value: 4,
                },
            },),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "队友".into(),
                actor_map: "杭州城".into(),
                party_id: "party/mutation".into(),
                mutation: TaskTeammateMutation::DeleteLog {
                    name: "旧同行任务".into(),
                },
            },),
        ]
    );
    assert_eq!(serde_json::to_value(&*host.player).unwrap(), before);
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert!(host.database_actions.is_empty());

    let mut no_member_online = online.clone();
    no_member_online.player_list.players[0].map = "江陵城".into();
    let mut no_member_actor = host.player.clone();
    let mut no_member = PlayerTaskHost::new(&mut no_member_actor);
    no_member.online_players = Some(&no_member_online);
    invoke_player_host(
        &mut no_member,
        &mut HashMap::new(),
        "SetTeamVar",
        vec![
            argument("variable", "静默", serde_json::Value::Null),
            argument("integer", "1", serde_json::json!(1)),
        ],
    );
    assert!(
        no_member.world_actions.is_empty(),
        "an absent same-map exact-two teammate is the source silent no-op"
    );

    let mut client_actor = host.player.clone();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    client.online_players = Some(&online);
    let mut instruction = row("host_call", 31);
    instruction.host_name = "SetTeamVar".into();
    instruction.arguments = vec![
        argument("variable", "客户端变量", serde_json::Value::Null),
        argument("integer", "1", serde_json::json!(1)),
    ];
    client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("client SetTeamVar stages its transient packet");
    assert_eq!(
        client.world_actions,
        [TaskWorldAction::RemoteClientTeamVariable(
            TaskRemoteClientTeamVariableIntent {
                target_name: "队友".into(),
                actor_map: "杭州城".into(),
                party_id: "party/mutation".into(),
                name: "客户端变量".into(),
                value: 1,
            },
        )]
    );
    assert!(!client.mutated);
    assert_eq!(client.effects, TaskMutationEffects::default());
    assert!(client.database_actions.is_empty());

    let mut no_member_client_actor = host.player.clone();
    let mut no_member_client = PlayerTaskHost::new(&mut no_member_client_actor);
    no_member_client.persist_current_time = false;
    no_member_client.online_players = Some(&no_member_online);
    no_member_client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("missing client teammate is a silent no-op");
    assert!(
        no_member_client.world_actions.is_empty(),
        "client SetTeamVar must reuse the server's same-map exact-two lookup",
    );
    assert!(!no_member_client.mutated);
    assert_eq!(no_member_client.effects, TaskMutationEffects::default());
    assert!(no_member_client.database_actions.is_empty());
}
#[test]
fn partner_body_and_favor_stage_only_the_directional_live_target_owner() {
    use xlqy3_shared::models::Gender;

    let mut teammate = online_player("青岚", Gender::Female, "玄川", "杭州城", 900, 700);
    // GetTeamMember and both partner hosts are death-blind and
    // leader-blind. The target's partner string alone is the host gate.
    teammate.dead = true;
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/romance".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        // Deliberately asymmetric: the Windows hosts never inspect this
        // actor-owned string.
        partner: String::new(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let before = serde_json::to_value(&actor).unwrap();
    let mut host = PlayerTaskHost::new(&mut actor);
    host.online_players = Some(&online);
    invoke_player_host(
        &mut host,
        &mut HashMap::new(),
        "SetPartnerBody",
        vec![
            argument("integer", "1", serde_json::json!(1)),
            argument("integer", "41", serde_json::json!(41)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut HashMap::new(),
        "AddPartnerFavor",
        vec![argument("integer", "80", serde_json::json!(80))],
    );

    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/romance".into(),
                mutation: TaskTeammateMutation::SetPartnerBody {
                    appearance: (1 << 8) | 41,
                },
            }),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/romance".into(),
                mutation: TaskTeammateMutation::AddPartnerFavor { value: 80 },
            }),
        ]
    );
    assert_eq!(serde_json::to_value(&*host.player).unwrap(), before);
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());

    let mut mismatch_online = online.clone();
    mismatch_online.player_list.players[0].partner = "别人".into();
    let mut mismatch_actor = host.player.clone();
    let mut mismatch = PlayerTaskHost::new(&mut mismatch_actor);
    mismatch.online_players = Some(&mismatch_online);
    invoke_player_host(
        &mut mismatch,
        &mut HashMap::new(),
        "SetPartnerBody",
        vec![
            argument("integer", "1", serde_json::json!(1)),
            argument("integer", "40", serde_json::json!(40)),
        ],
    );
    invoke_player_host(
        &mut mismatch,
        &mut HashMap::new(),
        "AddPartnerFavor",
        vec![argument("integer", "50", serde_json::json!(50))],
    );
    assert!(
        mismatch.world_actions.is_empty(),
        "a target which does not name the actor is the source silent no-op"
    );

    let mut client_actor = host.player.clone();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    client.online_players = Some(&online);
    let mut instruction = row("host_call", 14);
    instruction.host_name = "SetPartnerBody".into();
    instruction.arguments = vec![
        argument("integer", "1", serde_json::json!(1)),
        argument("integer", "41", serde_json::json!(41)),
    ];
    assert!(client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("server-only partner body host")
        .to_string()
        .contains("registered only by the selected server VM"));
}
#[test]
fn partner_lifecycle_preserves_distinct_team_make_and_global_free_rules() {
    use xlqy3_shared::models::Gender;

    let mut teammate = online_player("青岚", Gender::Female, "旧人", "杭州城", 900, 700);
    teammate.dead = true;
    let mut make_online = source_connections(2, vec![teammate]);
    make_online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/make-partner".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        favor: 88,
        ..PlayerState::default()
    };
    let mut make = PlayerTaskHost::new(&mut actor);
    make.online_players = Some(&make_online);
    invoke_player_host(&mut make, &mut HashMap::new(), "MakePartner", vec![]);

    assert_eq!(make.player.partner, "青岚");
    assert_eq!(make.player.favor, 0);
    assert!(make.mutated);
    assert!(make.effects.state_changed);
    assert_eq!(
        make.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/make-partner".into(),
                mutation: TaskTeammateMutation::MakePartner,
            }),
            TaskWorldAction::celebration("恭喜『玄川』和『青岚』成为情侣"),
        ]
    );

    // MakePartner checks only the actor's existing relationship after
    // exact-two/opposite-sex lookup.
    make.mutated = false;
    make.effects = TaskMutationEffects::default();
    make.world_actions.clear();
    invoke_player_host(&mut make, &mut HashMap::new(), "MakePartner", vec![]);
    assert!(!make.mutated);
    assert!(make.world_actions.is_empty());

    let mut global_target = online_player("青岚", Gender::Female, "玄川", "江陵城", 900, 700);
    global_target.dead = true;
    let free_online = source_connections(2, vec![global_target]);
    let mut freeing_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        favor: 77,
        ..PlayerState::default()
    };
    let mut free = PlayerTaskHost::new(&mut freeing_actor);
    free.online_players = Some(&free_online);
    invoke_player_host(&mut free, &mut HashMap::new(), "FreePartner", vec![]);
    assert!(free.player.partner.is_empty());
    assert_eq!(free.player.favor, 0);
    assert!(free.mutated);
    assert!(free.effects.state_changed);
    assert_eq!(
        free.world_actions,
        [
            TaskWorldAction::celebration("『玄川』和『青岚』解除了情侣关系"),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: String::new(),
                mutation: TaskTeammateMutation::FreePartner,
            }),
        ]
    );

    let stale_online = source_connections(
        2,
        vec![online_player(
            "青岚",
            Gender::Female,
            "别人",
            "江陵城",
            900,
            700,
        )],
    );
    let mut stale_actor = PlayerState {
        name: "玄川".into(),
        map: "杭州城".into(),
        partner: "青岚".into(),
        favor: 29,
        ..PlayerState::default()
    };
    let mut stale = PlayerTaskHost::new(&mut stale_actor);
    stale.online_players = Some(&stale_online);
    invoke_player_host(&mut stale, &mut HashMap::new(), "FreePartner", vec![]);
    assert!(stale.player.partner.is_empty());
    assert_eq!(stale.player.favor, 0);
    assert_eq!(
        stale.world_actions,
        [TaskWorldAction::celebration("『玄川』和『青岚』解除了情侣关系")],
        "a non-reciprocal online target is left untouched"
    );

    let mut married_actor = PlayerState {
        married: true,
        partner: "青岚".into(),
        favor: 9,
        ..PlayerState::default()
    };
    let married_before = serde_json::to_value(&married_actor).unwrap();
    let mut married = PlayerTaskHost::new(&mut married_actor);
    invoke_player_host(&mut married, &mut HashMap::new(), "FreePartner", vec![]);
    assert_eq!(married.effects.system_messages, ["结婚之后不能解除情侣"]);
    assert_eq!(
        serde_json::to_value(&*married.player).unwrap(),
        married_before
    );
    assert!(!married.mutated);

    let mut single_actor = PlayerState::default();
    let single_before = serde_json::to_value(&single_actor).unwrap();
    let mut single = PlayerTaskHost::new(&mut single_actor);
    invoke_player_host(&mut single, &mut HashMap::new(), "FreePartner", vec![]);
    assert_eq!(single.effects.system_messages, ["你还没有情侣不用解除"]);
    assert_eq!(
        serde_json::to_value(&*single.player).unwrap(),
        single_before
    );
    assert!(!single.mutated);

    let mut client_actor = PlayerState::default();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    let mut instruction = row("host_call", 1);
    instruction.host_name = "MakePartner".into();
    assert!(client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("server-only partner lifecycle")
        .to_string()
        .contains("registered only by the selected server VM"));
}
