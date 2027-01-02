#![cfg(test)]

use super::*;

#[test]
fn selected_partner_lifecycle_scripts_stage_actor_and_target_in_source_order() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let passability = crate::passability::PassabilityMap::new();
    let mut drops = crate::loot::SourceDropCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();

    let make_script = ir
        .script("task/情侣任务/结情侣.txt")
        .expect("selected direct partner script");
    let mut actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        favor: 31,
        ..PlayerState::default()
    };
    let mut make_online = source_connections(
        2,
        vec![online_player(
            "青岚",
            Gender::Female,
            "旧人",
            "杭州城",
            900,
            700,
        )],
    );
    make_online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/source-make-partner".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut make = TaskDialogueSession::new(make_script, "source/make-partner".into(), &actor)
        .expect("make-partner VM");
    let advance = make
        .start_with_authoritative_world_runtime(
            &mut actor,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &make_online,
            &HashMap::new(),
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("execute direct partner script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!((actor.partner.as_str(), actor.favor), ("青岚", 0));
    assert_eq!(
        advance.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/source-make-partner".into(),
                mutation: TaskTeammateMutation::MakePartner,
            }),
            TaskWorldAction::celebration("恭喜『玄川』和『青岚』成为情侣"),
        ]
    );

    let free_script = ir
        .script("task/结婚/解除情侣.txt")
        .expect("selected partner-release script");
    actor.partner = "青岚".into();
    actor.favor = 72;
    actor.inventory.bag[0] = Some(
        items
            .new_slot("忘情水", 3)
            .expect("selected partner-release item"),
    );
    let free_online = source_connections(
        2,
        vec![online_player(
            "青岚",
            Gender::Female,
            "玄川",
            "江陵城",
            900,
            700,
        )],
    );
    let mut free = TaskDialogueSession::new(free_script, "source/free-partner".into(), &actor)
        .expect("free-partner VM");
    let advance = free
        .start_with_authoritative_world_runtime(
            &mut actor,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &free_online,
            &HashMap::new(),
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("execute partner-release script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert!(actor.partner.is_empty());
    assert_eq!(actor.favor, 0);
    assert!(actor.inventory.bag[0].is_none());
    assert_eq!(
        &advance.world_actions[..2],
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
    assert_eq!(advance.world_actions.len(), 3);
    assert_actor_effect(&advance.world_actions[2], "效果/任务/002");
}
#[test]
fn selected_divorce_scripts_consume_exact_source_items_and_stage_reciprocal_audits() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let passability = crate::passability::PassabilityMap::new();
    let mut drops = crate::loot::SourceDropCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let online = source_connections(
        2,
        vec![online_player(
            "青岚",
            Gender::Female,
            "玄川",
            "江陵城",
            900,
            700,
        )],
    );

    for (script_id, item_name) in [
        ("task/结婚/离婚.txt", "忘情水"),
        ("task/结婚/解除婚姻关系.txt", "绝情丹"),
    ] {
        let script = ir.script(script_id).expect("selected divorce script");
        let mut actor = PlayerState {
            name: "玄川".into(),
            gender: Gender::Male,
            map: "杭州城".into(),
            married: true,
            partner: "青岚".into(),
            favor: 30_000,
            // He has just heard what it costs (task_ir/divorce.rs).
            divorce_warned: Some(Instant::now()),
            ..PlayerState::default()
        };
        actor.inventory.bag[0] =
            Some(items.new_slot(item_name, 11).expect("source divorce item"));
        let mut dialogue =
            TaskDialogueSession::new(script, format!("source/divorce/{item_name}"), &actor)
                .expect("divorce VM");
        let advance = dialogue
            .start_with_authoritative_world_runtime(
                &mut actor,
                &objectives,
                &items,
                &crafting,
                &skills,
                &ir,
                &online,
                &HashMap::new(),
                &portals,
                &passability,
                &mut drops,
                &crate::flowers::SourceFlowerCatalogue::default(),
                &mut rewards,
            )
            .expect("execute selected divorce script");

        assert!(advance.complete);
        assert!(advance.mutated);
        assert!(advance.effects.inventory_changed);
        assert!(!actor.married);
        assert!(actor.partner.is_empty());
        assert_eq!(actor.favor, 0);
        assert!(
            actor.inventory.bag[0].is_none(),
            "{script_id} did not consume exactly eleven {item_name}",
        );
        assert_eq!(
            &advance.world_actions[..3],
            [
                TaskWorldAction::celebration("『玄川』和『青岚』离婚了"),
                TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                    target_name: "青岚".into(),
                    actor_map: "杭州城".into(),
                    party_id: String::new(),
                    mutation: TaskTeammateMutation::FreeMarry,
                },),
                TaskWorldAction::RemoteTeammateAudits {
                    target_name: "青岚".into(),
                    audits: vec![
                        TaskAuditIntent {
                            category: "社会关系".into(),
                            actor: "玄川".into(),
                            text: "『玄川』和『青岚』离婚".into(),
                        },
                        TaskAuditIntent {
                            category: "社会关系".into(),
                            actor: "青岚".into(),
                            text: "『玄川』和『青岚』离婚".into(),
                        },
                    ],
                },
            ],
        );
        assert_eq!(advance.world_actions.len(), 4);
        assert_actor_effect(&advance.world_actions[3], "效果/任务/002");
    }
}
#[test]
fn remote_task_variable_packet_updates_only_suspended_client_vms() {
    let mut procedure = row("proc", 1);
    procedure.name = "Main".into();
    let client_script = fixture_script(vec![procedure, row("end_proc", 2)]);
    let mut server_script = client_script.clone();
    server_script.runtime = "server".into();
    server_script.virtual_path = r"\Task\test.txt".into();

    let player = PlayerState {
        task_vars: HashMap::from([("同行进度".into(), 1)]).into(),
        ..PlayerState::default()
    };
    let mut session =
        TaskDialogueSession::new(&client_script, "fixture".into(), &player).unwrap();
    let mut suspended_server = TaskVm::new(&server_script).unwrap();
    suspended_server
        .variable_list_mut()
        .insert("同行进度".into(), 1);
    let mut suspended_client = TaskVm::new(&client_script).unwrap();
    suspended_client
        .variable_list_mut()
        .insert("同行进度".into(), 1);
    session
        .handoff_stack
        .push((suspended_server, None, None, false, None, None));
    session
        .handoff_stack
        .push((suspended_client, None, None, false, None, None));

    session.apply_remote_client_task_variable("同行进度", 7);

    assert_eq!(
        session.connection_client_variables().get("同行进度"),
        Some(&7),
        "the packet must survive a later selected-client script load",
    );
    assert_eq!(session.vm.variables().get("同行进度"), Some(&7));
    assert_eq!(
        session.handoff_stack[0].0.variables().get("同行进度"),
        Some(&1),
        "the selected server VM does not receive its own TaskVar packet",
    );
    assert_eq!(
        session.handoff_stack[1].0.variables().get("同行进度"),
        Some(&7),
        "a suspended selected client VM must observe the server packet",
    );
}
#[test]
fn server_set_then_delete_task_var_keeps_zero_in_the_selected_client_table() {
    // Arrange
    let mut procedure = row("proc", 1);
    procedure.name = "Main".into();
    let mut set_task_var = row("host_call", 2);
    set_task_var.host_name = "SetTaskVar".into();
    set_task_var.arguments = vec![
        argument("variable", "犬妖为祸", serde_json::Value::Null),
        argument("integer", "", serde_json::json!(0)),
    ];
    let mut delete_task_var = row("host_call", 3);
    delete_task_var.host_name = "DelTaskVar".into();
    delete_task_var.arguments = vec![argument(
        "string",
        "犬妖为祸",
        serde_json::Value::String("犬妖为祸".into()),
    )];
    let mut server_script = fixture_script(vec![
        procedure,
        set_task_var,
        delete_task_var,
        row("end_proc", 4),
    ]);
    server_script.runtime = "server".into();
    server_script.virtual_path = r"\Task\犬妖为祸奖励.txt".into();
    let mut player = PlayerState {
        task_vars: HashMap::from([("犬妖为祸".into(), 1)]).into(),
        ..PlayerState::default()
    };
    let mut session =
        TaskDialogueSession::new(&server_script, "钟不休".into(), &player).unwrap();
    session.apply_connection_client_variables(&HashMap::from([("犬妖为祸".into(), 1)]));

    // Act
    let advance = session.start(&mut player).expect("complete reward script");

    // Assert
    assert!(advance.complete);
    assert!(!player.task_vars.contains_key("犬妖为祸"));
    assert_eq!(
        session.connection_client_variables().get("犬妖为祸"),
        Some(&0),
        "SetTaskVar(0) must survive the following durable deletion",
    );
    assert_eq!(
        advance.effects.client_task_variable_updates,
        vec![("犬妖为祸".into(), 0)],
    );
}
#[test]
fn selected_client_variable_table_survives_script_reload() {
    let mut procedure = row("proc", 1);
    procedure.name = "Main".into();
    let mut set_consent = row("let", 2);
    set_consent.target = IrOperand {
        kind: "variable".into(),
        name: "自己同意".into(),
        raw: "$自己同意".into(),
        ..IrOperand::default()
    };
    set_consent.value = IrOperand {
        kind: "integer".into(),
        value: 1,
        raw: "1".into(),
        ..IrOperand::default()
    };
    let first_script = fixture_script(vec![procedure.clone(), set_consent, row("end_proc", 3)]);
    let player = PlayerState::default();
    let mut first = TaskDialogueSession::new(&first_script, "first".into(), &player).unwrap();
    let mut first_player = player.clone();
    let advance = first
        .start(&mut first_player)
        .expect("run first client script");
    assert!(advance.complete);
    assert_eq!(
        first.connection_client_variables().get("自己同意"),
        Some(&1),
    );

    let second_script = fixture_script(vec![procedure, row("end_proc", 2)]);
    let mut second =
        TaskDialogueSession::new(&second_script, "second".into(), &player).unwrap();
    second.apply_connection_client_variables(first.connection_client_variables());
    assert_eq!(
        second.vm.variables().get("自己同意"),
        Some(&1),
        "KmScript::Load must retain the connection-global client variable table",
    );
}
#[test]
fn selected_client_set_team_var_surface_is_exactly_one_transient_call() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let calls =
        ir.client_scripts
            .iter()
            .flat_map(|script| {
                script.instructions.iter().filter_map(|instruction| {
                    (instruction.host_name == "SetTeamVar" && instruction.source_vm_reachable)
                        .then(|| {
                            assert_eq!(instruction.arguments.len(), 2);
                            let name = instruction.arguments[0]
                                .variable()
                                .expect("client SetTeamVar variable");
                            let value = instruction.arguments[1]
                                .integer()
                                .expect("client SetTeamVar integer");
                            (
                                script.virtual_path.as_str(),
                                instruction.source_line,
                                name,
                                value,
                            )
                        })
                })
            })
            .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            // 天一居士 keeps the answers with the characters
            // (task_ir/masters.rs).
            (r"\Talk\杭州城\徒弟奖励.txt", 12, "出师", 1),
        ],
    );
}
#[test]
fn selected_friend_favor_queries_drive_the_real_embroiderer_gate() {
    use xlqy3_shared::models::{Gender, S2cMsg};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let script = ir
        .script("talk/杭州城/绣花婆婆.txt")
        .expect("selected embroiderer client script");
    let execute = |other_favor: i32| {
        let mut online = source_connections(2, Vec::new());
        online.parties.push(crate::party::SourcePartySnapshot {
            id: "party/embroiderer".into(),
            leader: "队友".into(),
            members: vec!["队友".into(), "主角".into()],
        });
        online.client_players = Some(vec![crate::world::SourceClientPlayerSnapshot {
            name: "队友".into(),
            gender: Gender::Male as u8,
            level: 20,
            profession: 0,
            asc_class: 0,
        }]);
        online.client_friends = Some(vec![crate::world::SourceClientFriendSnapshot {
            name: "队友".into(),
            favor: 100,
            other_favor,
        }]);
        let mut player = PlayerState {
            name: "主角".into(),
            gender: Gender::Female,
            map: "杭州城".into(),
            gold: 1,
            ..PlayerState::default()
        };
        let before = serde_json::to_value(&player).unwrap();
        let mut dialogue =
            TaskDialogueSession::new(script, "绣花婆婆".into(), &player).unwrap();
        let advance = dialogue
            .start_inner(
                &mut player,
                TaskRuntime {
                    ir: Some(&ir),
                    online_players: Some(&online),
                    ..TaskRuntime::default()
                },
            )
            .expect("execute selected friend-favor gates");
        assert_eq!(serde_json::to_value(&player).unwrap(), before);
        assert!(!advance.mutated);
        assert_eq!(advance.effects, TaskMutationEffects::default());
        let text = match advance.message {
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::Line,
                speaker,
                text,
                ..
            }) => {
                assert_eq!(speaker, "绣花婆婆");
                text
            }
            other => panic!("unexpected embroiderer response: {other:#?}"),
        };
        text
    };

    assert_eq!(
        execute(99),
        "针线闲拈伴伊坐，窗前笑看月季红。",
        "the distinct client 对方好感 key gates the selected script"
    );
    assert!(
        execute(100).contains("看你焦急的眼神就知道"),
        "both exact client friend values let the original task dialogue continue"
    );
}
#[test]
fn selected_teammate_state_query_family_matches_all_43_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let client_functions =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Function.cpp"))
            .expect("selected Windows client task hosts");
    let server_functions = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameFunc.cpp"),
    )
    .expect("selected Windows server task hosts");
    for host in ["GetFriendFavor", "GetTeamFriendFavor"] {
        assert!(
            client_functions
                .contains(&format!(r#"GpScript->RegFunc("{host}", GmFunc{host});"#)),
            "selected client no longer registers {host}"
        );
        assert!(
            server_functions
                .contains(&format!(r#"GmScript->RegFunc("{host}", GmFunc{host});"#)),
            "selected server no longer registers {host}"
        );
    }
    for host in [
        "GetTeamItem",
        "GetTeamKillNum",
        "GetTeamTaskVar",
        "GetTeamTaskLog",
    ] {
        assert!(
            server_functions
                .contains(&format!(r#"GmScript->RegFunc("{host}", GmFunc{host});"#)),
            "selected server no longer registers {host}"
        );
    }
    for needle in [
        r#"GetInteger(Mpc->m_Name, "好感", 0, &Favor)"#,
        r#"GetInteger(Mpc->m_Name, "对方好感", 0, &Favor)"#,
    ] {
        assert!(
            client_functions.contains(needle),
            "selected client friend query lost {needle}"
        );
    }
    for needle in [
        r#"GmSpc->m_TaskVar.GetInt("好友列表", Mpc->m_Name, 0)"#,
        r#"Mpc->m_TaskVar.GetInt("好友列表", GmSpc->m_Name, 0)"#,
        r#"Mpc->m_TaskVar.GetInteger("任务变量", Name, 0, &Value)"#,
        r#"Mpc->m_TaskVar.GetInteger("任务记录", Name, 0, &Value)"#,
        r#"Mpc->m_TaskVar.GetInt("杀怪记录", Name, 0)"#,
        "MainForm->FindCarryItem(Mpc, Name, Num)",
        "Num = Item->m_Num;",
    ] {
        assert!(
            server_functions.contains(needle),
            "selected server teammate state query lost {needle}"
        );
    }
    let server_main = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows server player helpers");
    for needle in [
        "KsItem* __fastcall TMainForm::FindCarryItem",
        "Spc->m_CarryItem.GetHead()",
        "strcmp(Item->m_DispName, Name) == 0 && Item->m_Num >= Num",
        "Item->IsOutOfDate() == false",
        "p->SpcFavor = p->Favor;",
    ] {
        assert!(
            server_main.contains(needle),
            "selected server cross-owner projection lost {needle}"
        );
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = [
        "GetFriendFavor",
        "GetTeamFriendFavor",
        "GetTeamItem",
        "GetTeamTaskVar",
        "GetTeamTaskLog",
    ];
    let mut calls = HashMap::<(&str, &str), (usize, HashSet<&str>)>::new();
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if !selected.contains(&instruction.host_name.as_str()) {
                continue;
            }
            assert!(
                instruction.source_vm_reachable,
                "all selected teammate state calls must be source reachable"
            );
            match instruction.host_name.as_str() {
                "GetTeamItem" => {
                    assert_eq!(instruction.arguments.len(), 3);
                    assert!(instruction.arguments[0].string().is_some());
                    assert!(instruction.arguments[1].integer().is_some());
                    assert!(instruction.arguments[2].variable().is_some());
                }
                _ => {
                    assert_eq!(instruction.arguments.len(), 1);
                    assert!(instruction.arguments[0].variable().is_some());
                }
            }
            let entry = calls
                .entry((instruction.host_name.as_str(), script.runtime.as_str()))
                .or_insert_with(|| (0, HashSet::new()));
            entry.0 += 1;
            entry.1.insert(script.virtual_path.as_str());
        }
    }
    let stats = calls
        .into_iter()
        .map(|(key, (count, paths))| (key, (count, paths.len())))
        .collect::<HashMap<_, _>>();
    assert_eq!(
        stats,
        HashMap::from([
            (("GetFriendFavor", "client"), (2, 2)),
            (("GetFriendFavor", "server"), (1, 1)),
            (("GetTeamFriendFavor", "client"), (1, 1)),
            (("GetTeamItem", "server"), (5, 3)),
            (("GetTeamTaskVar", "server"), (8, 6)),
            (("GetTeamTaskLog", "server"), (26, 18)),
        ])
    );
    assert_eq!(stats.values().map(|(count, _)| count).sum::<usize>(), 43);
    assert!(!stats.contains_key(&("GetTeamFriendFavor", "server")));
    assert!(!stats.contains_key(&("GetTeamKillNum", "server")));
}
#[test]
fn selected_server_teammate_mutation_family_matches_all_230_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let client_functions =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Function.cpp"))
            .expect("selected Windows client task hosts");
    let server_functions = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameFunc.cpp"),
    )
    .expect("selected Windows server task hosts");
    for host in ["SetTeamVar", "AddTeamLog", "SetTeamLog", "DeleTeamTaskLog"] {
        assert!(
            server_functions
                .contains(&format!(r#"GmScript->RegFunc("{host}", GmFunc{host});"#)),
            "selected server no longer registers {host}"
        );
    }
    assert!(
        client_functions.contains(r#"GpScript->RegFunc("SetTeamVar", GmFuncSetTeamVar);"#,),
        "selected client no longer registers its distinct SetTeamVar packet host"
    );
    for needle in [
        r#"Mpc->m_TaskVar.SetInteger("任务变量", Name, Value);"#,
        r#"Mpc->m_TaskVar.GetInt("任务记录", Name, 0) == 0"#,
        r#"Mpc->m_TaskVar.SetInteger("任务记录", Name, Value);"#,
        r#"Mpc->m_TaskVar.EraseKey("任务记录", Name);"#,
        r#"MainForm->SendSpcCommand(Mpc, "增加任务", Name);"#,
        r#"MainForm->SendSpcCommand(Mpc, "删除任务", Name);"#,
    ] {
        assert!(
            server_functions.contains(needle),
            "selected server teammate mutation lost {needle}"
        );
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = ["SetTeamVar", "AddTeamLog", "SetTeamLog", "DeleTeamTaskLog"];
    let mut calls = HashMap::<(&str, &str), (usize, HashSet<&str>)>::new();
    let mut unreachable = Vec::new();
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if !selected.contains(&instruction.host_name.as_str()) {
                continue;
            }
            let expected_arguments = match instruction.host_name.as_str() {
                "SetTeamVar" | "SetTeamLog" => 2,
                "AddTeamLog" | "DeleTeamTaskLog" => 1,
                _ => unreachable!(),
            };
            assert_eq!(instruction.arguments.len(), expected_arguments);
            assert!(instruction.arguments[0].variable().is_some());
            if expected_arguments == 2 {
                assert!(instruction.arguments[1].integer().is_some());
            }
            if !instruction.source_vm_reachable {
                unreachable.push((
                    script.runtime.as_str(),
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.raw.as_str(),
                ));
                continue;
            }
            let entry = calls
                .entry((instruction.host_name.as_str(), script.runtime.as_str()))
                .or_insert_with(|| (0, HashSet::new()));
            entry.0 += 1;
            entry.1.insert(script.virtual_path.as_str());
        }
    }
    let stats = calls
        .into_iter()
        .map(|(key, (count, paths))| (key, (count, paths.len())))
        .collect::<HashMap<_, _>>();
    assert_eq!(
        stats,
        HashMap::from([
            (("SetTeamVar", "client"), (3, 2)),
            (("SetTeamVar", "server"), (108, 47)),
            (("AddTeamLog", "server"), (47, 45)),
            (("SetTeamLog", "server"), (58, 48)),
            (("DeleTeamTaskLog", "server"), (17, 2)),
        ])
    );
    assert_eq!(
        stats
            .iter()
            .filter(|((_, runtime), _)| *runtime == "server")
            .map(|(_, (count, _))| count)
            .sum::<usize>(),
        230
    );
    assert_eq!(
        unreachable,
        [
            (
                "server",
                r"\Task\旅行任务\幻翼奇石奖励.txt",
                29,
                "SetTeamVar($幻翼奇石,2)",
            ),
            (
                "server",
                r"\Task\旅行任务\涉险求药奖励.txt",
                40,
                "SetTeamLog($寻药归元,3)",
            ),
        ],
        "the compiler must retain but never execute the two post-truncation calls"
    );
}
#[test]
fn selected_server_get_team_level_surface_is_exactly_nine_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let game_functions = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameFunc.cpp"),
    )
    .expect("selected Windows server task hosts");
    assert!(
        game_functions.contains(r#"GmScript->RegFunc("GetTeamLevel", GmFuncGetTeamLevel);"#),
        "selected server must register GetTeamLevel"
    );
    let function_start = game_functions
        .find("void GmFuncGetTeamLevel()")
        .expect("source GetTeamLevel host");
    let function_end = game_functions[function_start..]
        .find("//*****************************************************************************")
        .map(|offset| function_start + offset)
        .expect("source GetTeamLevel boundary");
    let function = &game_functions[function_start..function_end];
    let ordered = [
        "int Level = 0;",
        "KsSpc* Mpc = MainForm->GetTeamMember(GmSpc);",
        "if (Mpc)",
        "Level = Mpc->m_Level;",
        "GmScript->GetParamVar(Name);",
        "GmScript->m_VarList.SetInteger(Name, Level);",
    ]
    .map(|needle| function.find(needle).expect("source team-level step"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "selected GetTeamLevel lookup/read/scan/write order changed"
    );

    let game_main = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows team-member lookup");
    let lookup_start = game_main
        .find("KsSpc* __fastcall TMainForm::GetTeamMember(KsSpc* Spc)")
        .expect("source GetTeamMember");
    let lookup_end = game_main[lookup_start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| lookup_start + offset)
        .expect("source GetTeamMember boundary");
    let lookup = &game_main[lookup_start..lookup_end];
    let lookup_order = [
        "if (!Spc->m_Team || !Spc->m_Map)",
        "if (Spc->m_Team->m_Member.GetCount() != 2)",
        "KmNameNode* Node = (KmNameNode*)Spc->m_Team->m_Member.GetHead();",
        "while (Node)",
        "strcmp(Node->m_Name, Spc->m_Name) != 0",
        "Spc->m_Map->m_SpcList.FindName(Node->m_Name)",
        "Node = (KmNameNode*)Node->GetNext();",
    ]
    .map(|needle| lookup.find(needle).expect("source team-member lookup step"));
    assert!(
        lookup_order.windows(2).all(|pair| pair[0] < pair[1]),
        "selected GetTeamMember exact-two roster traversal changed"
    );
    assert_eq!(lookup.matches("return NULL;").count(), 3);
    assert!(
        lookup.rfind("return NULL;").unwrap() > *lookup_order.last().unwrap(),
        "selected GetTeamMember must return null after exhausting the roster"
    );

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = HashMap::<&str, Vec<(u32, &str)>>::new();
    let mut client_calls = Vec::new();
    let mut unreachable = Vec::new();
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if instruction.host_name != "GetTeamLevel" {
                continue;
            }
            if !instruction.source_vm_reachable {
                unreachable.push((script.virtual_path.as_str(), instruction.source_line));
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            if script.runtime == "client" {
                client_calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.arguments[0]
                        .variable()
                        .expect("client team-level result variable"),
                ));
                continue;
            }
            assert_eq!(script.runtime, "server");
            calls
                .entry(script.virtual_path.as_str())
                .or_default()
                .push((
                    instruction.source_line,
                    instruction.arguments[0]
                        .variable()
                        .expect("team-level result variable"),
                ));
        }
    }
    assert_eq!(
        calls,
        HashMap::from([
            (r"\Task\师徒\出师.txt", vec![(32, "TL")]),
            (
                r"\Task\活动\删除\张诚\饺子贺新春奖励.txt",
                vec![(30, "队友等级"), (56, "队友等级")],
            ),
            (
                r"\Task\活动\删除\鞭炮辞旧岁\做元宵奖励.txt",
                vec![(121, "队友等级")],
            ),
            (
                r"\Task\活动\删除\鞭炮辞旧岁\礼花奖励.txt",
                vec![(122, "队友等级")],
            ),
            (
                r"\Task\活动\删除\鞭炮辞旧岁\鞭炮奖励.txt",
                vec![(122, "队友等级")],
            ),
            (
                r"\Task\活动\百草堂奖励.txt",
                vec![(768, "tl"), (783, "tl"), (798, "tl")],
            ),
        ])
    );
    assert_eq!(calls.values().map(Vec::len).sum::<usize>(), 9);
    assert_eq!(
        client_calls,
        [
            (r"\Talk\杭州城\鞭炮摊贩.txt", 154, "队友等级"),
            (r"\Talk\杭州城\鞭炮摊贩.txt", 309, "队友等级"),
        ]
    );
    assert!(unreachable.is_empty());
}
#[test]
fn selected_teammate_scalar_family_matches_both_registries_and_all_280_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let client_functions =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Function.cpp"))
            .expect("selected Windows client task hosts");
    let server_functions = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameFunc.cpp"),
    )
    .expect("selected Windows server task hosts");
    for host in [
        "GetTeamNum",
        "GetTeamSex",
        "GetTeamLevel",
        "GetTeamClassLevel",
        "GetTeamProfession",
        "GetTeamPartner",
    ] {
        assert!(
            client_functions
                .contains(&format!(r#"GpScript->RegFunc("{host}", GmFunc{host});"#)),
            "selected client no longer registers {host}"
        );
    }
    for host in [
        "GetTeamNum",
        "GetTeamSex",
        "GetTeamLevel",
        "GetTeamClassLevel",
        "GetTeamFavor",
        "GetTeamFame",
        "GetTeamPartner",
    ] {
        assert!(
            server_functions
                .contains(&format!(r#"GmScript->RegFunc("{host}", GmFunc{host});"#)),
            "selected server no longer registers {host}"
        );
    }

    let client_team =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Team.cpp"))
            .expect("selected Windows client team lookup");
    for needle in [
        "KmMpc* KmTeam::GetTeamMember()",
        "GpSpc->m_TeamList.GetCount() != 2",
        "GpSpc->m_TeamList.GetHead()",
        "strcmp(Node->m_Name, GpSpc->m_Name) != 0",
        "GpMap->m_MpcList.FindName(Node->m_Name)",
    ] {
        assert!(
            client_team.contains(needle),
            "selected client team lookup lost {needle}"
        );
    }
    let server_main = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows server team lookup");
    for needle in [
        "KsSpc* __fastcall TMainForm::GetTeamMember(KsSpc* Spc)",
        "if (!Spc->m_Team || !Spc->m_Map)",
        "Spc->m_Team->m_Member.GetCount() != 2",
        "Spc->m_Team->m_Member.GetHead()",
        "strcmp(Node->m_Name, Spc->m_Name) != 0",
        "Spc->m_Map->m_SpcList.FindName(Node->m_Name)",
    ] {
        assert!(
            server_main.contains(needle),
            "selected server team lookup lost {needle}"
        );
    }
    for needle in [
        "Gender = Mpc->m_Sex;",
        "Favor = Mpc->m_Favor;",
        "Favor = Mpc->m_Class;",
        "Level = Mpc->m_Level;",
        "Fame = Mpc->m_Fame;",
        "TeamNum = GmSpc->m_Team->m_Member.GetCount();",
        "strcmp(Mpc->m_Partner, GmSpc->m_Name) == 0",
        "strcmp(GmSpc->m_Partner, Mpc->m_Name) == 0",
    ] {
        assert!(
            server_functions.contains(needle),
            "selected server teammate scalar contract lost {needle}"
        );
    }
    for needle in [
        "if (GpTeam->GetTeamMember())",
        "Gender = Mpc->m_Sex;",
        "Level = Mpc->m_Level;",
        "Pro = Mpc->m_Profession;",
        "Level = Mpc->m_Class;",
        "strcmp(GpSpc->m_Partner, Mpc->m_Name) == 0",
    ] {
        assert!(
            client_functions.contains(needle),
            "selected client teammate scalar contract lost {needle}"
        );
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = [
        "GetTeamNum",
        "GetTeamSex",
        "GetTeamLevel",
        "GetTeamPartner",
        "GetTeamClassLevel",
        "GetTeamFavor",
        "GetTeamFame",
    ];
    let mut calls = HashMap::<(&str, &str), (usize, HashSet<&str>)>::new();
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if !selected.contains(&instruction.host_name.as_str()) {
                continue;
            }
            assert!(
                instruction.source_vm_reachable,
                "all selected teammate scalar calls must be source reachable"
            );
            assert_eq!(instruction.arguments.len(), 1);
            assert!(
                instruction.arguments[0].variable().is_some(),
                "{}:{} has a non-variable teammate result",
                script.virtual_path,
                instruction.source_line
            );
            let entry = calls
                .entry((instruction.host_name.as_str(), script.runtime.as_str()))
                .or_insert_with(|| (0, HashSet::new()));
            entry.0 += 1;
            entry.1.insert(script.virtual_path.as_str());
        }
    }
    let stats = calls
        .into_iter()
        .map(|(key, (count, paths))| (key, (count, paths.len())))
        .collect::<HashMap<_, _>>();
    assert_eq!(
        stats,
        HashMap::from([
            (("GetTeamNum", "client"), (35, 35)),
            (("GetTeamNum", "server"), (162, 145)),
            (("GetTeamSex", "client"), (10, 10)),
            (("GetTeamSex", "server"), (4, 4)),
            (("GetTeamLevel", "server"), (9, 6)),
            (("GetTeamLevel", "client"), (2, 1)),
            (("GetTeamPartner", "client"), (25, 25)),
            (("GetTeamPartner", "server"), (20, 20)),
            (("GetTeamClassLevel", "server"), (1, 1)),
            (("GetTeamFavor", "server"), (6, 6)),
            (("GetTeamFame", "server"), (6, 5)),
        ])
    );
    assert_eq!(stats.values().map(|(count, _)| count).sum::<usize>(), 280);
    assert!(
        ir.client_scripts
            .iter()
            .chain(&ir.server_scripts)
            .flat_map(|script| &script.instructions)
            .all(|instruction| instruction.host_name != "GetTeamProfession"),
        "selected corpus unexpectedly gained a GetTeamProfession call"
    );
}
#[test]
fn set_map_pk_stages_source_resolution_and_same_advance_reads() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut small = crate::world::MapInstance::new("小比武场".into());
    small.pk_mode = 1;
    let mut arena = crate::world::MapInstance::new("比武场".into());
    arena.pk_mode = 1;
    let maps = HashMap::from([("小比武场".into(), small), ("比武场".into(), arena)]);
    let mut player = PlayerState {
        map: "小比武场".into(),
        x: 1_000,
        y: 1_000,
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

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetMapPk",
        vec![
            argument("string", "小比武场", serde_json::json!("小比武场")),
            argument("integer", "4", serde_json::json!(4)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetMapPk",
        vec![argument("variable", "staged_mode", serde_json::Value::Null)],
    );
    invoke_player_host(&mut host, &mut variables, "SaveFixedMap", vec![]);
    invoke_player_host(
        &mut host,
        &mut variables,
        "SetMapPk",
        vec![
            argument("string", r"\比武场.map", serde_json::json!(r"\比武场.map")),
            argument("integer", "3", serde_json::json!(3)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "SetMapPk",
        vec![
            argument("string", "不存在", serde_json::json!("不存在")),
            argument("integer", "0", serde_json::json!(0)),
        ],
    );
    // UpdateMapPkMode broadcasts even when an identical value is staged.
    invoke_player_host(
        &mut host,
        &mut variables,
        "SetMapPk",
        vec![
            argument("string", "小比武场", serde_json::json!("小比武场")),
            argument("integer", "4", serde_json::json!(4)),
        ],
    );

    assert_eq!(variables["staged_mode"], 4);
    assert!(host.player.fixed_map.is_empty());
    assert_eq!(
        host.effects.system_messages,
        ["当前地图不能定位"],
        "SaveFixedMap observes the staged shared mode",
    );
    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::SetMapPk {
                map_id: "小比武场".into(),
                pk_mode: 4,
            },
            TaskWorldAction::SetMapPk {
                map_id: "比武场".into(),
                pk_mode: 3,
            },
            TaskWorldAction::SetMapPk {
                map_id: "小比武场".into(),
                pk_mode: 4,
            },
        ]
    );
    assert_eq!(maps["小比武场"].pk_mode, 1);
    assert_eq!(maps["比武场"].pk_mode, 1);
    assert!(!host.mutated);
}
#[test]
fn selected_set_map_pk_surface_pins_all_and_reachable_source_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut all = Vec::new();
    let mut reachable = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.host_name != "SetMapPk" {
                continue;
            }
            assert_eq!(instruction.op, "host_call");
            assert_eq!(instruction.arguments.len(), 2);
            assert_eq!(instruction.arguments[0].kind, "string");
            assert_eq!(instruction.arguments[1].kind, "integer");
            let map_query = instruction.arguments[0]
                .string()
                .expect("SetMapPk source map string");
            let pk_mode = instruction.arguments[1]
                .integer()
                .expect("SetMapPk source integer");
            let row = (
                script.virtual_path.as_str(),
                instruction.source_line,
                instruction.raw.as_str(),
                map_query,
                pk_mode,
            );
            all.push(row);
            if instruction.source_vm_reachable {
                assert!(
                    portals.resolve_loaded_map_name(map_query).is_some(),
                    "{}:{} unresolved map query {map_query:?}",
                    script.virtual_path,
                    instruction.source_line,
                );
                reachable.push(row);
            }
        }
    }

    assert_eq!(all.len(), 15);
    assert_eq!(
        reachable,
        [
            (
                r"\Task\活动\个人比武奖励.txt",
                213,
                r#"SetMapPk("小比武场",0)"#,
                "小比武场",
                0,
            ),
            (
                r"\Task\活动\删除\自动运行\自动运行脚本.txt",
                171,
                r#"SetMapPk("\比武场.map",3)"#,
                r"\比武场.map",
                3,
            ),
            (
                r"\Task\活动\删除\自动运行\自动运行脚本.txt",
                180,
                r#"SetMapPk("\比武场.map",0)"#,
                r"\比武场.map",
                0,
            ),
            (
                r"\Task\自动运行\原始文件\每分钟脚本.txt",
                245,
                r#"SetMapPk("小比武场",0)"#,
                "小比武场",
                0,
            ),
            (
                r"\Task\自动运行\原始文件\每分钟脚本.txt",
                269,
                r#"SetMapPk("小比武场",4)"#,
                "小比武场",
                4,
            ),
            (
                r"\Task\自动运行\原始文件\每分钟脚本.txt",
                283,
                r#"SetMapPk("小比武场",4)"#,
                "小比武场",
                4,
            ),
            (
                r"\Task\自动运行\原始文件\每分钟脚本.txt",
                298,
                r#"SetMapPk("小比武场",4)"#,
                "小比武场",
                4,
            ),
            (
                r"\Task\自动运行\原始文件\每分钟脚本.txt",
                345,
                r#"SetMapPk("\比武场.map",3)"#,
                r"\比武场.map",
                3,
            ),
            (
                r"\Task\自动运行\原始文件\每分钟脚本.txt",
                354,
                r#"SetMapPk("\比武场.map",0)"#,
                r"\比武场.map",
                0,
            ),
            (
                r"\Task\自动运行\每分钟脚本.txt",
                228,
                r#"SetMapPk("小比武场",0)"#,
                "小比武场",
                0,
            ),
            (
                r"\Task\自动运行\每分钟脚本.txt",
                252,
                r#"SetMapPk("小比武场",4)"#,
                "小比武场",
                4,
            ),
            (
                r"\Task\自动运行\每分钟脚本.txt",
                266,
                r#"SetMapPk("小比武场",4)"#,
                "小比武场",
                4,
            ),
            (
                r"\Task\自动运行\每分钟脚本.txt",
                281,
                r#"SetMapPk("小比武场",4)"#,
                "小比武场",
                4,
            ),
            (
                r"\Task\自动运行\每分钟脚本.txt",
                328,
                r#"SetMapPk("\比武场.map",3)"#,
                r"\比武场.map",
                3,
            ),
            (
                r"\Task\自动运行\每分钟脚本.txt",
                337,
                r#"SetMapPk("\比武场.map",0)"#,
                r"\比武场.map",
                0,
            ),
        ]
    );
    assert_eq!(
        reachable
            .iter()
            .fold(HashMap::<i64, usize>::new(), |mut counts, row| {
                *counts.entry(row.4).or_default() += 1;
                counts
            }),
        HashMap::from([(0, 6), (3, 3), (4, 6)])
    );
}
#[test]
fn random_spc_pos_uses_source_grid_city_pk_and_facing_rules() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let passability = crate::passability::PassabilityMap::load(&data);
    let mut hangzhou = crate::world::MapInstance::new("杭州城".into());
    hangzhou.pk_mode = 1;
    let maps = HashMap::from([("杭州城".into(), hangzhou)]);
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 6_500,
        y: 8_400,
        move_direction: 7,
        move_running: true,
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

    invoke_player_host(&mut host, &mut variables, "RandomSpcPos", Vec::new());

    assert!(host.mutated);
    assert!(host.effects.travel_changed);
    assert!(host.effects.state_changed);
    assert!(host.effects.system_messages.is_empty());
    assert_eq!(host.player.map, "杭州城");
    assert_eq!(host.player.x % crate::passability::CELL_WIDTH, 32);
    assert_eq!(host.player.y % crate::passability::CELL_HEIGHT, 16);
    assert!(host.player.move_direction <= 7);
    assert!(!host.player.move_running);
    assert!(passability.is_passable("杭州城", host.player.x, host.player.y, false,));
    assert!(!passability.source_city_contains("杭州城", host.player.x, host.player.y,));
}
