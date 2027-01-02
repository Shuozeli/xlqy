#![cfg(test)]

use super::*;

#[test]
fn source_group_name_checks_match_windows_order_and_messages() {
    let mut player = PlayerState::default();
    assert_eq!(
        source_group_name_error("甲", &player, None).as_deref(),
        Some("帮派名称太短")
    );
    assert_eq!(source_group_name_error("abcdef", &player, None), None);
    assert_eq!(
        source_group_name_error("甲乙丙丁戊己", &player, None).as_deref(),
        Some("帮派名称太长")
    );
    player.guild_name = "旧帮".into();
    assert_eq!(
        source_group_name_error("新帮派", &player, None).as_deref(),
        Some("你已经在帮派里了")
    );
}
#[test]
fn source_group_name_rejects_invalid_and_duplicate_but_not_abuse_terms() {
    let player = PlayerState::default();
    let mut snapshot = crate::world::SourceConnectionSnapshot::default();
    snapshot.guilds.insert(
        "甲乙".into(),
        crate::guild::SourceGuildSnapshot {
            name: "甲乙".into(),
            ..Default::default()
        },
    );
    assert_eq!(
        source_group_name_error("测试帮", &player, Some(&snapshot)),
        None
    );
    assert_eq!(
        source_group_name_error("甲 乙丙", &player, Some(&snapshot)).as_deref(),
        Some("帮派名称不合法")
    );
    assert_eq!(
        source_group_name_error("甲乙", &player, Some(&snapshot)).as_deref(),
        Some("帮派名称已经存在")
    );
}
#[test]
fn buy_item_award_consumes_cash_units_once() {
    let mut player = PlayerState::default();
    player.source_cash_award_units = 3;
    let before_exp = player.exp;
    let before_numen = player.numen;
    assert!(apply_source_buy_item_award(&mut player, 100, 10, 0));
    assert_eq!(player.source_cash_award_units, 0);
    assert_eq!(player.exp, before_exp + 300);
    assert_eq!(player.numen, before_numen + 30);
    assert!(!apply_source_buy_item_award(&mut player, 100, 10, 0));
    assert_eq!(player.exp, before_exp + 300);
    assert_eq!(player.numen, before_numen + 30);
}
#[test]
fn pet_combination_queries_use_first_craft_item_and_preserve_empty_results() {
    let mut player = PlayerState::default();
    let mut item = xlqy3_shared::models::ItemSlot::default();
    item.kind = 8;
    item.pet_level = 7;
    item.pet_faith = 123;
    player.inventory.craft[0] = Some(item);
    let mut host = PlayerTaskHost::new(&mut player);
    let mut faith = row("host_call", 1);
    faith.host_name = "GetPetFaith".into();
    faith.arguments = vec![argument("variable", "faith", serde_json::json!(null))];
    let mut variables = HashMap::new();
    host.invoke_maps(&faith, &mut variables, &mut HashMap::new())
        .unwrap();
    assert_eq!(variables.get("faith"), Some(&123));

    let mut cmp = row("host_call", 2);
    cmp.host_name = "CmpPetLevel".into();
    cmp.arguments = vec![argument("variable", "delta", serde_json::json!(null))];
    host.invoke_maps(&cmp, &mut variables, &mut HashMap::new())
        .unwrap();
    assert_eq!(variables.get("delta"), Some(&-6));

    host.player.inventory.craft[0] = None;
    let mut missing = row("host_call", 3);
    missing.host_name = "GetPetLevel".into();
    missing.arguments = vec![argument("variable", "level", serde_json::json!(null))];
    variables.insert("level".into(), 77);
    host.invoke_maps(&missing, &mut variables, &mut HashMap::new())
        .unwrap();
    assert_eq!(variables.get("level"), Some(&77));
}
#[test]
fn selected_reset_allowlist_is_exact_hash_pinned_and_path_free() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("selected task IR");
    assert_eq!(catalogue.reset_capability_count(), 367);

    let (capability, script) = catalogue
        .reset_script_for_task("【八仙】八仙元神")
        .expect("exact 八仙 reset capability");
    assert_eq!(
        capability.capability_id,
        "task-reset:3f8345c876bb26565988c4a4"
    );
    assert_eq!(
        capability.source.sha256,
        "198b44fbaa7925a43b08022cd5fe3518190de447142ad5eb3d28deb43b2436a9"
    );
    assert_eq!(script.id, "task\\删除任务\\【八仙】八仙元神.txt");
    assert_eq!(capability.delete_task_log_call_count, 21);
    assert_eq!(capability.source, script.source);

    assert!(catalogue
        .reset_script_for_task("【八仙】八仙元神 ")
        .is_none());
    assert!(catalogue
        .reset_script_for_task("task\\删除任务\\【八仙】八仙元神.txt")
        .is_none());
    // The selected definition carries a trailing space while the reset
    // basename does not, so neither spelling is an exact joined route.
    assert!(catalogue.reset_script_for_task("青炔火玉 ").is_none());
    assert!(catalogue.reset_script_for_task("青炔火玉").is_none());
}
#[test]
fn production_ir_contains_every_resolved_server_handoff_target() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("selected task IR");

    for script in catalogue
        .client_scripts
        .iter()
        .chain(&catalogue.server_scripts)
    {
        for instruction in &script.instructions {
            if instruction.op == "script_handoff"
                && instruction.target_runtime == "server"
                && instruction.resolution == "resolved"
            {
                assert!(
                    catalogue.script(&instruction.normalized_target).is_some(),
                    "resolved handoff {}:{} points at absent server IR '{}'",
                    script.virtual_path,
                    instruction.source_line,
                    instruction.normalized_target
                );
            }
        }
    }

    assert!(catalogue
        .script("trap\\华东\\杭州城\\新手\\严老汉.txt")
        .is_some());

    let pest_control = catalogue
        .script("task\\杭州城\\消灭害虫.txt")
        .expect("pest-control server task");
    assert_eq!(
        source_task_context(pest_control).as_deref(),
        Some("【启缘篇】消灭害虫")
    );
    assert_eq!(
        source_script_name(pest_control).as_deref(),
        Some("消灭害虫")
    );
}
#[test]
fn add_exp_at_the_stage_cap_announces_the_conversion_and_projects_minted_numen() {
    // Arrange: a 三飞 player at its level-90 cap, 1,000 EXP short of the
    // next 满级经验转元神 元神.
    let mut player = PlayerState {
        level: 90,
        asc_class: xlqy3_shared::models::AscClass::Third,
        ..PlayerState::default()
    };
    player.welfare.cap_exp_remainder = 99_000;
    let mut host = PlayerTaskHost::new(&mut player);
    let mut variables = HashMap::new();

    // Act
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddExp",
        vec![argument("integer", "3000", serde_json::Value::from(3_000))],
    );

    // Assert: the SYSTEM line names the award and the carried remainder,
    // and the minted 元神 reaches the client (S2cAttrUpdate) so its
    // 你得到了N元神 line follows.
    assert_eq!(
        host.effects.system_messages,
        ["等级已达上限，3000经验转为元神储备（2000/100000）"]
    );
    assert!(host.effects.attributes_changed);
    assert!(host.effects.state_changed);
    drop(host);
    assert_eq!(
        (player.exp, player.numen, player.welfare.cap_exp_remainder),
        (0, 1, 2_000)
    );
}
#[test]
fn add_exp_below_the_stage_cap_adds_no_conversion_line() {
    // Arrange
    let mut player = PlayerState {
        level: 80,
        asc_class: xlqy3_shared::models::AscClass::Third,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut player);
    let mut variables = HashMap::new();

    // Act
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddExp",
        vec![argument("integer", "3000", serde_json::Value::from(3_000))],
    );

    // Assert: the client derives 你得到了3000经验 from the EXP delta.
    assert!(host.effects.system_messages.is_empty());
    drop(host);
    assert_eq!(player.exp, 3_000);
}
#[test]
fn selected_guild_query_surface_is_exact_hash_pinned_and_reachable() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("selected task IR");
    let expected = [
        (
            r"\Task\活动\战魔侍卫.txt",
            "cd6b900f0921d40de4f0bdcc53bdffe5183187cd361c52179628846fb535143d",
            23,
            "GetSpcGroup",
        ),
        (
            r"\Task\活动\战魔元帅.txt",
            "cc25a08e43493a23694eb24fd7f7c3ae0d5c341f78ed36152d835b1eb0165ecb",
            21,
            "GetSpcGroup",
        ),
        (
            r"\Task\活动\战魔先锋.txt",
            "e951f8a0883aa6f9d6250647f46620643583eb676ed945f62ba399defa057f66",
            24,
            "GetSpcGroup",
        ),
        (
            r"\Task\活动\战魔将军.txt",
            "7d17c501ccdef681a810d1476f4f8c1fbe5d2696bf5cb7b89db408b56876ebb3",
            20,
            "GetSpcGroup",
        ),
        (
            r"\Task\活动\删除\名人堂\帮主名人堂.txt",
            "2b8a251d007833926228b1abe5c5c8bbe2fbec13077ddb34f3a1a44bea4b330e",
            14,
            "CompPlace",
        ),
    ];

    for (path, hash, line, host_name) in expected {
        let script = ir
            .server_scripts
            .iter()
            .find(|script| script.virtual_path == path)
            .unwrap_or_else(|| panic!("selected guild script {path}"));
        assert_eq!(script.source.sha256, hash);
        let calls = script
            .instructions
            .iter()
            .filter(|instruction| {
                instruction.source_vm_reachable
                    && instruction.host_name == host_name
                    && instruction.source_line == line
            })
            .collect::<Vec<_>>();
        assert_eq!(calls.len(), 1, "{path}:{line} {host_name}");
        let call = calls[0];
        if host_name == "GetSpcGroup" {
            assert_eq!(call.arguments.len(), 1);
            assert_eq!(call.arguments[0].variable(), Some("P"));
        } else {
            assert_eq!(call.arguments.len(), 2);
            assert_eq!(call.arguments[0].string(), Some("帮主"));
            assert_eq!(call.arguments[1].variable(), Some("Temp"));
            assert_eq!(call.raw, r#"CompPlace("帮主",$Temp)"#);
        }
    }
}
#[test]
fn source_guild_lookup_retains_exact_per_execution_identity_and_subject() {
    let mut online = source_connections(2, Vec::new());
    online.guilds.insert(
        "青云会".into(),
        source_guild("青云会", "甲", &[("甲", "帮主")]),
    );
    online.guilds.insert(
        "白鹤盟".into(),
        source_guild("白鹤盟", "乙", &[("乙", "帮主")]),
    );

    let mut first = PlayerState {
        name: "甲".into(),
        guild_name: "青云会".into(),
        guild_place: "帮主".into(),
        ..PlayerState::default()
    };
    let mut second = PlayerState {
        name: "乙".into(),
        guild_name: "白鹤盟".into(),
        guild_place: "帮主".into(),
        ..PlayerState::default()
    };
    let mut first_variables = HashMap::new();
    let mut second_variables = HashMap::new();
    let mut first_host = PlayerTaskHost::new(&mut first);
    first_host.online_players = Some(&online);
    invoke_player_host(
        &mut first_host,
        &mut first_variables,
        "GetSpcGroup",
        vec![argument("variable", "P", serde_json::Value::Null)],
    );
    assert_eq!(first_variables["P"], 1);
    assert_eq!(first_host.script_guild_name.as_deref(), Some("青云会"));
    assert_eq!(first_host.script_actor_name, "青云会");
    assert!(!first_host.mutated);

    let mut second_host = PlayerTaskHost::new(&mut second);
    second_host.online_players = Some(&online);
    invoke_player_host(
        &mut second_host,
        &mut second_variables,
        "GetSpcGroup",
        vec![argument("variable", "P", serde_json::Value::Null)],
    );
    assert_eq!(second_variables["P"], 1);
    assert_eq!(second_host.script_guild_name.as_deref(), Some("白鹤盟"));
    assert_eq!(second_host.script_actor_name, "白鹤盟");
    assert_eq!(
        first_host.script_guild_name.as_deref(),
        Some("青云会"),
        "another execution must not overwrite the retained guild"
    );

    invoke_player_host(
        &mut first_host,
        &mut first_variables,
        "SendMsgToWorld",
        vec![argument(
            "string",
            "%s赢得战魔挑战",
            serde_json::Value::String("%s赢得战魔挑战".into()),
        )],
    );
    invoke_player_host(
        &mut first_host,
        &mut first_variables,
        "MsgLog",
        vec![
            argument(
                "string",
                "帮派奖励",
                serde_json::Value::String("帮派奖励".into()),
            ),
            argument(
                "string",
                "战魔奖励",
                serde_json::Value::String("战魔奖励".into()),
            ),
        ],
    );
    assert!(matches!(
        &first_host.world_actions[0],
        TaskWorldAction::WorldMessage { text, kind: xlqy3_shared::models::SystemLineKind::Celebration }
            if text == "青云会赢得战魔挑战"
    ));
    assert!(matches!(
        &first_host.world_actions[1],
        TaskWorldAction::AuditLog {
            category,
            actor,
            text,
        } if category == "帮派奖励" && actor == "青云会" && text == "战魔奖励"
    ));

    first_host.player.guild_name = "不存在".into();
    invoke_player_host(
        &mut first_host,
        &mut first_variables,
        "GetSpcGroup",
        vec![argument("variable", "Missing", serde_json::Value::Null)],
    );
    assert_eq!(first_variables["Missing"], 0);
    assert_eq!(first_host.script_guild_name, None);
    assert_eq!(
        first_host.script_actor_name, "青云会",
        "failed lookup clears GmGroup but leaves KmScript::m_SpcName unchanged"
    );

    first_host.player.guild_name.clear();
    invoke_player_host(
        &mut first_host,
        &mut first_variables,
        "GetSpcGroup",
        vec![argument("variable", "Empty", serde_json::Value::Null)],
    );
    assert_eq!(first_variables["Empty"], 0);
    assert_eq!(first_host.script_guild_name, None);
    assert_eq!(first_host.script_actor_name, "青云会");
}
#[test]
fn source_guild_identity_survives_its_own_dialogue_yield_and_stays_session_local() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut lookup = row("host_call", 2);
    lookup.host_name = "GetSpcGroup".into();
    lookup.arguments = vec![argument("variable", "P", serde_json::Value::Null)];
    let mut dialogue = row("dialogue", 3);
    dialogue.id = "guild-yield".into();
    dialogue.text = "继续".into();
    let mut audit = row("host_call", 4);
    audit.host_name = "MsgLog".into();
    audit.arguments = vec![
        argument(
            "string",
            "帮派奖励",
            serde_json::Value::String("帮派奖励".into()),
        ),
        argument(
            "string",
            "继续执行",
            serde_json::Value::String("继续执行".into()),
        ),
    ];
    let mut script = fixture_script(vec![proc, lookup, dialogue, audit, row("end_proc", 5)]);
    script.runtime = "server".into();

    let mut online = source_connections(2, Vec::new());
    online.guilds.insert(
        "青云会".into(),
        source_guild("青云会", "甲", &[("甲", "帮主")]),
    );
    online.guilds.insert(
        "白鹤盟".into(),
        source_guild("白鹤盟", "乙", &[("乙", "帮主")]),
    );
    let mut first_player = PlayerState {
        name: "甲".into(),
        guild_name: "青云会".into(),
        guild_place: "帮主".into(),
        ..PlayerState::default()
    };
    let mut second_player = PlayerState {
        name: "乙".into(),
        guild_name: "白鹤盟".into(),
        guild_place: "帮主".into(),
        ..PlayerState::default()
    };
    let mut first = TaskDialogueSession::new(&script, "first".into(), &first_player).unwrap();
    let mut second =
        TaskDialogueSession::new(&script, "second".into(), &second_player).unwrap();

    let first_line = first
        .start_inner(
            &mut first_player,
            TaskRuntime {
                online_players: Some(&online),
                ..TaskRuntime::default()
            },
        )
        .expect("first guild lookup yield");
    let second_line = second
        .start_inner(
            &mut second_player,
            TaskRuntime {
                online_players: Some(&online),
                ..TaskRuntime::default()
            },
        )
        .expect("second guild lookup yield");
    assert_eq!(first.script_guild_name.as_deref(), Some("青云会"));
    assert_eq!(first.script_actor_name, "青云会");
    assert_eq!(second.script_guild_name.as_deref(), Some("白鹤盟"));
    assert_eq!(second.script_actor_name, "白鹤盟");

    let (interaction_id, node_id) = match first_line.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Line,
            ..
        }) => (interaction_id, node_id),
        other => panic!("unexpected first guild line: {other:#?}"),
    };
    assert!(matches!(
        second_line.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ..
        })
    ));
    let completion = first
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Continue,
            "",
            "",
            &mut first_player,
            TaskRuntime {
                online_players: Some(&online),
                ..TaskRuntime::default()
            },
        )
        .expect("resume first guild execution");
    assert!(completion.complete);
    assert!(matches!(
        completion.world_actions.as_slice(),
        [TaskWorldAction::AuditLog {
            category,
            actor,
            text,
        }] if category == "帮派奖励" && actor == "青云会" && text == "继续执行"
    ));
    assert_eq!(second.script_guild_name.as_deref(), Some("白鹤盟"));
    assert_eq!(second.script_actor_name, "白鹤盟");
}
#[test]
fn source_guild_comp_place_uses_cached_position_and_raw_cp936_strcmp() {
    let mut player = PlayerState {
        name: "甲".into(),
        guild_name: "青云会".into(),
        guild_place: "帮主".into(),
        ..PlayerState::default()
    };
    let mut online = source_connections(1, Vec::new());
    online.guilds.insert(
        "青云会".into(),
        source_guild("青云会", "甲", &[("甲", "帮众")]),
    );
    let mut host = PlayerTaskHost::new(&mut player);
    host.online_players = Some(&online);
    let mut variables = HashMap::new();

    let mut equal = row("host_call", 14);
    equal.host_name = "CompPlace".into();
    equal.raw = r#"CompPlace("帮主",$Temp)"#.into();
    equal.arguments = vec![
        argument("string", "帮主", serde_json::Value::String("帮主".into())),
        argument("variable", "Temp", serde_json::Value::Null),
    ];
    host.invoke_maps(&equal, &mut variables, &mut HashMap::new())
        .expect("cached master comparison");
    assert_eq!(variables["Temp"], 0);

    let mut mismatch = row("host_call", 15);
    mismatch.host_name = "CompPlace".into();
    mismatch.raw = r#"CompPlace("帮众",$Mismatch)"#.into();
    mismatch.arguments = vec![
        argument("string", "帮众", serde_json::Value::String("帮众".into())),
        argument("variable", "Mismatch", serde_json::Value::Null),
    ];
    host.invoke_maps(&mismatch, &mut variables, &mut HashMap::new())
        .expect("cached position mismatch");
    assert_eq!(
        variables["Mismatch"],
        source_strcmp("帮众", "帮主").unwrap()
    );
    assert!(
        variables["Mismatch"] < 0,
        "query-first signed byte difference must not collapse to -1/0/1"
    );
    assert!(!host.mutated);
    assert!(host.world_actions.is_empty());
}
#[test]
fn later_unimplemented_guild_reward_rolls_back_query_context_and_message() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut lookup = row("host_call", 2);
    lookup.host_name = "GetSpcGroup".into();
    lookup.raw = "GetSpcGroup($P)".into();
    lookup.arguments = vec![argument("variable", "P", serde_json::Value::Null)];
    let mut announce = row("host_call", 3);
    announce.host_name = "SendMsgToWorld".into();
    announce.raw = r#"SendMsgToWorld("%s")"#.into();
    announce.arguments = vec![argument(
        "string",
        "%s",
        serde_json::Value::String("%s".into()),
    )];
    let mut unsupported = row("host_call", 4);
    unsupported.host_name = "AddItemToGroup".into();
    let mut script = fixture_script(vec![proc, lookup, announce, unsupported]);
    script.runtime = "server".into();
    script.virtual_path = r"\Task\fixture\guild-rollback.txt".into();

    let mut player = PlayerState {
        name: "甲".into(),
        guild_name: "青云会".into(),
        guild_place: "帮主".into(),
        ..PlayerState::default()
    };
    let checkpoint = serde_json::to_vec(&player).unwrap();
    let checkpoint_place = player.guild_place.clone();
    let mut online = source_connections(1, Vec::new());
    online.guilds.insert(
        "青云会".into(),
        source_guild("青云会", "甲", &[("甲", "帮主")]),
    );
    let mut session =
        TaskDialogueSession::new(&script, "guild-fixture".into(), &player).unwrap();

    for _ in 0..2 {
        let error = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    online_players: Some(&online),
                    ..TaskRuntime::default()
                },
            )
            .expect_err("unimplemented guild reward must fail closed");
        assert!(error.to_string().contains("AddItemToGroup"));
        assert_eq!(serde_json::to_vec(&player).unwrap(), checkpoint);
        assert_eq!(player.guild_place, checkpoint_place);
        assert_eq!(session.script_actor_name, "甲");
        assert_eq!(session.script_guild_name, None);
        assert_eq!(session.vm.variables().get("P"), None);
        assert!(session.pending.is_none());
    }
}
#[test]
fn selected_server_summon_host_stages_the_source_intent_and_client_vm_rejects_it() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load_required(&data).expect("selected summons");
    let mut player = PlayerState {
        name: "召唤者".into(),
        level: 82,
        map: "杭州城".into(),
        x: 7_000,
        y: 8_000,
        move_direction: 6,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let arguments = vec![
        argument(
            "string",
            "\\Skill\\物品\\冬灵霜华.txt",
            serde_json::Value::String("\\Skill\\物品\\冬灵霜华.txt".into()),
        ),
        argument("integer", "10", serde_json::json!(10)),
    ];
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(&mut host, &mut variables, "Summon", arguments.clone());
    assert!(!host.mutated);
    assert_eq!(host.world_actions.len(), 1);
    let TaskWorldAction::ReplaceSummon(intent) = &host.world_actions[0] else {
        panic!("Summon did not stage its post-commit replacement");
    };
    assert_eq!(intent.owner_name, "召唤者");
    assert_eq!((intent.x, intent.y, intent.direction), (6_968, 7_984, 6));
    assert_eq!(intent.template.level, 82);
    assert_eq!(intent.template.life_max, 4_509);
    assert_eq!(intent.template.chr_file, "/char/召唤/007.chr");

    let mut client_player = PlayerState::default();
    let mut client_host = PlayerTaskHost::new(&mut client_player);
    client_host.skills = Some(&skills);
    client_host.persist_current_time = false;
    let mut instruction = row("host_call", 9);
    instruction.host_name = "Summon".into();
    instruction.arguments = arguments;
    let error = client_host
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("client VM must not own the server summon slot")
        .to_string();
    assert!(error.contains("selected server VM"), "{error}");
    assert!(client_host.world_actions.is_empty());
}
#[test]
fn give_item_to_all_uses_link_order_scanner_defaults_and_stages_the_actor_once() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let online = source_connections(
        3,
        vec![
            online_player(
                "先接入",
                xlqy3_shared::models::Gender::Female,
                "",
                "杭州城",
                1,
                2,
            ),
            online_player(
                "发起者",
                xlqy3_shared::models::Gender::Male,
                "",
                "杭州城",
                3,
                4,
            ),
        ],
    );
    let mut player = PlayerState {
        name: "发起者".into(),
        ..PlayerState::default()
    };
    let mut instruction = row("host_call", 23);
    instruction.raw = "GiveItemToAll(\"兰之柬\",1)".into();
    instruction.host_name = "GiveItemToAll".into();
    instruction.arguments = vec![
        argument(
            "string",
            "兰之柬",
            serde_json::Value::String("兰之柬".into()),
        ),
        argument("integer", "1", serde_json::json!(1)),
    ];
    let mut host = PlayerTaskHost::new(&mut player);
    host.persist_current_time = true;
    host.items = Some(&items);
    host.online_players = Some(&online);
    host.invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("selected global item host");
    assert!(host.mutated);
    assert!(host.effects.inventory_changed);
    assert_eq!(host.world_actions.len(), 1);
    let TaskWorldAction::GlobalItem(intent) = &host.world_actions[0] else {
        panic!("GiveItemToAll did not stage its connected-owner transaction");
    };
    assert_eq!(
        intent.recipients,
        [
            TaskGlobalItemRecipient {
                name: "先接入".into(),
                receive: true,
                connected: true,
            },
            TaskGlobalItemRecipient {
                name: "发起者".into(),
                receive: true,
                connected: true,
            },
        ]
    );
    assert_eq!(
        intent.grant,
        TaskGlobalItemGrant {
            name: "兰之柬".into(),
            quantity: 1,
            bound: true,
            cash_shop: false,
            expires_at_day: 0,
        },
    );
    assert_eq!(intent.actor_name, "发起者");
    assert_eq!(
        intent.owner_scope,
        TaskGlobalItemOwnerScope::AcceptedConnections
    );
    assert_eq!(
        host.player.inventory.bag[0].as_ref().map(|item| (
            item.name.as_str(),
            item.quantity,
            item.bound
        )),
        Some(("兰之柬", 1, true)),
    );

    let mut client_player = PlayerState::default();
    let mut client_host = PlayerTaskHost::new(&mut client_player);
    client_host.persist_current_time = false;
    client_host.items = Some(&items);
    client_host.online_players = Some(&online);
    let error = client_host
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("client VM must not distribute server items")
        .to_string();
    assert!(error.contains("selected server VM"), "{error}");
}
#[test]
fn add_item_to_group_uses_guild_order_map_lookup_and_bound_zero_date_reward() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source maps");
    assert_eq!(
        portals.resolve_loaded_map_name(r"\比武场.map"),
        Some("比武场")
    );

    let mut online = source_connections(3, Vec::new());
    online.guilds.insert(
        "青云会".into(),
        source_guild(
            "青云会",
            "乙",
            &[("乙", "帮众"), ("甲", "帮主"), ("丙", "长老")],
        ),
    );
    online.map_players.insert(
        "比武场".into(),
        vec![
            online_player("甲", xlqy3_shared::models::Gender::Male, "", "比武场", 1, 1),
            online_player("乙", xlqy3_shared::models::Gender::Male, "", "比武场", 1, 1),
            online_player(
                "丙",
                xlqy3_shared::models::Gender::Female,
                "",
                "比武场",
                1,
                1,
            ),
        ],
    );
    online.players = online.map_players["比武场"].clone();

    let mut player = PlayerState {
        name: "甲".into(),
        map: "比武场".into(),
        guild_name: "青云会".into(),
        guild_place: "帮主".into(),
        ..PlayerState::default()
    };
    let mut instruction = row("host_call", 28);
    instruction.host_name = "AddItemToGroup".into();
    instruction.raw = r#"AddItemToGroup("\比武场.map","帮派获胜礼包")"#.into();
    instruction.arguments = vec![
        argument(
            "string",
            r"\比武场.map",
            serde_json::Value::String(r"\比武场.map".into()),
        ),
        argument(
            "string",
            "帮派获胜礼包",
            serde_json::Value::String("帮派获胜礼包".into()),
        ),
    ];
    let mut host = PlayerTaskHost::new(&mut player);
    host.persist_current_time = true;
    host.items = Some(&items);
    host.portals = Some(&portals);
    host.online_players = Some(&online);
    host.script_guild_name = Some("青云会".into());
    host.invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("selected AddItemToGroup host");

    let TaskWorldAction::GlobalItem(intent) = &host.world_actions[0] else {
        panic!("AddItemToGroup did not stage a global item transaction");
    };
    assert_eq!(
        intent
            .recipients
            .iter()
            .map(|recipient| recipient.name.as_str())
            .collect::<Vec<_>>(),
        ["乙", "甲", "丙"]
    );
    assert_eq!(
        intent.owner_scope,
        TaskGlobalItemOwnerScope::MapPlayers {
            map_id: "比武场".into()
        }
    );
    assert!(intent.recipients.iter().all(|recipient| recipient.receive));
    assert_eq!(intent.grant.name, "帮派获胜礼包");
    assert!(intent.grant.bound);
    assert_eq!(intent.grant.expires_at_day, 0);
    assert_eq!(
        host.player.inventory.bag[0]
            .as_ref()
            .map(|item| (item.name.as_str(), item.bound)),
        Some(("帮派获胜礼包", true))
    );
}
#[test]
fn set_team_exp_stages_exact_server_process_action() {
    let mut player = PlayerState::default();
    let mut instruction = row("host_call", 117);
    instruction.raw = "SetTeamExp(6)".into();
    instruction.host_name = "SetTeamExp".into();
    instruction.arguments = vec![argument("integer", "6", serde_json::json!(6))];

    let mut host = PlayerTaskHost::new(&mut player);
    host.persist_current_time = true;
    host.invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("selected team EXP setting");
    assert!(!host.mutated);
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::SetTeamExp { value: 6 }]
    );
    assert_eq!(host.effects, TaskMutationEffects::default());

    let mut client_player = PlayerState::default();
    let mut client_host = PlayerTaskHost::new(&mut client_player);
    client_host.persist_current_time = false;
    let error = client_host
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("client VM must not change process combat settings")
        .to_string();
    assert!(error.contains("selected server VM"), "{error}");

    instruction.arguments = vec![argument("integer", "3", serde_json::json!(3))];
    let mut unsupported_player = PlayerState::default();
    let mut unsupported = PlayerTaskHost::new(&mut unsupported_player);
    unsupported.persist_current_time = true;
    let error = unsupported
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("unselected team EXP value must fail closed")
        .to_string();
    assert!(error.contains("unsupported selected SetTeamExp value 3"));
    assert!(unsupported.world_actions.is_empty());
}
#[test]
fn map_npc_reset_hosts_stage_only_selected_server_queries() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source maps");
    let mut instruction = row("host_call", 88);
    instruction.raw = r#"LoadNpc("花雨洞二层")"#.into();
    instruction.host_name = "LoadNpc".into();
    instruction.arguments = vec![argument(
        "string",
        "花雨洞二层",
        serde_json::Value::String("花雨洞二层".into()),
    )];

    let mut player = PlayerState::default();
    let mut host = PlayerTaskHost::new(&mut player);
    host.persist_current_time = true;
    host.portals = Some(&portals);
    host.invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("selected LoadNpc host");
    assert!(!host.mutated);
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::ResetMapNpcs {
            query: "花雨洞二层".into(),
            reload: true,
        }]
    );
    assert_eq!(host.effects, TaskMutationEffects::default());

    instruction.host_name = "FreeNpc".into();
    instruction.raw = r#"FreeNpc("\比武场.map")"#.into();
    instruction.arguments = vec![argument(
        "string",
        r"\比武场.map",
        serde_json::Value::String(r"\比武场.map".into()),
    )];
    let mut free_player = PlayerState::default();
    let mut free = PlayerTaskHost::new(&mut free_player);
    free.persist_current_time = true;
    free.portals = Some(&portals);
    free.invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("selected FreeNpc host");
    assert_eq!(
        free.world_actions,
        [TaskWorldAction::ResetMapNpcs {
            query: r"\比武场.map".into(),
            reload: false,
        }]
    );

    let mut client_player = PlayerState::default();
    let mut client = PlayerTaskHost::new(&mut client_player);
    client.persist_current_time = false;
    client.portals = Some(&portals);
    let error = client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("client VM must not reset authoritative map NPCs")
        .to_string();
    assert!(error.contains("selected server VM"), "{error}");

    instruction.arguments = vec![argument(
        "string",
        "试炼幻境",
        serde_json::Value::String("试炼幻境".into()),
    )];
    let mut unreachable_player = PlayerState::default();
    let mut unreachable = PlayerTaskHost::new(&mut unreachable_player);
    unreachable.persist_current_time = true;
    unreachable.portals = Some(&portals);
    let error = unreachable
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("parser-unreachable-only query must fail closed")
        .to_string();
    assert!(
        error.contains("unsupported selected FreeNpc query"),
        "{error}"
    );
    assert!(unreachable.world_actions.is_empty());

    instruction.arguments = vec![argument(
        "variable",
        "$地图",
        serde_json::Value::String("$地图".into()),
    )];
    let mut variable_player = PlayerState::default();
    let mut variable = PlayerTaskHost::new(&mut variable_player);
    variable.persist_current_time = true;
    variable.portals = Some(&portals);
    let error = variable
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("non-string map query must fail closed")
        .to_string();
    assert!(
        error.contains("unsupported selected FreeNpc query '$地图'"),
        "{error}"
    );
    assert!(variable.world_actions.is_empty());
}
#[test]
fn buy_item_for_map_charges_map_population_and_preserves_each_source_outcome() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let maps = HashMap::from([(
        "情缘岛室内".into(),
        crate::world::MapInstance::new("情缘岛室内".into()),
    )]);
    let actor_snapshot = online_player(
        "发放者",
        xlqy3_shared::models::Gender::Male,
        "",
        "情缘岛室内",
        1,
        2,
    );
    let mut full_snapshot = online_player(
        "满包宾客",
        xlqy3_shared::models::Gender::Female,
        "",
        "情缘岛室内",
        3,
        4,
    );
    full_snapshot.teammate_query.carry_items =
        vec![crate::world::SourceCarryItemSnapshot::default(); Inventory::BAG_SLOTS];
    let managed_snapshot = online_player(
        "托管宾客",
        xlqy3_shared::models::Gender::Female,
        "",
        "情缘岛室内",
        5,
        6,
    );
    let mut dead_snapshot = online_player(
        "死亡宾客",
        xlqy3_shared::models::Gender::Female,
        "",
        "情缘岛室内",
        7,
        8,
    );
    dead_snapshot.dead = true;
    let other_map = online_player(
        "异图角色",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        9,
        10,
    );
    let mut online = source_connections(
        4,
        vec![
            actor_snapshot.clone(),
            full_snapshot.clone(),
            dead_snapshot.clone(),
            other_map,
        ],
    );
    online.map_players.insert(
        "情缘岛室内".into(),
        vec![
            full_snapshot,
            managed_snapshot,
            actor_snapshot,
            dead_snapshot,
        ],
    );

    let mut actor = PlayerState {
        name: "发放者".into(),
        map: "情缘岛室内".into(),
        gold: 1_000,
        ..PlayerState::default()
    };
    let mut instruction = row("host_call", 3);
    instruction.raw = "BuyItemForMap(\"喜糖\",30,1);".into();
    instruction.host_name = "BuyItemForMap".into();
    instruction.arguments = vec![
        argument("string", "喜糖", serde_json::json!("喜糖")),
        argument("integer", "30", serde_json::json!(30)),
        argument("integer", "1", serde_json::json!(1)),
    ];
    let mut host = PlayerTaskHost::new(&mut actor);
    host.persist_current_time = true;
    host.items = Some(&items);
    host.maps = Some(&maps);
    host.online_players = Some(&online);
    host.invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("selected map item host");

    assert_eq!(host.player.gold, 880);
    assert!(host.effects.gold_changed);
    assert!(host.effects.inventory_changed);
    assert!(host.effects.system_messages.is_empty());
    assert_eq!(
        host.player.inventory.bag[0].as_ref().map(|item| (
            item.name.as_str(),
            item.quantity,
            item.bound
        )),
        Some(("喜糖", 1, true)),
    );
    let [TaskWorldAction::GlobalItem(intent)] = host.world_actions.as_slice() else {
        panic!("BuyItemForMap did not stage one map-owner transaction");
    };
    assert_eq!(
        intent.owner_scope,
        TaskGlobalItemOwnerScope::MapPlayers {
            map_id: "情缘岛室内".into()
        }
    );
    assert_eq!(
        intent.recipients,
        [
            TaskGlobalItemRecipient {
                name: "满包宾客".into(),
                receive: false,
                connected: true,
            },
            TaskGlobalItemRecipient {
                name: "托管宾客".into(),
                receive: true,
                connected: false,
            },
            TaskGlobalItemRecipient {
                name: "发放者".into(),
                receive: true,
                connected: true,
            },
            TaskGlobalItemRecipient {
                name: "死亡宾客".into(),
                receive: true,
                connected: true,
            },
        ]
    );

    let mut poor = PlayerState {
        name: "发放者".into(),
        map: "情缘岛室内".into(),
        gold: 119,
        ..PlayerState::default()
    };
    let mut poor_host = PlayerTaskHost::new(&mut poor);
    poor_host.persist_current_time = true;
    poor_host.items = Some(&items);
    poor_host.maps = Some(&maps);
    poor_host.online_players = Some(&online);
    poor_host
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect("insufficient map item call is a source result");
    assert_eq!(poor_host.player.gold, 119);
    assert_eq!(poor_host.effects.system_messages, ["你带的钱不够"]);
    assert!(!poor_host.mutated);
    assert!(poor_host.world_actions.is_empty());
}
#[test]
fn source_drop_item_enters_the_bag_then_owned_floor_item_and_exact_miss_feedback() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut drops = crate::loot::SourceDropCatalogue::from_json(
        r#"{
          "schema_version": 1,
          "drop_sections": [
            {
              "name": "测试包",
              "rows": [{"item_name":"骨片", "denominator":1}]
            },
            {"name": "空包", "rows": []}
          ],
          "task_sections": [],
          "task_completion": []
        }"#,
    )
    .expect("player drop fixture");
    let maps = HashMap::from([(
        "测试地图".into(),
        crate::world::MapInstance::new("测试地图".into()),
    )]);
    let mut player = PlayerState {
        name: "开包者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 2_000,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.items = Some(&items);
    host.maps = Some(&maps);
    host.drops = Some(&mut drops);

    invoke_player_host(
        &mut host,
        &mut variables,
        "DropItem",
        vec![argument("string", "测试包", serde_json::json!("测试包"))],
    );
    // RecvSpcGetItem places the opened item in the bag, never the cursor.
    assert!(host.player.inventory.cursor.is_none());
    let received = host
        .player
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|slot| slot.name == "骨片")
        .expect("first source drop enters the bag");
    assert_eq!(received.quantity, 1);
    assert_eq!((received.item_class, received.quality), (0, 0));
    assert_eq!(received.appearance_flags, 0);
    assert!(host.mutated);
    assert!(host.effects.inventory_changed);
    assert!(host.effects.system_messages.is_empty());
    assert!(host.world_actions.is_empty());

    // A second bag also lands in the bag, merged into the same stack.
    invoke_player_host(
        &mut host,
        &mut variables,
        "DropItem",
        vec![argument("string", "测试包", serde_json::json!("测试包"))],
    );
    assert!(host.player.inventory.cursor.is_none());
    assert_eq!(
        host.player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|slot| slot.name == "骨片")
            .map(|slot| slot.quantity)
            .sum::<u16>(),
        2
    );
    assert!(host.world_actions.is_empty());

    // While something is held (`m_PickItem` not empty) SpcDropItem drops
    // the result on the floor, owned by the player.
    host.player.inventory.cursor = Some(items.new_slot("骨片", 1).unwrap());
    invoke_player_host(
        &mut host,
        &mut variables,
        "DropItem",
        vec![argument("string", "测试包", serde_json::json!("测试包"))],
    );
    assert_eq!(host.world_actions.len(), 1);
    match &host.world_actions[0] {
        TaskWorldAction::DropFloorItem {
            map_id,
            item,
            x,
            y,
            owner,
        } => {
            assert_eq!(map_id, "测试地图");
            assert_eq!(item.name, "骨片");
            assert!((936..=1_064).contains(x));
            assert!((1_968..=2_032).contains(y));
            assert_eq!(owner, "开包者");
        }
        action => panic!("unexpected source drop action: {action:?}"),
    }

    let messages_before = host.effects.system_messages.len();
    invoke_player_host(
        &mut host,
        &mut variables,
        "DropItem",
        vec![argument("string", "不存在", serde_json::json!("不存在"))],
    );
    assert_eq!(
        host.effects.system_messages.len(),
        messages_before,
        "missing source sections are silent"
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "DropItem",
        vec![argument("string", "空包", serde_json::json!("空包"))],
    );
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("没有物品")
    );
    assert_eq!(host.player.inventory.source_item_receipts.len(), 2);
    assert!(host
        .player
        .inventory
        .source_item_receipts
        .iter()
        .all(|receipt| receipt.name == "骨片" && receipt.quantity == 1));
}
#[test]
fn source_drop_item_with_a_full_bag_leaves_the_item_on_the_cursor() {
    // Arrange: RecvSpcGetItem (GameClient GameMain.cpp:2361-2376) points
    // the cursor at the item only when neither merge nor placement fits.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut drops = crate::loot::SourceDropCatalogue::from_json(
        r#"{
          "schema_version": 1,
          "drop_sections": [
            {"name": "测试包", "rows": [{"item_name":"骨片", "denominator":1}]}
          ],
          "task_sections": [],
          "task_completion": []
        }"#,
    )
    .expect("player drop fixture");
    let maps = HashMap::from([(
        "测试地图".into(),
        crate::world::MapInstance::new("测试地图".into()),
    )]);
    let mut player = PlayerState {
        name: "满包者".into(),
        map: "测试地图".into(),
        x: 1_000,
        y: 2_000,
        ..PlayerState::default()
    };
    for (index, slot) in player.inventory.bag.iter_mut().enumerate() {
        let mut filler = items.new_slot("小还丹", 1).unwrap();
        filler.expires_at_day = 20_000 + index as i32;
        *slot = Some(filler);
    }
    player.inventory.normalize_source_item_order();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.items = Some(&items);
    host.maps = Some(&maps);
    host.drops = Some(&mut drops);

    // Act
    invoke_player_host(
        &mut host,
        &mut variables,
        "DropItem",
        vec![argument("string", "测试包", serde_json::json!("测试包"))],
    );

    // Assert
    assert_eq!(
        host.player
            .inventory
            .cursor
            .as_ref()
            .map(|slot| slot.name.as_str()),
        Some("骨片")
    );
    assert!(host.world_actions.is_empty());
}
