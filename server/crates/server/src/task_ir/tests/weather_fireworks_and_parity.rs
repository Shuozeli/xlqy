#![cfg(test)]

use super::*;

#[test]
fn add_firework_selects_one_inclusive_server_identity_before_fanout() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        name: "燃放者".into(),
        map: "杭州城".into(),
        x: 6_496,
        y: 8_432,
        move_direction: 4,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::with_skills(&mut player, &skills);

    for maximum in [8_i64, 14_i64] {
        for _ in 0..32 {
            host.effects = TaskMutationEffects::default();
            host.world_actions.clear();
            invoke_player_host(
                &mut host,
                &mut variables,
                "AddFirework",
                vec![argument(
                    "integer",
                    &maximum.to_string(),
                    serde_json::json!(maximum),
                )],
            );

            let [TaskPresentationEvent::ActorEffect(private)] =
                host.effects.presentations.as_slice()
            else {
                panic!("expected one private firework presentation");
            };
            let [TaskWorldAction::ActorEffect(public)] = host.world_actions.as_slice() else {
                panic!("expected one deferred map firework publication");
            };
            assert_eq!(private, public);
            let selected = private
                .skill_id
                .strip_prefix("效果/烟花/")
                .expect("firework identity prefix")
                .parse::<i64>()
                .expect("firework identity number");
            assert!((1..=maximum).contains(&selected));
            assert_eq!(private.actor_name, "燃放者");
            assert_eq!(private.map_id, "杭州城");
            assert_eq!((private.x, private.y, private.direction), (6_496, 8_432, 4));
        }
    }

    host.effects = TaskMutationEffects::default();
    host.world_actions.clear();
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddFirework",
        vec![argument("integer", "0", serde_json::json!(0))],
    );
    assert!(matches!(
        host.effects.presentations.as_slice(),
        [TaskPresentationEvent::ActorEffect(effect)]
            if effect.skill_id == "效果/烟花/001"
    ));
    assert!(matches!(
        host.world_actions.as_slice(),
        [TaskWorldAction::ActorEffect(effect)]
            if effect.skill_id == "效果/烟花/001"
    ));
}
#[test]
fn recovery_pill_reissues_invalid_input_then_runs_the_exact_source_chain() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let script = ir
        .script("task/物品/通灵恢复丹.txt")
        .expect("recovery-pill item script");
    let selected_item = items.new_slot("通灵恢复丹", 1).expect("recovery pill");
    let mut player = PlayerState {
        name: "用药者".into(),
        ..PlayerState::default()
    };
    player.inventory.bag[4] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 4,
        selected_item,
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(script, &player, &intent).expect("item session");
    session.set_deleted_character_counts(HashMap::from([("被删角色".into(), 1)]));
    let prompt = session
        .start_inner(
            &mut player,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("source input prompt");
    let (interaction_id, node_id) = match &prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Input,
            text,
            input_max_bytes: 16,
            choices,
            ..
        }) => {
            assert_eq!(text, "输入恢复角色名称");
            assert!(choices.is_empty());
            (interaction_id.clone(), node_id.clone())
        }
        other => panic!("unexpected recovery input prompt: {other:#?}"),
    };
    assert!(!prompt.complete);
    assert!(!prompt.mutated);
    assert_eq!(
        player.inventory.bag[4].as_ref().map(|item| item.quantity),
        Some(1),
    );

    let checkpoint = serde_json::to_value(&player).unwrap();
    for (invalid, diagnostic) in [
        ("😀", "not representable in CP936"),
        ("12345678901234567", "exceeds the 16-byte CP936 limit"),
    ] {
        let error = session
            .respond_inner(
                &interaction_id,
                &node_id,
                DialogueResponseKind::SubmitInput,
                "",
                invalid,
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    skills: Some(&skills),
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect_err("invalid source input must be rejected")
            .to_string();
        assert!(error.contains(diagnostic), "{error}");
        assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);
        assert!(matches!(
            session.pending_message(),
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::Input,
                input_max_bytes: 16,
                ..
            })
        ));
    }

    let advance = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::SubmitInput,
            "",
            "被删角色",
            &mut player,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("valid source recovery");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!(player.task_strings.get("Name"), Some(&"被删角色".into()));
    assert!(player.inventory.bag[4].is_none());
    assert!(advance.effects.inventory_changed);
    assert_eq!(
        advance.database_actions,
        [TaskDatabaseAction::RestoreCharacter {
            name: "被删角色".into(),
        }],
    );
    assert!(advance
        .effects
        .system_messages
        .iter()
        .any(|message| message == "角色恢复完毕,请注意查看!"));
}
#[test]
fn cancelled_or_ambiguous_recovery_keeps_the_source_pill() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let script = ir
        .script("task/物品/通灵恢复丹.txt")
        .expect("recovery-pill item script");

    for (input, deleted_count, expected_message) in [
        ("", 1, None),
        ("重复角色", 2, Some("角色不存在或者没有删除")),
    ] {
        let selected_item = items.new_slot("通灵恢复丹", 1).expect("recovery pill");
        let mut player = PlayerState::default();
        player.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session = TaskDialogueSession::new_item_script(script, &player, &intent)
            .expect("item session");
        session
            .set_deleted_character_counts(HashMap::from([("重复角色".into(), deleted_count)]));
        let prompt = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect("source input prompt");
        let (interaction_id, node_id) = match prompt.message {
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind: DialogueNodeKind::Input,
                ..
            }) => (interaction_id, node_id),
            other => panic!("unexpected recovery input prompt: {other:#?}"),
        };
        let advance = session
            .respond_inner(
                &interaction_id,
                &node_id,
                DialogueResponseKind::SubmitInput,
                "",
                input,
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect("source recovery rejection");
        assert!(advance.complete);
        assert!(advance.database_actions.is_empty());
        assert_eq!(
            player.inventory.bag[0].as_ref().map(|item| item.quantity),
            Some(1),
        );
        match expected_message {
            Some(expected) => assert!(advance
                .effects
                .system_messages
                .iter()
                .any(|message| message == expected)),
            None => assert!(advance.effects.system_messages.is_empty()),
        }
    }
}
#[test]
fn truncated_lovers_task_three_stops_at_its_invalid_line_and_grants_nothing() {
    // Arrange: 情侣任务3 line 4 is the typo `Retrun`; the original loads
    // only lines 1-3, so the false `If` has no EndIf and simply ends.
    let script = parity_production_ir()
        .script("task/杭州城/情侣任务3.txt")
        .expect("情侣任务3 server script");
    assert_eq!(script.source_vm_parse_status, "source-vm-truncated");
    let mut player = PlayerState::default();
    crate::task_state::set_source_log(&mut player, "夕阳无限", 1).unwrap();
    let mut vm = TaskVm::new(script).unwrap();
    let mut host = PlayerTaskHost::new(&mut player);

    // Act
    let yielded = vm.run_until_yield(&mut host).unwrap();

    // Assert
    assert!(matches!(yielded, VmYield::Complete));
    assert!(!host.mutated, "no 比翼双飞符 and no 夕阳无限 step");
    assert_eq!(crate::task_state::source_log(&player, "夕阳无限"), 1);
    assert!(player.inventory.bag.iter().all(Option::is_none));
}
#[test]
fn truncated_script_never_jumps_to_an_end_if_after_the_invalid_line() {
    // Arrange
    let mut invalid = row("unsupported", 3);
    invalid.token = "Retrun".into();
    let mut script = fixture_script(vec![
        parity_main_proc(),
        parity_if(2, "X", "==", 1),
        invalid,
        row("end_if", 4),
        parity_message(5, "unreachable"),
        row("end_proc", 6),
    ]);
    script.source_vm_parse_status = "source-vm-truncated".into();
    script.source_vm_first_invalid_line = Some(3);
    let mut vm = TaskVm::new(&script).unwrap();
    let mut host = FixtureHost::default();

    // Act
    let yielded = vm.run_until_yield(&mut host).unwrap();

    // Assert
    assert!(matches!(yielded, VmYield::Complete));
    assert!(host.calls.is_empty());
}
#[test]
fn false_if_without_end_if_runs_the_next_line() {
    // Arrange
    let mut level = row("host_call", 3);
    level.host_name = "GetLevel".into();
    level.arguments = vec![argument("variable", "L", serde_json::Value::Null)];
    let script = fixture_script(vec![parity_main_proc(), parity_if(2, "X", "==", 1), level]);
    let mut vm = TaskVm::new(&script).unwrap();
    let mut host = FixtureHost::default();

    // Act
    let yielded = vm.run_until_yield(&mut host).unwrap();

    // Assert
    assert!(matches!(yielded, VmYield::Complete));
    assert_eq!(host.calls, ["GetLevel"]);
}
#[test]
fn missing_proc_and_label_log_and_continue_with_the_next_line() {
    // Arrange
    let mut call = row("call", 2);
    call.target = operand("text", "不存在", 0);
    let mut goto = row("goto", 3);
    goto.target = operand("text", "无此标签", 0);
    let mut level = row("host_call", 4);
    level.host_name = "GetLevel".into();
    level.arguments = vec![argument("variable", "L", serde_json::Value::Null)];
    let script = fixture_script(vec![
        parity_main_proc(),
        call,
        goto,
        level,
        row("end_proc", 5),
    ]);
    let mut vm = TaskVm::new(&script).unwrap();
    let mut host = FixtureHost::default();

    // Act
    let yielded = vm.run_until_yield(&mut host).unwrap();

    // Assert
    assert!(matches!(yielded, VmYield::Complete));
    assert_eq!(host.calls, ["GetLevel"]);
}
#[test]
fn server_set_task_var_does_not_advance_the_lovers_reason_reward_twice() {
    // Arrange: the real 情侣任务\事之缘由的奖励 GetTaskVar tail (lines
    // 37-49) without its teammate-only SetTeamVar broadcasts. With
    // 事之缘由 == 1 the original only advances to 2.
    let source = parity_production_ir()
        .script("task/情侣任务/事之缘由的奖励.txt")
        .expect("事之缘由的奖励 server script");
    let asks = (source.instructions.iter())
        .position(|line| line.host_name == "GetTaskVar")
        .unwrap();
    let mut instructions = vec![source.instructions[0].clone()];
    instructions.extend(
        source.instructions[asks..]
            .iter()
            .filter(|instruction| instruction.host_name != "SetTeamVar")
            .cloned(),
    );
    let mut script = source.clone();
    script.instructions = instructions;
    script.procedure_indices = HashMap::from([("Main".into(), 0)]);
    let mut player = PlayerState::default();
    crate::task_state::set_source_var(&mut player, "事之缘由", 1).unwrap();
    let mut vm = TaskVm::new(&script).unwrap();
    let mut host = PlayerTaskHost::new(&mut player);

    // Act
    let yielded = vm.run_until_yield(&mut host).unwrap();

    // Assert
    assert!(matches!(yielded, VmYield::Complete));
    assert_eq!(player.task_vars.get("事之缘由"), Some(&2));
    assert_eq!(crate::task_state::source_log(&player, "事之缘由"), 0);
    assert_eq!(vm.variables().get("事之缘由"), Some(&1));
}
#[test]
fn server_count_task_var_updates_the_running_script_variable() {
    // Arrange
    let mut count = row("host_call", 2);
    count.host_name = "CountTaskVar".into();
    count.arguments = vec![
        argument("variable", "计数", serde_json::Value::Null),
        argument("integer", "", serde_json::json!(2)),
    ];
    let script = parity_server_script(
        "task\\测试\\计数.txt",
        vec![parity_main_proc(), count, row("end_proc", 3)],
    );
    let mut player = PlayerState::default();
    crate::task_state::set_source_var(&mut player, "计数", 3).unwrap();
    let mut vm = TaskVm::new(&script).unwrap();
    let mut host = PlayerTaskHost::new(&mut player);

    // Act
    vm.run_until_yield(&mut host).unwrap();

    // Assert
    assert_eq!(vm.variables().get("计数"), Some(&5));
    assert_eq!(player.task_vars.get("计数"), Some(&5));
}
#[test]
fn server_run_task_replaces_the_caller_instead_of_returning_to_it() {
    // Arrange
    let callee = parity_server_script(
        "task\\测试\\被调用者.txt",
        vec![
            parity_main_proc(),
            parity_message(2, "被调用者"),
            row("end_proc", 3),
        ],
    );
    let caller = parity_server_script(
        "task\\测试\\调用者.txt",
        vec![
            parity_main_proc(),
            parity_run_task(2, "task\\测试\\被调用者.txt", "resolved"),
            parity_message(3, "调用者继续"),
            row("end_proc", 4),
        ],
    );
    let ir = parity_catalogue(vec![caller.clone(), callee]);
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut player = PlayerState::default();

    // Act
    let advance = parity_start(&caller, &mut player, &ir, &mut rewards).unwrap();

    // Assert
    assert!(advance.complete);
    assert_eq!(advance.effects.system_messages, ["被调用者"]);
}
#[test]
fn server_run_task_to_a_missing_file_ends_the_caller() {
    // Arrange
    let caller = parity_server_script(
        "task\\测试\\调用者.txt",
        vec![
            parity_main_proc(),
            parity_run_task(2, "task\\测试\\不存在.txt", "missing"),
            parity_message(3, "调用者继续"),
            row("end_proc", 4),
        ],
    );
    let ir = parity_catalogue(vec![caller.clone()]);
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut player = PlayerState::default();

    // Act
    let advance = parity_start(&caller, &mut player, &ir, &mut rewards).unwrap();

    // Assert
    assert!(advance.complete);
    assert!(advance.effects.system_messages.is_empty());
}
#[test]
fn run_task_callee_sees_the_caller_script_variables() {
    // Arrange
    let callee = parity_server_script(
        "task\\测试\\被调用者.txt",
        vec![
            parity_main_proc(),
            parity_if(2, "共享", "==", 7),
            parity_message(3, "看见调用者变量"),
            row("end_if", 4),
            row("end_proc", 5),
        ],
    );
    let caller = parity_server_script(
        "task\\测试\\调用者.txt",
        vec![
            parity_main_proc(),
            parity_let(2, "共享", 7),
            parity_run_task(3, "task\\测试\\被调用者.txt", "resolved"),
            row("end_proc", 4),
        ],
    );
    let ir = parity_catalogue(vec![caller.clone(), callee]);
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut player = PlayerState::default();

    // Act
    let advance = parity_start(&caller, &mut player, &ir, &mut rewards).unwrap();

    // Assert
    assert_eq!(advance.effects.system_messages, ["看见调用者变量"]);
    assert_eq!(
        rewards.source_variables().get("共享").map(String::as_str),
        Some("7")
    );
}
#[test]
fn server_if_reads_the_script_variable_list_not_stored_task_vars() {
    // Arrange: no GetTaskVar, so `If $任务` sees the server m_VarList.
    let script = parity_server_script(
        "task\\测试\\未读取.txt",
        vec![
            parity_main_proc(),
            parity_if(2, "任务", "==", 1),
            parity_message(3, "读到了存储变量"),
            row("end_if", 4),
            row("end_proc", 5),
        ],
    );
    let ir = parity_catalogue(vec![script.clone()]);
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut player = PlayerState::default();
    crate::task_state::set_source_var(&mut player, "任务", 1).unwrap();

    // Act
    let advance = parity_start(&script, &mut player, &ir, &mut rewards).unwrap();

    // Assert
    assert!(advance.effects.system_messages.is_empty());
}
#[test]
fn failed_script_rolls_back_the_reward_claim_it_recorded() {
    // Arrange: AddExp records the duplicate-reward key, then the script
    // fails closed on an unsupported reachable line.
    let mut add_exp = row("host_call", 2);
    add_exp.host_name = "AddExp".into();
    add_exp.arguments = vec![argument("integer", "", serde_json::json!(10))];
    let mut broken = row("unsupported", 3);
    broken.token = "Broken".into();
    let script = parity_server_script(
        "task\\测试\\奖励.txt",
        vec![parity_main_proc(), add_exp, broken, row("end_proc", 4)],
    );
    let ir = parity_catalogue(vec![script.clone()]);
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut player = PlayerState::default();
    let exp_before = player.exp;

    // Act
    let result = parity_start(&script, &mut player, &ir, &mut rewards);

    // Assert
    assert!(result.is_err());
    assert_eq!(player.exp, exp_before);
    assert_eq!(
        rewards.task_reward_count(),
        0,
        "a retry must not be a duplicate"
    );
}
#[test]
fn send_task_var_sends_the_atoi_of_a_text_variable() {
    // Arrange: InputValue/GetInput stores text in the same KsVarList cell.
    let mut send = row("host_call", 2);
    send.host_name = "SendTaskVar".into();
    send.arguments = vec![argument("variable", "数量", serde_json::Value::Null)];
    let mut variables = SourceVarList::default();
    variables.insert_text("数量".into(), "12".into());
    let mut player = PlayerState::default();
    let mut host = PlayerTaskHost::new(&mut player);
    host.persist_current_time = false;

    // Act
    host.invoke(&send, &mut variables).unwrap();

    // Assert
    assert_eq!(player.task_vars.get("数量"), Some(&12));
}
#[test]
fn source_var_list_keeps_one_text_cell_with_atoi_integer_reads() {
    // Arrange
    let mut variables = SourceVarList::default();

    // Act
    variables.insert_text("时间".into(), " -2026-11-14 10:00".into());
    variables.insert_text("名字".into(), "青岚".into());
    variables.insert("数".into(), 42);

    // Assert
    assert_eq!(variables.get("时间"), Some(&-2026));
    assert_eq!(variables.get("名字"), Some(&0));
    assert_eq!(variables.text("名字").map(String::as_str), Some("青岚"));
    assert_eq!(variables.text("数").map(String::as_str), Some("42"));
}
#[test]
fn v3_blocks_all_legacy_divine_exchange_npc_scripts() {
    let blocked = [
        // 藏仙 (杭州城 / 江陵府)
        r"\task\宝洞\武器奖励.txt",
        r"\task\宝洞\70衣服奖励.txt",
        r"\task\活动\提升神器装备.txt",
        r"\task\活动\提升神器启缘钻戒.txt",
        // 多宝道人
        r"\task\活动\70仙武器.txt",
        r"\task\活动\兑换神器碎片.txt",
        r"\task\活动\兑换70级神器碎片.txt",
        r"\task\活动\兑换70级仙器碎片.txt",
        r"\task\活动\删除\兑换仙器.txt",
        // 杭州城守将
        r"\task\活动\100神武器.txt",
        r"\task\活动\100神头盔.txt",
        // 武曲星
        r"\task\活动\100级提升.txt",
        // 唐天极
        r"\task\活动\去除绑定.txt",
    ];
    for path in blocked {
        assert!(
            is_removed_v3_divine_exchange_script_id(path),
            "expected legacy divine exchange script to be blocked: {path}"
        );
    }
    let allowed = [
        r"\talk\主角\强化.txt",
        r"\talk\杭州\欧冶子.txt",
        r"\task\主线\新手引导.txt",
    ];
    for path in allowed {
        assert!(
            !is_removed_v3_divine_exchange_script_id(path),
            "expected normal script not to be blocked: {path}"
        );
    }
}
