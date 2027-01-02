#![cfg(test)]

use super::*;

#[test]
fn haunted_ruins_reward_repairs_only_its_missing_source_log_deletion() {
    // Arrange
    let mut haunted = PlayerState::default();
    crate::task_state::activate_from_source(&mut haunted, "古迹驱鬼", "古迹驱鬼", 0, false)
        .expect("activate haunted-ruins loop");
    crate::task_state::set_source_var(&mut haunted, "古迹驱鬼", 0)
        .expect("mirror reward script variable");
    let mut ordinary = haunted.clone();
    let mut variables = HashMap::new();
    let quoted_task_name = || {
        vec![argument(
            "string",
            "古迹驱鬼",
            serde_json::Value::String("古迹驱鬼".into()),
        )]
    };

    // Act
    {
        let mut host = PlayerTaskHost::with_runtime(
            &mut haunted,
            None,
            None,
            None,
            None,
            None,
            None,
            Some("古迹驱鬼奖励".into()),
            true,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        invoke_player_host(&mut host, &mut variables, "DelTaskVar", quoted_task_name());
    }
    {
        let mut host = PlayerTaskHost::with_runtime(
            &mut ordinary,
            None,
            None,
            None,
            None,
            None,
            None,
            Some("其他奖励".into()),
            true,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        invoke_player_host(&mut host, &mut variables, "DelTaskVar", quoted_task_name());
    }

    // Assert
    assert!(!haunted.task_state.source_logs.contains_key("古迹驱鬼"));
    assert!(ordinary.task_state.source_logs.contains_key("古迹驱鬼"));
    assert!(!haunted.task_vars.contains_key("古迹驱鬼"));
    assert!(!ordinary.task_vars.contains_key("古迹驱鬼"));
}
#[test]
fn leopard_bandits_reward_repairs_only_its_two_missing_kill_deletions() {
    // Arrange
    let mut leopard = PlayerState::default();
    crate::task_state::set_source_var(&mut leopard, "豹众为寇", 0)
        .expect("mirror leopard task variable");
    for target in ["影豹", "花斑豹", "土豹"] {
        leopard
            .task_state
            .source_kill_counts
            .insert(target.into(), 4);
        leopard.task_vars.insert(target.into(), 4);
    }
    let mut ordinary = leopard.clone();
    let quoted_task_name = || {
        vec![argument(
            "string",
            "豹众为寇",
            serde_json::Value::String("豹众为寇".into()),
        )]
    };

    // Act
    for (player, script_name) in [(&mut leopard, "豹众为寇奖励"), (&mut ordinary, "其他奖励")]
    {
        let mut host = PlayerTaskHost::with_runtime(
            player,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(script_name.into()),
            true,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "DelTaskVar",
            quoted_task_name(),
        );
    }

    // Assert
    for target in ["影豹", "花斑豹"] {
        assert_eq!(
            crate::task_objectives::source_kill_count(&leopard, target),
            0
        );
        assert_eq!(
            crate::task_objectives::source_kill_count(&ordinary, target),
            4
        );
    }
    assert_eq!(
        crate::task_objectives::source_kill_count(&leopard, "土豹"),
        4
    );
    assert!(!leopard.task_vars.contains_key("豹众为寇"));
    assert!(!ordinary.task_vars.contains_key("豹众为寇"));
}
#[test]
fn traveller_path_reward_repairs_only_its_three_wrong_kill_deletions() {
    // Arrange
    let mut traveller = PlayerState::default();
    crate::task_state::set_source_var(&mut traveller, "行者之路", 0)
        .expect("mirror traveller task variable");
    for target in ["白猪妖", "黑猪妖", "黑狼妖", "野猪妖"] {
        traveller
            .task_state
            .source_kill_counts
            .insert(target.into(), 3);
        traveller.task_vars.insert(target.into(), 3);
    }
    let mut ordinary = traveller.clone();
    let quoted_task_name = || {
        vec![argument(
            "string",
            "行者之路",
            serde_json::Value::String("行者之路".into()),
        )]
    };

    // Act
    for (player, script_name) in [
        (&mut traveller, "行者之路奖励"),
        (&mut ordinary, "其他奖励"),
    ] {
        let mut host = PlayerTaskHost::with_runtime(
            player,
            None,
            None,
            None,
            None,
            None,
            None,
            Some(script_name.into()),
            true,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "DelTaskVar",
            quoted_task_name(),
        );
    }

    // Assert
    for target in ["白猪妖", "黑猪妖", "黑狼妖"] {
        assert_eq!(
            crate::task_objectives::source_kill_count(&traveller, target),
            0
        );
        assert_eq!(
            crate::task_objectives::source_kill_count(&ordinary, target),
            3
        );
    }
    assert_eq!(
        crate::task_objectives::source_kill_count(&traveller, "野猪妖"),
        3
    );
    assert!(!traveller.task_vars.contains_key("行者之路"));
    assert!(!ordinary.task_vars.contains_key("行者之路"));
}
#[test]
fn successor_context_distinguishes_terminal_parent_var_from_same_task_progress() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(&mut player, "洗心先贤", "洗心先贤", 1, false)
        .expect("activate wash-heart source task");
    let mut variables = HashMap::new();
    let mut host =
        PlayerTaskHost::with_context(&mut player, Some("洗心先贤".into()), Some(&catalogue));

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetTaskVar",
        vec![
            argument("variable", "洗心先贤", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(2)),
        ],
    );
    assert_eq!(
        host.player.task_state.records["洗心先贤"].status,
        xlqy3_shared::models::TaskLifecycleStatus::Active
    );

    invoke_player_host(
        &mut host,
        &mut variables,
        "AddTaskLog",
        vec![argument(
            "string",
            "柳家大院",
            serde_json::Value::String("柳家大院".into()),
        )],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "SetTaskVar",
        vec![
            argument("variable", "洗心先贤", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(3)),
        ],
    );
    assert_eq!(host.player.task_vars["洗心先贤"], 3);
    assert_eq!(crate::task_state::source_log(host.player, "洗心先贤"), 1);
    assert_eq!(
        host.player.task_state.records["洗心先贤"].status,
        xlqy3_shared::models::TaskLifecycleStatus::Completed
    );

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetTaskVar",
        vec![
            argument("variable", "柳家大院", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(3)),
        ],
    );
    assert_eq!(host.player.task_vars["柳家大院"], 3);
    assert_eq!(
        host.player.task_state.records["柳家大院"].status,
        xlqy3_shared::models::TaskLifecycleStatus::Active
    );
}
#[test]
fn sectioned_task_values_and_client_kill_reset_match_source_scanners() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let string = |value: &str| {
        argument(
            "string",
            value,
            serde_json::Value::String(value.to_string()),
        )
    };

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetTaskValue",
        vec![
            string("Day"),
            string("循环活动"),
            argument("integer", "11", serde_json::json!(11)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddTaskValue",
        vec![
            string("Day"),
            string("循环活动"),
            argument("integer", "-3", serde_json::json!(-3)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetTaskValue",
        vec![
            string("Day"),
            string("循环活动"),
            argument("variable", "结果", serde_json::Value::Null),
        ],
    );
    assert_eq!(variables["结果"], 8);
    assert_eq!(
        crate::task_state::source_value(host.player, "Day", "循环活动"),
        8
    );

    variables.insert("D".into(), 77);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetTaskValue",
        vec![
            argument("raw", "Day", serde_json::Value::Null),
            argument("raw", "七夕玫瑰", serde_json::Value::Null),
            argument("variable", "D", serde_json::Value::Null),
        ],
    );
    assert_eq!(
        variables["D"], 77,
        "GetParamVar scans from the exhausted cursor"
    );
    assert_eq!(variables[""], 0);
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddTaskValue",
        vec![
            argument("raw", "Day", serde_json::Value::Null),
            argument("raw", "七夕玫瑰", serde_json::Value::Null),
            argument("integer", "1", serde_json::json!(1)),
        ],
    );
    assert_eq!(crate::task_state::source_value(host.player, "", ""), 0);

    crate::task_state::set_source_value(host.player, "任务记录", "旧任务", 3).unwrap();
    invoke_player_host(
        &mut host,
        &mut variables,
        "DelTaskValue",
        vec![string("任务记录"), string("旧任务")],
    );
    assert_eq!(crate::task_state::source_log(host.player, "旧任务"), 0);

    crate::task_objectives::set_source_kill_value(host.player, "野狼", 5).unwrap();
    variables.insert("野狼".into(), 5);
    invoke_player_host(
        &mut host,
        &mut variables,
        "ResetKillNum",
        vec![argument("variable", "野狼", serde_json::Value::Null)],
    );
    assert_eq!(
        crate::task_objectives::source_kill_count(host.player, "野狼"),
        0
    );
    assert_eq!(host.player.task_vars["野狼"], 0);
    assert_eq!(variables["野狼"], 0);
}
#[test]
fn source_reward_log_rejects_duplicates_until_matching_del_task_log() {
    let mut player = PlayerState {
        name: "测试者".into(),
        ..PlayerState::default()
    };
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut variables = HashMap::new();
    {
        let mut host = PlayerTaskHost::with_runtime(
            &mut player,
            None,
            None,
            None,
            None,
            None,
            Some(&mut rewards),
            Some("奖励脚本".into()),
            true,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        let reward = || vec![argument("integer", "7", serde_json::Value::from(7))];
        for _ in 0..2 {
            assert!(matches!(host.plan_reward([0, 7, 0, 0]), RewardClaim::Record(_)));
        }
        assert_eq!(host.rewards.as_deref().unwrap().task_reward_count(), 0);
        assert!(host.effects.system_messages.is_empty());
        assert!(host.apply_reward(Some([1, 0, 0, 0]), |_| {
            anyhow::bail!("grant refused")
        }).is_err());
        assert_eq!(host.rewards.as_deref().unwrap().task_reward_count(), 0);
        invoke_player_host(&mut host, &mut variables, "AddNumen", reward());
        for _ in 0..2 {
            assert!(matches!(host.plan_reward([0, 7, 0, 0]), RewardClaim::Duplicate));
        }
        assert!(host.effects.system_messages.is_empty());
        invoke_player_host(&mut host, &mut variables, "AddNumen", reward());
        assert_eq!(host.player.numen, 7);
        assert!(host.effects.state_changed);
        assert!(host.effects.attributes_changed);
        assert_eq!(host.effects.system_messages, ["不能重复领取任务奖励"]);

        invoke_player_host(
            &mut host,
            &mut variables,
            "DelTaskLog",
            vec![argument(
                "string",
                "奖励脚本",
                serde_json::Value::String("奖励脚本".into()),
            )],
        );
        invoke_player_host(&mut host, &mut variables, "AddNumen", reward());
        assert_eq!(host.player.numen, 7, "quoted GetParamVar is an empty no-op");

        invoke_player_host(
            &mut host,
            &mut variables,
            "DelTaskLog",
            vec![argument("variable", "奖励脚本", serde_json::Value::Null)],
        );
        invoke_player_host(&mut host, &mut variables, "AddNumen", reward());
        assert_eq!(host.player.numen, 14);
        assert!(!host.add_reward_log);
    }
    assert_eq!(rewards.task_reward_count(), 1);
}
#[test]
fn clear_task_log_wipes_canonical_task_state_and_only_players_reward_keys() {
    let mut player = PlayerState {
        name: "测试者".into(),
        task_log: vec!["旧任务".into()].into(),
        ..PlayerState::default()
    };
    crate::task_state::activate_from_source(&mut player, "旧任务", "旧任务", 2, false).unwrap();
    crate::task_state::set_source_var(&mut player, "整数变量", 3).unwrap();
    crate::task_state::set_source_string(&mut player, "文字变量", "值".into()).unwrap();
    crate::task_objectives::set_source_kill_value(&mut player, "野狼", 4).unwrap();
    crate::task_state::set_source_value(&mut player, "Day", "保留", 9).unwrap();

    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    assert!(rewards.record_task_reward("测试者", "旧任务", 10, 0, 0, 0));
    assert!(rewards.record_task_reward("别人", "旧任务", 10, 0, 0, 0));
    let mut variables = HashMap::new();
    {
        let mut host = PlayerTaskHost::with_runtime(
            &mut player,
            None,
            None,
            None,
            None,
            None,
            Some(&mut rewards),
            Some("飞升脚本".into()),
            true,
            TaskItemProfile::default(),
            TaskTravelProfile::default(),
            None,
        );
        invoke_player_host(&mut host, &mut variables, "ClearTaskLog", vec![]);
        assert!(host.player.task_vars.is_empty());
        assert!(host.player.task_strings.is_empty());
        assert!(host.player.task_log.is_empty());
        assert!(host.player.task_state.records.is_empty());
        assert!(host.player.task_state.source_logs.is_empty());
        assert!(host.player.task_state.objectives.is_empty());
        assert!(host.player.task_state.source_kill_counts.is_empty());
        assert_eq!(
            crate::task_state::source_value(host.player, "Day", "保留"),
            9
        );
    }
    assert_eq!(rewards.task_reward_count(), 1);
}
#[test]
fn adding_a_finished_task_again_keeps_it_finished() {
    // Arrange: 新手指导员 re-adds 【启缘篇】 for a character without 初入仙侣.
    const TASK: &str = "【启缘篇】";
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(&mut player, TASK, TASK, 5, false).unwrap();
    crate::task_state::complete(&mut player, TASK).unwrap();
    let before = player.task_state.records[TASK].clone();

    // Act
    invoke_player_host(
        &mut PlayerTaskHost::with_context(&mut player, None, None),
        &mut HashMap::new(),
        "AddTaskLog",
        vec![argument("string", TASK, serde_json::json!(TASK))],
    );

    // Assert
    let after = &player.task_state.records[TASK];
    assert_eq!(after.status, xlqy3_shared::models::TaskLifecycleStatus::Completed);
    assert_eq!(after.revision, before.revision);
}
#[test]
fn source_kill_hosts_require_the_declared_active_step_subscription() {
    const TASK: &str = "龙神三护卫";
    const TARGET: &str = "邪魔龙神";
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = crate::task_objectives::TaskObjectiveCatalogue::load(&data)
        .expect("load objective catalogue");
    let mut player = PlayerState::default();
    crate::task_state::offer(&mut player, TASK, TASK, false).unwrap();
    let revision = player.task_state.records[TASK].revision;
    crate::task_state::apply_command(
        &mut player,
        TASK,
        xlqy3_shared::models::TaskCommandKind::Accept,
        revision,
    )
    .unwrap();
    crate::task_state::set_step(&mut player, TASK, 2).unwrap();
    let mut variables = HashMap::new();
    let mut host =
        PlayerTaskHost::with_context(&mut player, Some(TASK.into()), Some(&catalogue));

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetKillNpc",
        vec![
            argument("variable", TARGET, serde_json::Value::Null),
            argument("integer", "", serde_json::json!(0)),
        ],
    );
    assert!(host.player.task_state.objectives.values().any(|objective| {
        objective.task_id == TASK
            && objective.step == 2
            && objective.kind == xlqy3_shared::models::TaskObjectiveKind::Kill
            && objective.target == TARGET
    }));
    assert!(crate::task_objectives::record_kill(TARGET, host.player).unwrap());
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetKillNum",
        vec![argument("variable", TARGET, serde_json::Value::Null)],
    );
    assert_eq!(variables[TARGET], 1);
    invoke_player_host(
        &mut host,
        &mut variables,
        "DelKillNpc",
        vec![argument("variable", TARGET, serde_json::Value::Null)],
    );
    assert_eq!(
        crate::task_objectives::source_kill_count(host.player, TARGET),
        0
    );

    let mut forged = row("host_call", 10);
    forged.host_name = "SetKillNpc".into();
    forged.arguments = vec![
        argument("variable", "未声明怪物", serde_json::Value::Null),
        argument("integer", "", serde_json::json!(0)),
    ];
    assert!(host
        .invoke_maps(&forged, &mut variables, &mut HashMap::new())
        .is_err());
    assert!(!host
        .player
        .task_state
        .source_kill_counts
        .contains_key("未声明怪物"));
}
#[test]
fn failed_dialogue_advance_rolls_back_player_and_vm_task_mutations() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut set_task_var = row("host_call", 2);
    set_task_var.host_name = "SetTaskVar".into();
    set_task_var.arguments = vec![
        argument("variable", "不可提交", serde_json::Value::Null),
        argument("integer", "", serde_json::json!(9)),
    ];
    let mut unsupported = row("unsupported", 3);
    unsupported.token = "UnimplementedSourceAction".into();
    unsupported.reason = "fixture".into();
    let script = fixture_script(vec![proc, set_task_var, unsupported]);
    let mut player = PlayerState::default();
    let before = serde_json::to_value(&player).unwrap();
    let mut session = TaskDialogueSession::new(&script, "fixture-npc".into(), &player).unwrap();

    for _ in 0..2 {
        let error = session
            .start(&mut player)
            .err()
            .expect("unsupported advance must fail")
            .to_string();
        assert!(error.contains("UnimplementedSourceAction"));
        assert_eq!(serde_json::to_value(&player).unwrap(), before);
        assert_eq!(session.vm.variables().get("不可提交"), None);
        assert!(session.pending.is_none());
    }
}
#[test]
fn reachable_unsupported_source_fails_closed_at_its_location() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut unsupported = row("unsupported", 4);
    unsupported.token = "LoadMap".into();
    unsupported.reason = "unregistered-command".into();
    let script = fixture_script(vec![proc, unsupported]);
    let mut vm = TaskVm::new(&script).unwrap();
    let error = vm
        .run_until_yield(&mut FixtureHost::default())
        .unwrap_err()
        .to_string();
    assert!(error.contains("LoadMap"));
    assert!(error.contains("\\Talk\\test.txt:4"));
}
#[test]
fn selected_parser_truncation_executes_the_prefix_then_completes() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut set_task_var = row("host_call", 2);
    set_task_var.host_name = "SetTaskVar".into();
    set_task_var.arguments = vec![
        argument("variable", "截断前", serde_json::Value::Null),
        argument("integer", "", serde_json::json!(7)),
    ];
    let mut unsupported = row("unsupported", 3);
    unsupported.token = "return".into();
    unsupported.reason = "unregistered-command".into();
    let mut script = fixture_script(vec![proc, set_task_var, unsupported]);
    script.runtime = "server".into();
    script.source_vm_parse_status = "source-vm-truncated".into();
    script.source_vm_first_invalid_line = Some(3);
    let mut player = PlayerState::default();
    let mut session = TaskDialogueSession::new(&script, "fixture".into(), &player).unwrap();

    let advance = session.start(&mut player).expect("parsed prefix executes");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!(player.task_vars["截断前"], 7);
}
#[test]
fn golden_box_key_opens_the_original_huiqing_dialogue_branch() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("load production task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let script = catalogue
        .script("talk/奇石洞/玲珑宝盒.txt")
        .expect("玲珑宝盒 client script");
    let mut player = PlayerState::default();
    player.task_vars.insert("黄金玲珑".into(), 2);
    player.inventory.bag[13] = Some(items.new_slot("黄金钥匙", 1).expect("source golden key"));
    let mut session = TaskDialogueSession::new(
        script,
        "entity/npc-spawn/source-task-actor/奇石洞/玲珑宝盒/001".into(),
        &player,
    )
    .expect("golden box dialogue session");

    let fade = session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &catalogue)
        .expect("golden key branch starts");
    let (interaction_id, fade_id) = match fade.message {
        Some(S2cMsg::ScreenFade {
            interaction_id,
            fade_id,
            from_level: 32,
            target_level: 0,
            requires_completion: true,
            ..
        }) => (interaction_id, fade_id),
        other => panic!("golden key branch did not begin FadeOut: {other:#?}"),
    };
    let deadline = session
        .pending_screen_fade
        .as_ref()
        .expect("golden box pending FadeOut")
        .deadline;
    let ScreenFadeCompletion::Advanced(dialogue) = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            deadline,
        )
        .expect("golden box FadeOut completion")
    else {
        panic!("golden box FadeOut did not advance to dialogue");
    };
    assert!(matches!(
        dialogue.message,
        Some(S2cMsg::DialogueNode { ref text, .. }) if text == "终于得到玲珑盾了."
    ));
    assert_eq!(session.vm.variables()["黄金钥匙"], 1);
    assert_eq!(player.task_vars["黄金玲珑"], 2);
    assert_eq!(
        player.inventory.bag[13].as_ref().map(|item| item.quantity),
        Some(1),
    );
}
#[test]
fn production_catalogue_loads_every_compiled_selected_source() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    // Audits compiled `.xlqy` -> `scripts.fbs` counts (reachable executable IR).
    let catalogue = TaskIrCatalogue::load(&data).expect("load production task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    assert_eq!(catalogue.summary.client_script_count, 948);
    assert_eq!(catalogue.summary.server_script_count, 2_640);
    assert_eq!(catalogue.summary.instruction_count, 175_179);
    assert!(
        catalogue.summary.choice_option_count >= 4_300,
        "unexpected choice_option_count {}",
        catalogue.summary.choice_option_count
    );
    let dongshi = catalogue
        .script("talk/杭州城/东施.txt")
        .expect("东施 client script");
    assert!(
        dongshi
            .instructions
            .iter()
            .any(|instruction| instruction.op == "choice_prompt"
                && instruction.choices.len() == 2)
    );

    let mut player = PlayerState::default();
    let mut session =
        TaskDialogueSession::new(dongshi, "entity/npc-spawn/华东/杭州城/199".into(), &player)
            .expect("start 东施 source dialogue session");
    let mut advance = session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &catalogue)
        .expect("first source line");
    let mut line_count = 0;
    loop {
        match advance.message.clone() {
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind: DialogueNodeKind::Line,
                ..
            }) => {
                line_count += 1;
                advance = session
                    .respond_with_runtime(
                        &interaction_id,
                        &node_id,
                        DialogueResponseKind::Continue,
                        "",
                        &mut player,
                        &objectives,
                        &items,
                        &skills,
                        &catalogue,
                    )
                    .expect("continue source line");
            }
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind: DialogueNodeKind::Choice,
                choices,
                ..
            }) => {
                assert_eq!(choices.len(), 2);
                assert!(session
                    .respond_with_runtime(
                        &interaction_id,
                        &node_id,
                        DialogueResponseKind::Choose,
                        "forged-choice-id",
                        &mut player,
                        &objectives,
                        &items,
                        &skills,
                        &catalogue,
                    )
                    .is_err());
                advance = session
                    .respond_with_runtime(
                        &interaction_id,
                        &node_id,
                        DialogueResponseKind::Choose,
                        &choices[0].id,
                        &mut player,
                        &objectives,
                        &items,
                        &skills,
                        &catalogue,
                    )
                    .expect("accept source choice");
            }
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::End,
                ..
            }) => break,
            other => panic!("unexpected source dialogue message: {other:?}"),
        }
    }
    assert!(line_count >= 5);
    assert_eq!(player.task_vars.get("东施借镜"), Some(&1));
    assert_eq!(
        player.task_state.source_logs.get("【启缘篇】东施借镜"),
        Some(&0)
    );
    assert_eq!(
        player.task_state.records["【启缘篇】东施借镜"].status,
        xlqy3_shared::models::TaskLifecycleStatus::Active
    );
}
#[test]
fn character_catalogue_requirement_follows_resolved_handoffs() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("load production task IR");
    assert!(
        !catalogue.script_requires_character_catalogue(r"\Talk\杭州城\东施.txt"),
        "东施及其已解析的东施借镜服务端脚本不应触发全角色目录扫描"
    );
    assert!(catalogue.script_requires_character_catalogue(r"\Task\特殊道具\易名丹.txt"));
    assert!(catalogue.script_requires_character_catalogue("missing/source-script.txt"));
}
#[test]
fn source_item_profile_survives_dialogue_yield_and_shapes_later_reward() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut set_date = row("host_call", 2);
    set_date.host_name = "SetItemDate".into();
    set_date.arguments = vec![argument("integer", "", serde_json::json!(3))];
    let mut set_flag = row("host_call", 3);
    set_flag.host_name = "SetItemFlag".into();
    set_flag.arguments = vec![argument("integer", "", serde_json::json!(1))];
    let mut pause = row("dialogue", 4);
    pause.id = "profile-pause".into();
    pause.text = "领取限时奖励".into();
    let mut give = row("host_call", 5);
    give.host_name = "GiveItem".into();
    give.arguments = vec![
        argument(
            "string",
            "止血散",
            serde_json::Value::String("止血散".into()),
        ),
        argument("integer", "", serde_json::json!(1)),
        argument("integer", "", serde_json::json!(1)),
    ];
    let mut equip = row("host_call", 6);
    equip.host_name = "AddEquipItem".into();
    equip.arguments = vec![
        argument(
            "string",
            "古铜甲",
            serde_json::Value::String("古铜甲".into()),
        ),
        argument("integer", "", serde_json::json!(1)),
        argument("integer", "", serde_json::json!(1)),
    ];
    let script = fixture_script(vec![
        proc,
        set_date,
        set_flag,
        pause,
        give,
        equip,
        row("end_proc", 7),
    ]);

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let today = crate::inventory::source_local_day();
    let mut player = PlayerState::default();
    let mut session =
        TaskDialogueSession::new(&script, "profile-npc".into(), &player).expect("session");
    let advance = session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &ir)
        .expect("start profile fixture");
    let Some(S2cMsg::DialogueNode {
        interaction_id,
        node_id,
        kind: DialogueNodeKind::Line,
        ..
    }) = advance.message
    else {
        panic!("profile fixture did not yield its source line");
    };
    let advance = session
        .respond_with_runtime(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Continue,
            "",
            &mut player,
            &objectives,
            &items,
            &skills,
            &ir,
        )
        .expect("continue profile fixture");
    assert!(advance.complete);
    assert!(advance.effects.inventory_changed);
    let reward = player.inventory.bag.iter().flatten().next().unwrap();
    assert_eq!(reward.name, "止血散");
    assert!(reward.bound);
    assert!(reward.cash_shop);
    assert_eq!(reward.expires_at_day, today + 3);
    let equipped = player.inventory.equip.iter().flatten().next().unwrap();
    assert_eq!(equipped.name, "古铜甲");
    assert!(equipped.bound);
    assert!(!equipped.cash_shop);
    assert_eq!(equipped.expires_at_day, 0);
}
#[test]
fn source_add_item_date_uses_character_cutoff_and_exact_item_lists() {
    fn dated(name: &str, day: i32) -> ItemSlot {
        ItemSlot {
            name: name.into(),
            quantity: 1,
            expires_at_day: day,
            ..ItemSlot::default()
        }
    }
    fn arguments() -> Vec<IrArgument> {
        vec![
            argument(
                "string",
                "2008-05-20 00:00:00",
                serde_json::json!("2008-05-20 00:00:00"),
            ),
            argument("integer", "3", serde_json::json!(3)),
        ]
    }

    let cutoff =
        chrono::NaiveDate::from_ymd_opt(2008, 5, 20).expect("valid source cutoff date");
    let mut player = PlayerState::default();
    player.task_state.source_day =
        crate::inventory::day_number(chrono::NaiveDate::from_ymd_opt(2008, 5, 19).unwrap());
    player.inventory.bag[0] = Some(dated("携带", 10_000));
    player.inventory.equip[0] = Some(dated("装备", 10_001));
    player.inventory.quick[0] = Some(dated("快捷", 10_002));
    player.inventory.store[0] = Some(dated("仓库", 10_003));
    player.inventory.trade[0] = Some(dated("交易", 10_004));
    player.inventory.sale[0] = Some(dated("摆摊", 10_005));
    player.inventory.craft[0] = Some(dated("合成", 10_006));
    player.inventory.cursor = Some(dated("鼠标", 10_007));
    player.inventory.bag[1] = Some(dated("永久", 0));

    {
        let mut host = PlayerTaskHost::new(&mut player);
        invoke_player_host(&mut host, &mut HashMap::new(), "AddItemDate", arguments());
        assert!(host.mutated);
        assert!(host.effects.inventory_changed);
        assert!(host.world_actions.is_empty());
    }
    assert_eq!(
        [
            player.inventory.bag[0].as_ref().unwrap().expires_at_day,
            player.inventory.equip[0].as_ref().unwrap().expires_at_day,
            player.inventory.quick[0].as_ref().unwrap().expires_at_day,
            player.inventory.store[0].as_ref().unwrap().expires_at_day,
            player.inventory.trade[0].as_ref().unwrap().expires_at_day,
            player.inventory.sale[0].as_ref().unwrap().expires_at_day,
            player.inventory.craft[0].as_ref().unwrap().expires_at_day,
        ],
        [10_003, 10_004, 10_005, 10_006, 10_007, 10_008, 10_009],
    );
    assert_eq!(
        player.inventory.cursor.as_ref().unwrap().expires_at_day,
        10_007,
    );
    assert_eq!(player.inventory.bag[1].as_ref().unwrap().expires_at_day, 0);

    let mut equal = PlayerState::default();
    equal.task_state.source_day = crate::inventory::day_number(cutoff);
    equal.inventory.store[0] = Some(dated("截止日仓库", 20_000));
    {
        let mut host = PlayerTaskHost::new(&mut equal);
        invoke_player_host(&mut host, &mut HashMap::new(), "AddItemDate", arguments());
        assert!(!host.mutated);
        assert_eq!(host.effects, TaskMutationEffects::default());
    }
    assert_eq!(
        equal.inventory.store[0].as_ref().unwrap().expires_at_day,
        20_000,
    );

    let mut default_date = PlayerState::default();
    default_date.inventory.trade[0] = Some(dated("默认日期交易", 30_000));
    {
        let mut host = PlayerTaskHost::new(&mut default_date);
        invoke_player_host(&mut host, &mut HashMap::new(), "AddItemDate", arguments());
        assert!(host.mutated);
    }
    assert_eq!(
        default_date.inventory.trade[0]
            .as_ref()
            .unwrap()
            .expires_at_day,
        30_003,
        "missing Task/日期 uses the selected 2000-1-1 fallback",
    );
}
#[test]
fn selected_server_add_item_date_surface_is_exactly_the_two_login_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.host_name != "AddItemDate" {
                continue;
            }
            assert_eq!(script.source_vm_parse_status, "source-vm-parseable");
            assert!(instruction.source_vm_reachable);
            assert_eq!(instruction.arguments.len(), 2);
            calls.push((
                script.virtual_path.clone(),
                instruction.source_line,
                instruction.raw.clone(),
                instruction.arguments[0]
                    .string()
                    .expect("quoted AddItemDate cutoff")
                    .to_string(),
                instruction.arguments[1]
                    .integer()
                    .expect("integer AddItemDate days"),
            ));
        }
    }
    calls.sort();
    assert_eq!(
        calls,
        [
            r"\Task\自动运行\原始文件\角色登录脚本.txt",
            r"\Task\自动运行\角色登录脚本.txt",
        ]
        .into_iter()
        .map(|path| (
            path.to_string(),
            306,
            r#"AddItemDate("2008-05-20 00:00:00",3)"#.to_string(),
            "2008-05-20 00:00:00".to_string(),
            3,
        ))
        .collect::<Vec<_>>(),
    );
}
#[test]
fn source_spawn_hosts_emit_deferred_typed_world_actions() {
    let mut player = PlayerState {
        map: "桐柏山".into(),
        x: 800,
        y: 600,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddPosNpc",
        vec![
            argument(
                "string",
                "尸鬼魔人",
                serde_json::Value::String("尸鬼魔人".into()),
            ),
            argument("integer", "", serde_json::json!(8631)),
            argument("integer", "", serde_json::json!(4598)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "DeleteNpc",
        vec![argument(
            "string",
            "尸鬼魔人",
            serde_json::Value::String("尸鬼魔人".into()),
        )],
    );

    assert_eq!(
        host.world_actions,
        vec![
            TaskWorldAction::Spawn(crate::death_scripts::SourceSpawnIntent {
                npc_name: "尸鬼魔人".into(),
                count: 1,
                location: crate::death_scripts::SourceSpawnLocation::FixedMap {
                    map_id: "桐柏山".into(),
                    x: 8631,
                    y: 4598,
                },
            }),
            TaskWorldAction::DeleteNpcs {
                map_id: "桐柏山".into(),
                npc_name: "尸鬼魔人".into(),
            },
        ]
    );
    assert!(
        !host.mutated,
        "deferred world actions do not dirty player state"
    );
}
#[test]
fn source_message_and_log_hosts_preserve_scanner_format_and_deferred_scope() {
    let mut player = PlayerState {
        name: "青岚".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    invoke_player_host(
        &mut host,
        &mut variables,
        "SendMsgToSpc",
        vec![argument(
            "string",
            "你的名字仍是%s",
            serde_json::Value::String("你的名字仍是%s".into()),
        )],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "SendMsgToSpc",
        vec![argument("raw", "未加引号的源文本", serde_json::Value::Null)],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "SendMsgToWorld",
        vec![argument(
            "string",
            "恭喜『%s』完成任务",
            serde_json::Value::String("恭喜『%s』完成任务".into()),
        )],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "MsgLog",
        vec![argument(
            "string",
            "任务审计",
            serde_json::Value::String("任务审计".into()),
        )],
    );

    assert_eq!(
        host.effects.system_messages,
        ["你的名字仍是%s", ""],
        "SendMsgToSpc does not sprintf its text, and unquoted GetStr is empty"
    );
    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::celebration("恭喜『青岚』完成任务"),
            TaskWorldAction::AuditLog {
                category: "任务审计".into(),
                actor: "青岚".into(),
                text: String::new(),
            },
        ]
    );
    assert!(!host.mutated);
}
#[test]
fn source_numeric_query_hosts_read_authoritative_player_and_map_state() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut source_map = crate::world::MapInstance::new("七星洞二层".into());
    source_map.pk_mode = 2;
    let maps = HashMap::from([("七星洞二层".into(), source_map)]);
    let mut player = PlayerState {
        asc_class: xlqy3_shared::models::AscClass::Third,
        asc_path: xlqy3_shared::models::AscPath::Demon,
        married: true,
        partner: "青岚".into(),
        favor: 432,
        honor_v2: 17,
        map: "七星洞二层".into(),
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
        name: "止血散".into(),
        quantity: 99,
        ..Default::default()
    });
    player.inventory.bag[12] = Some(xlqy3_shared::models::ItemSlot {
        name: "铜镜".into(),
        quantity: 1,
        ..Default::default()
    });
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

    for (name, target) in [
        ("GetClassLevel", "class_level"),
        ("GetClassType", "class_type"),
        ("GetMarry", "married"),
        ("GetPartner", "partner_bytes"),
        ("GetFavor", "favor"),
        ("GetHonor", "honor"),
        ("GetMapPk", "map_pk"),
        ("GetItemNum", "item_slots"),
    ] {
        invoke_player_host(
            &mut host,
            &mut variables,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }

    assert_eq!(variables["class_level"], 3);
    assert_eq!(variables["class_type"], 2);
    assert_eq!(variables["married"], 1);
    assert_eq!(
        variables["partner_bytes"], 4,
        "source strlen uses CP936 bytes"
    );
    assert_eq!(variables["favor"], 432);
    assert_eq!(variables["honor"], 17);
    assert_eq!(variables["map_pk"], 2);
    assert_eq!(
        variables["item_slots"], 0,
        "198 free slots are more than the whole original bag"
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn get_player_num_counts_inclusive_live_map_members_and_current_actor() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");

    let mut stale_actor = online_player("参赛者", Gender::Male, "", "杭州城", 10, 10);
    stale_actor.level = 1;
    stale_actor.dead = true;
    let mut minimum = online_player("三十级", Gender::Female, "", "小比武场", 20, 20);
    minimum.level = 30;
    let mut maximum = online_player("五十九级", Gender::Male, "", "小比武场", 30, 30);
    maximum.level = 59;
    let mut next_band = online_player("六十级", Gender::Female, "", "小比武场", 40, 40);
    next_band.level = 60;
    let mut upper_minimum = online_player("九十级", Gender::Male, "", "小比武场", 50, 50);
    upper_minimum.level = 90;
    let mut upper_maximum = online_player("一百二十级", Gender::Female, "", "小比武场", 60, 60);
    upper_maximum.level = 120;
    let mut below = online_player("二十九级", Gender::Male, "", "小比武场", 70, 70);
    below.level = 29;
    let mut dead = online_player("阵亡者", Gender::Female, "", "小比武场", 80, 80);
    dead.level = 40;
    dead.dead = true;
    let mut other_map = online_player("杭州玩家", Gender::Male, "", "杭州城", 90, 90);
    other_map.level = 40;
    let online = source_connections(
        9,
        vec![
            stale_actor,
            minimum,
            maximum,
            next_band,
            upper_minimum,
            upper_maximum,
            below,
            dead,
            other_map,
        ],
    );

    let mut actor = PlayerState {
        name: "参赛者".into(),
        map: "小比武场".into(),
        level: 59,
        dead: false,
        ..PlayerState::default()
    };
    let before = actor.clone();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut actor);
    host.portals = Some(&portals);
    host.online_players = Some(&online);

    let mut query = |map: &str, target: &str, minimum: i64, maximum: i64| {
        invoke_player_host(
            &mut host,
            &mut variables,
            "GetPlayerNum",
            vec![
                argument("string", map, serde_json::json!(map)),
                argument("variable", target, serde_json::Value::Null),
                argument("integer", &minimum.to_string(), serde_json::json!(minimum)),
                argument("integer", &maximum.to_string(), serde_json::json!(maximum)),
            ],
        );
    };
    query("小比武场", "low_band", 30, 59);
    query("小比武场", "middle_band", 60, 89);
    query("小比武场", "upper_band", 90, 120);
    query("不存在", "unknown_map", 30, 59);
    query("小比武场", "reversed", 59, 30);
    drop(query);

    assert_eq!(variables["low_band"], 3);
    assert_eq!(variables["middle_band"], 1);
    assert_eq!(variables["upper_band"], 2);
    assert_eq!(variables["unknown_map"], 0);
    assert_eq!(variables["reversed"], 0);
    assert_eq!(
        serde_json::to_value(&*host.player).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "the read-only query must not alter actor state"
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert!(host.world_actions.is_empty());
    assert!(host.database_actions.is_empty());

    let mut client_player = PlayerState::default();
    let mut client = PlayerTaskHost::new(&mut client_player);
    client.persist_current_time = false;
    let mut instruction = row("host_call", 9);
    instruction.host_name = "GetPlayerNum".into();
    instruction.arguments = vec![
        argument("string", "小比武场", serde_json::json!("小比武场")),
        argument("variable", "count", serde_json::Value::Null),
        argument("integer", "30", serde_json::json!(30)),
        argument("integer", "59", serde_json::json!(59)),
    ];
    let error = client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("client runtime must not expose the server host");
    assert!(error
        .to_string()
        .contains("registered only by the selected server VM"));
}
