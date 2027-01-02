#![cfg(test)]

use super::*;

#[test]
fn selected_server_give_item_to_all_surface_is_exact_and_catalogue_backed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let selected = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script
                .instructions
                .iter()
                .filter(|instruction| instruction.host_name == "GiveItemToAll")
                .map(move |instruction| (script, instruction))
        })
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), 14);
    assert_eq!(
        selected
            .iter()
            .filter(|(_, instruction)| instruction.source_vm_reachable)
            .count(),
        14,
    );
    assert!(
        selected
            .iter()
            .all(|(_, instruction)| instruction.source_vm_reachable),
        "compiled scripts.fbs strips unreachable truncated tail instructions"
    );

    let mut calls = HashMap::<(String, i64, bool), usize>::new();
    let mut reachable_scripts = HashSet::new();
    for (script, instruction) in selected
        .iter()
        .filter(|(_, instruction)| instruction.source_vm_reachable)
    {
        let name =
            source_scanned_string_argument(instruction, 0, false).expect("global item name");
        let quantity = source_scanned_integer_or(instruction, 1, 1);
        let bound = source_scanned_integer_or(instruction, 2, 1) != 0;
        assert!(
            items.definition(&name).is_some(),
            "{name} from {}:{} is absent from ItemList",
            script.virtual_path,
            instruction.source_line,
        );
        *calls.entry((name, quantity, bound)).or_default() += 1;
        reachable_scripts.insert(script.id.as_str());
    }
    assert_eq!(
        calls,
        HashMap::from([
            (("元旦贺礼".into(), 1, true), 3),
            (("兰之柬".into(), 1, true), 1),
            (("菊之柬".into(), 1, true), 1),
            (("狂欢礼包".into(), 1, true), 1),
            (("春节贺礼".into(), 1, true), 1),
            (("护国礼包".into(), 1, true), 4),
            (("仙侣结".into(), 10, true), 2),
            (("天道酬勤奖章".into(), 1, true), 1),
        ]),
    );
    assert_eq!(
        reachable_scripts,
        HashSet::from([
            r"task\活动\元旦小怪死亡脚本.txt",
            r"task\活动\元旦死亡脚本.txt",
            r"task\结婚\发放兰请柬.txt",
            r"task\结婚\发放菊请柬.txt",
            r"task\自动运行\原始文件\未激活脚本（自动运行）.txt",
            r"task\自动运行\原始文件\每分钟脚本.txt",
            r"task\自动运行\每分钟脚本.txt",
        ]),
    );
}
#[test]
fn selected_server_set_team_exp_surface_is_exact_and_inactive() {
    if !selected_windows_sources_available() {
        return;
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script
                .instructions
                .iter()
                .filter(|instruction| instruction.host_name == "SetTeamExp")
                .map(move |instruction| {
                    (
                        script.id.as_str(),
                        instruction.source_line,
                        instruction.raw.as_str(),
                        instruction.source_vm_reachable,
                        source_scanned_integer_or(instruction, 0, 0),
                    )
                })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        selected,
        [
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                117,
                "SetTeamExp(6)",
                true,
                6,
            ),
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                127,
                "SetTeamExp(1)",
                true,
                1,
            ),
            (
                r"task\自动运行\原始文件\未激活脚本（自动运行）.txt",
                488,
                "SetTeamExp(2)",
                true,
                2,
            ),
            (
                r"task\自动运行\原始文件\未激活脚本（自动运行）.txt",
                498,
                "SetTeamExp(1)",
                true,
                1,
            ),
        ]
    );
    assert!(selected.iter().all(|(script, ..)| {
        script.contains(r"\删除\") || script.contains(r"\未激活脚本")
    }));
}
#[test]
fn selected_server_map_npc_reset_surface_is_exact() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let calls = |host_name: &str| {
        ir.server_scripts
            .iter()
            .flat_map(|script| {
                script
                    .instructions
                    .iter()
                    .filter(|instruction| instruction.host_name == host_name)
                    .map(move |instruction| {
                        (
                            script.id.as_str(),
                            instruction.source_line,
                            instruction.raw.as_str(),
                            instruction.source_vm_reachable,
                            source_scanned_string_argument(instruction, 0, false)
                                .expect("selected literal map query"),
                        )
                    })
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        calls("LoadNpc"),
        [
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                88,
                r#"LoadNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                169,
                r#"LoadNpc("\比武场.map")"#,
                true,
                r"\比武场.map".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                343,
                r#"LoadNpc("\比武场.map")"#,
                true,
                r"\比武场.map".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                376,
                r#"LoadNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                1510,
                r#"LoadNpc("七星洞二层")"#,
                true,
                "七星洞二层".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                1550,
                r#"LoadNpc("七星洞二层")"#,
                true,
                "七星洞二层".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                326,
                r#"LoadNpc("\比武场.map")"#,
                true,
                r"\比武场.map".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                359,
                r#"LoadNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                1295,
                r#"LoadNpc("七星洞二层")"#,
                true,
                "七星洞二层".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                1335,
                r#"LoadNpc("七星洞二层")"#,
                true,
                "七星洞二层".into(),
            ),
        ]
    );
    assert_eq!(
        calls("FreeNpc"),
        [
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                105,
                r#"FreeNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                181,
                r#"FreeNpc("\比武场.map")"#,
                true,
                r"\比武场.map".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                355,
                r#"FreeNpc("\比武场.map")"#,
                true,
                r"\比武场.map".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                409,
                r#"FreeNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                431,
                r#"FreeNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\自动运行\原始文件\每分钟脚本.txt",
                456,
                r#"FreeNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                338,
                r#"FreeNpc("\比武场.map")"#,
                true,
                r"\比武场.map".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                392,
                r#"FreeNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                414,
                r#"FreeNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
            (
                r"task\自动运行\每分钟脚本.txt",
                439,
                r#"FreeNpc("花雨洞二层")"#,
                true,
                "花雨洞二层".into(),
            ),
        ]
    );
}
#[test]
fn selected_server_buy_item_for_map_surface_is_exact_and_catalogue_backed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let selected = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script
                .instructions
                .iter()
                .filter(|instruction| instruction.host_name == "BuyItemForMap")
                .map(move |instruction| {
                    (
                        script.id.as_str(),
                        instruction.source_line,
                        instruction.raw.as_str(),
                        instruction.source_vm_reachable,
                        source_scanned_string_argument(instruction, 0, false)
                            .expect("map item name"),
                        source_scanned_integer_or(instruction, 1, 0),
                        source_scanned_integer_or(instruction, 2, 1),
                    )
                })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        selected,
        [
            (
                r"task\结婚\发喜球.txt",
                3,
                "BuyItemForMap(\"喜球\",30,1)",
                true,
                "喜球".into(),
                30,
                1,
            ),
            (
                r"task\结婚\发喜糖.txt",
                3,
                "BuyItemForMap(\"喜糖\",30,1)",
                true,
                "喜糖".into(),
                30,
                1,
            ),
            (
                r"task\结婚\发红包.txt",
                8,
                "BuyItemForMap(\"红包\",30,1)",
                true,
                "红包".into(),
                30,
                1,
            ),
        ]
    );
    for name in ["喜球", "喜糖", "红包"] {
        let definition = items
            .definition(name)
            .unwrap_or_else(|| panic!("selected map item '{name}' is absent"));
        assert_eq!(
            definition.behavior.stack.limit,
            crate::items::SOURCE_STACK_LIMIT
        );
    }
}
#[test]
fn an_offline_trust_item_is_refused_and_stays_in_the_bag() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    for item_name in ["托管丹", "离线托管符"] {
        let script = ir
            .script(&format!("task/物品/{item_name}.txt"))
            .expect("item script");
        let selected_item = items.new_slot(item_name, 2).expect("item");
        let mut actor = PlayerState::default();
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

        // Act
        let advance = session
            .start_inner(
                &mut actor,
                TaskRuntime {
                    items: Some(&items),
                    skills: Some(&skills),
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect("the item answers");

        // Assert
        assert!(advance.complete, "{item_name}");
        assert_eq!(session.item_was_consumed(), Some(false), "{item_name}");
        assert_eq!(
            actor.inventory.bag[0].as_ref().map(|item| item.quantity),
            Some(2),
            "{item_name}"
        );
        assert_eq!(
            advance.effects.system_messages,
            ["离线托管已取消，这个物品不能再使用"],
            "{item_name}"
        );
    }
}
#[test]
fn selected_server_add_manage_time_surface_is_exact_and_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script
                .instructions
                .iter()
                .filter(|instruction| instruction.host_name == "AddManageTime")
                .map(move |instruction| {
                    (
                        script.id.as_str(),
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.as_str(),
                        source_scanned_integer_or(instruction, 0, i64::MIN),
                        instruction,
                    )
                })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        selected
            .iter()
            .map(|(id, path, line, raw, hours, _)| (*id, *path, *line, *raw, *hours))
            .collect::<Vec<_>>(),
        [
            (
                r"task\物品\托管丹.txt",
                r"\Task\物品\托管丹.txt",
                3,
                "AddManageTime(24)",
                24,
            ),
            (
                r"task\物品\离线托管丹.txt",
                r"\Task\物品\离线托管丹.txt",
                3,
                "AddManageTime(24)",
                24,
            ),
            (
                r"task\物品\离线托管符.txt",
                r"\Task\物品\离线托管符.txt",
                3,
                "AddManageTime(1)",
                1,
            ),
        ],
    );

    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut strings = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    for (_, _, _, _, hours, instruction) in selected {
        assert!(matches!(hours, 1 | 24));
        assert_eq!(
            host.invoke_maps(instruction, &mut variables, &mut strings)
                .expect("selected AddManageTime"),
            HostControl::Continue,
        );
        assert!(!host.mutated);
        assert_eq!(
            host.effects.system_messages,
            ["离线托管已取消，这个物品不能再使用"],
        );
        host.effects = TaskMutationEffects::default();
    }

    let mut forged = row("host_call", 3);
    forged.host_name = "AddManageTime".into();
    forged.arguments = vec![argument("integer", "2", serde_json::json!(2))];
    let error = host
        .invoke_maps(&forged, &mut variables, &mut strings)
        .expect_err("unselected manage-time value must fail closed");
    assert!(error
        .to_string()
        .contains("unsupported selected AddManageTime value 2"));
}
#[test]
fn selected_server_online_reward_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(
                    instruction.host_name.as_str(),
                    "GiveAwardItem" | "OnlineTime"
                )
            {
                continue;
            }
            let arguments = instruction
                .arguments
                .iter()
                .map(|argument| argument.raw.clone())
                .collect::<Vec<_>>();
            calls.push((
                script.id.clone(),
                instruction.source_line,
                instruction.host_name.clone(),
                arguments,
            ));
        }
    }

    assert_eq!(
        calls,
        vec![
            (
                "task\\杭州城\\给奖券.txt".into(),
                13,
                "GiveAwardItem".into(),
                vec!["3600".into(), "\"新年奖券\"".into(), "1".into()],
            ),
            (
                "task\\杭州城\\给问题.txt".into(),
                13,
                "GiveAwardItem".into(),
                vec!["1800".into(), "\"题卷\"".into(), "1".into()],
            ),
            (
                "task\\活动\\删除\\领取百问券.txt".into(),
                11,
                "GiveAwardItem".into(),
                vec!["3600".into(), "\"百问券\"".into(), "1".into()],
            ),
            (
                "task\\活动\\领取仙侣结.txt".into(),
                3,
                "GiveAwardItem".into(),
                vec!["3600".into(), "\"仙侣结\"".into(), "1".into(), "1".into(),],
            ),
            (
                "task\\活动\\领取仙侣结.txt".into(),
                5,
                "OnlineTime".into(),
                vec![],
            ),
        ]
    );
}
#[test]
fn selected_online_reward_script_executes_both_windows_hosts() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let script = ir
        .script("task/活动/领取仙侣结.txt")
        .expect("selected online reward script");
    let mut player = PlayerState {
        online_time_secs: 7_500,
        award_time_secs: 0,
        ..PlayerState::default()
    };
    let mut session = TaskDialogueSession::new(script, "online-reward".into(), &player)
        .expect("online reward session");

    let advance = session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &ir)
        .expect("execute selected online reward script");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert_eq!(player.award_time_secs, 7_200);
    assert_eq!(
        player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|item| item.name == "仙侣结" && item.bound)
            .map(|item| item.quantity)
            .sum::<u16>(),
        2
    );
    assert_eq!(
        advance.effects.system_messages,
        [
            "自从上次领奖后，你共在线2小时5分钟",
            "你的总在线时间为：2小时5分钟",
        ]
    );
    assert_eq!(advance.world_actions.len(), 1);
    assert_actor_effect(&advance.world_actions[0], "效果/任务/002");
}
#[test]
fn source_quest_points_are_durable_clamped_and_emit_exact_feedback() {
    let mut player = PlayerState {
        quest_points: 995,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetQuestPoint",
        vec![argument("variable", "Point", serde_json::Value::Null)],
    );
    assert_eq!(variables["Point"], 995);
    assert!(!host.mutated);

    for (delta, expected, text) in [
        (10, 1_000, "增加10文采，目前总文采：1000"),
        (-1_500, 0, "减少1500文采，目前总文采：0"),
        (0, 0, "目前总文采：0"),
    ] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "AddQuestPoint",
            vec![argument(
                "integer",
                &delta.to_string(),
                serde_json::json!(delta),
            )],
        );
        assert_eq!(host.player.quest_points, expected);
        assert_eq!(
            host.effects.system_messages.last().map(String::as_str),
            Some(text)
        );
    }
    assert!(host.mutated);
    assert_eq!(host.effects.system_messages.len(), 3);
    assert!(!host.effects.state_changed);
    assert!(host.world_actions.is_empty());

    let saved = serde_json::to_vec(&*host.player).expect("serialize quest points");
    let restored: PlayerState =
        serde_json::from_slice(&saved).expect("restore quest points from character save");
    assert_eq!(restored.quest_points, 0);
}
#[test]
fn selected_server_quest_point_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut get_targets = HashMap::<String, usize>::new();
    let mut deltas = HashMap::<i64, usize>::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "GetQuestPoint" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    let target = instruction.arguments[0]
                        .variable()
                        .expect("GetQuestPoint result variable");
                    *get_targets.entry(target.to_string()).or_default() += 1;
                }
                "AddQuestPoint" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    *deltas
                        .entry(source_scanned_integer_or(instruction, 0, i64::MIN))
                        .or_default() += 1;
                }
                _ => {}
            }
        }
    }

    assert_eq!(
        get_targets,
        HashMap::from([("tmp".into(), 3), ("Tmp".into(), 1)])
    );
    assert_eq!(
        deltas,
        HashMap::from([
            (-1_000, 1),
            (-200, 1),
            (-100, 1),
            (-10, 1),
            (0, 1),
            (10, 1),
            (30, 3),
            (100, 5),
        ])
    );
    assert_eq!(get_targets.values().sum::<usize>(), 4);
    assert_eq!(deltas.values().sum::<usize>(), 14);
}
#[test]
fn source_spc_timer_uses_the_shared_connection_local_one_second_timer() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState::default();
    player.effects.item_use_cooldown = 5;
    let durable_before = serde_json::to_vec(&player).expect("durable timer checkpoint");
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetSpcTime",
        vec![argument("variable", "Time", serde_json::Value::Null)],
    );
    assert_eq!(variables["Time"], 5);
    assert!(!host.mutated);

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetSpcTime",
        vec![argument("integer", "2", serde_json::json!(2))],
    );
    assert_eq!(host.player.effects.item_use_cooldown, 2);
    assert!(host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert!(host.world_actions.is_empty());

    crate::effects::tick_player_effects(host.player, &skills, 1);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetSpcTime",
        vec![argument("variable", "AfterTick", serde_json::Value::Null)],
    );
    assert_eq!(variables["AfterTick"], 1);
    assert_eq!(
        serde_json::to_vec(&*host.player).expect("durable timer result"),
        durable_before,
        "source m_Timer is reset by reconnect rather than persisted"
    );
}
#[test]
fn source_spc_timer_assignment_rolls_back_with_a_failed_vm_advance() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut set = row("host_call", 2);
    set.host_name = "SetSpcTime".into();
    set.arguments = vec![argument("integer", "20", serde_json::json!(20))];
    let mut unsupported = row("host_call", 3);
    unsupported.host_name = "UnimplementedAfterSpcTimer".into();
    let script = fixture_script(vec![proc, set, unsupported]);
    let mut player = PlayerState::default();
    player.effects.item_use_cooldown = 4;
    let mut session = TaskDialogueSession::new(&script, "timer-npc".into(), &player)
        .expect("source timer session");

    let error = session
        .start(&mut player)
        .expect_err("later host must reject the advance");
    assert!(error.to_string().contains("UnimplementedAfterSpcTimer"));
    assert_eq!(player.effects.item_use_cooldown, 4);
}
#[test]
fn selected_server_spc_timer_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = HashMap::<String, (usize, Vec<i64>)>::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(instruction.host_name.as_str(), "GetSpcTime" | "SetSpcTime")
            {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            let entry = calls.entry(script.id.clone()).or_default();
            if instruction.host_name == "GetSpcTime" {
                assert_eq!(instruction.arguments[0].variable(), Some("Time"));
                entry.0 += 1;
            } else {
                let value = source_scanned_integer_or(instruction, 0, i64::MIN);
                assert_ne!(value, i64::MIN);
                entry.1.push(value);
            }
        }
    }
    for (_, values) in calls.values_mut() {
        values.sort_unstable();
    }

    assert_eq!(
        calls,
        HashMap::from([
            ("task\\宝洞\\魔魄奖励.txt".into(), (1, vec![2])),
            ("task\\活动\\上缴奖励脚本.txt".into(), (1, vec![2])),
            ("task\\活动\\五行幻石兑换脚本.txt".into(), (1, vec![2])),
            (
                "task\\活动\\删除\\张诚\\饺子贺新春奖励.txt".into(),
                (1, vec![2]),
            ),
            (
                "task\\活动\\删除\\抽奖\\抽奖元神随机奖励.txt".into(),
                (1, vec![4]),
            ),
            (
                "task\\活动\\删除\\抽奖\\抽奖经验随机奖励.txt".into(),
                (1, vec![4]),
            ),
            (
                "task\\活动\\删除\\抽奖\\抽奖随机道具奖励.txt".into(),
                (1, vec![2]),
            ),
            ("task\\活动\\寿星的奖励.txt".into(), (1, vec![3])),
            ("task\\活动\\知识竞赛题目.txt".into(), (0, vec![20])),
            ("task\\活动\\知识问答题目.txt".into(), (0, vec![20])),
            ("task\\活动\\装备强化.txt".into(), (1, vec![0])),
            ("task\\活动\\试炼石元神.txt".into(), (1, vec![2])),
            ("task\\活动\\试炼石经验.txt".into(), (1, vec![2])),
            ("task\\活动\\试炼石随机.txt".into(), (1, vec![2])),
        ])
    );
    assert_eq!(calls.values().map(|entry| entry.0).sum::<usize>(), 12);
    assert_eq!(calls.values().map(|entry| entry.1.len()).sum::<usize>(), 14);
}
#[test]
fn source_spc_in_trap_uses_current_map_quad_geometry_without_mutation() {
    let portals = crate::teleport::SourcePortalCatalogue::test_region(
        "portal/region/source-trap-query",
        "测试地图",
        [[100, 100], [50, 150], [100, 200], [150, 150]],
        "远程地图",
        1_000,
        1_000,
        3,
        0,
    );
    let mut player = PlayerState {
        map: "测试地图".into(),
        x: 100,
        y: 150,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.portals = Some(&portals);

    invoke_player_host(
        &mut host,
        &mut variables,
        "SpcInTrap",
        vec![argument("variable", "In", serde_json::Value::Null)],
    );
    assert_eq!(variables["In"], 1);

    host.player.x = 50;
    host.player.y = 100;
    invoke_player_host(
        &mut host,
        &mut variables,
        "SpcInTrap",
        vec![argument("variable", "In", serde_json::Value::Null)],
    );
    assert_eq!(variables["In"], 0, "bounding-box corner is outside");

    host.player.x = 50;
    host.player.y = 150;
    invoke_player_host(
        &mut host,
        &mut variables,
        "SpcInTrap",
        vec![argument("variable", "In", serde_json::Value::Null)],
    );
    assert_eq!(variables["In"], 1, "source quad edges are inside");

    host.player.map = "远程地图".into();
    invoke_player_host(
        &mut host,
        &mut variables,
        "SpcInTrap",
        vec![argument("variable", "In", serde_json::Value::Null)],
    );
    assert_eq!(variables["In"], 0, "only the current map is scanned");
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn selected_server_spc_in_trap_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut lines = Vec::new();
    let mut call_count = 0;

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "SpcInTrap" {
                continue;
            }
            call_count += 1;
            assert_eq!(instruction.arguments.len(), 1);
            assert_eq!(instruction.arguments[0].variable(), Some("In"));
            if script.id == "task\\活动\\迷宫活动.txt" {
                lines.push(instruction.source_line);
            }
        }
    }

    assert_eq!(call_count, 179);
    assert_eq!(
        lines,
        [
            1_395, 1_406, 1_418, 1_430, 1_442, 1_454, 1_466, 1_478, 1_489, 1_500, 1_511, 1_522,
            1_533, 1_544, 1_555, 1_566, 1_577, 1_600,
        ]
    );
}
#[test]
fn selected_source_identity_and_flower_host_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = [
        "GetMenpai",
        "GetFlower",
        "GetMaster",
        "GetPrentice",
        "SetFlower",
        "ClearFlower",
        "SetTeamFlower",
    ];
    let mut counts = HashMap::<(String, String), usize>::new();

    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !selected.contains(&instruction.host_name.as_str())
            {
                continue;
            }
            *counts
                .entry((script.runtime.clone(), instruction.host_name.clone()))
                .or_default() += 1;
            match (script.runtime.as_str(), instruction.host_name.as_str()) {
                ("client", "GetMenpai") => {
                    assert_eq!(instruction.arguments.len(), 2);
                    assert!(instruction.arguments[0].string().is_some());
                    assert!(instruction.arguments[1].variable().is_some());
                }
                (_, "SetFlower" | "ClearFlower" | "SetTeamFlower") => {
                    assert!(instruction.arguments.is_empty())
                }
                (_, _) => {
                    assert_eq!(instruction.arguments.len(), 1);
                    assert!(instruction.arguments[0].variable().is_some());
                }
            }
        }
    }

    assert_eq!(
        counts,
        HashMap::from([
            (("client".into(), "GetMenpai".into()), 2),
            (("client".into(), "GetFlower".into()), 2),
            (("client".into(), "GetMaster".into()), 1),
            (("client".into(), "GetPrentice".into()), 1),
            (("server".into(), "GetMenpai".into()), 2),
            (("server".into(), "GetFlower".into()), 2),
            (("server".into(), "GetMaster".into()), 3),
            (("server".into(), "GetPrentice".into()), 3),
            (("server".into(), "SetFlower".into()), 7),
            (("server".into(), "ClearFlower".into()), 6),
            (("server".into(), "SetTeamFlower".into()), 2),
        ])
    );
}
#[test]
fn source_flag_hosts_are_additive_and_favor_observes_the_double_flag() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    for (name, flag, seconds) in [
        ("SetFlagTime", 11, 120),
        ("AddFlagTime", 11, 30),
        ("SetFlagTime", 4, 60),
    ] {
        invoke_player_host(
            &mut host,
            &mut variables,
            name,
            vec![
                argument("integer", "", serde_json::json!(flag)),
                argument("integer", "", serde_json::json!(seconds)),
            ],
        );
    }
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddFavor",
        vec![argument("integer", "", serde_json::json!(7))],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetFlagTime",
        vec![
            argument("integer", "", serde_json::json!(11)),
            argument("variable", "attack_flag", serde_json::Value::Null),
        ],
    );
    assert_eq!(host.player.source_flags[11], 150);
    assert_eq!(variables["attack_flag"], 150);
    assert_eq!(host.player.favor, 14);
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(host.effects.attributes_changed);
}
#[test]
fn source_string_and_elapsed_time_hosts_preserve_typed_namespaces() {
    let now = chrono::Local::now().naive_local();
    assert_eq!(source_strcmp("青岚", "青岚").unwrap(), 0);
    assert_ne!(source_strcmp("青岚", "青蓝").unwrap(), 0);
    assert_eq!(
        source_elapsed_seconds(
            now,
            &source_datetime_string(now - chrono::Duration::seconds(65))
        ),
        65,
    );

    let mut player = PlayerState::default();
    player.task_strings.insert(
        "旧时间".into(),
        source_datetime_string(now - chrono::Duration::seconds(65)),
    );
    let mut variables = HashMap::new();
    let mut strings = HashMap::from([("答案".into(), "青岚".into())]);
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "CompString",
        vec![
            argument("variable", "答案", serde_json::Value::Null),
            argument("string", "青岚", serde_json::json!("青岚")),
            argument("variable", "比较", serde_json::Value::Null),
        ],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetPassTime",
        vec![
            argument("variable", "旧时间", serde_json::Value::Null),
            argument("variable", "经过", serde_json::Value::Null),
        ],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetCurrTime",
        vec![argument("variable", "当前", serde_json::Value::Null)],
    );
    assert_eq!(variables["比较"], 0);
    assert!((65..=66).contains(&variables["经过"]));
    assert_eq!(host.player.task_strings["当前"], strings["当前"]);
    assert!(
        source_date_time_or(&strings["当前"], now)
            .signed_duration_since(now)
            .num_seconds()
            .abs()
            <= 1
    );
    assert!(host.mutated);

    let mut client_player = PlayerState::default();
    let mut client_variables = HashMap::new();
    let mut client_strings = HashMap::new();
    let mut client_host = PlayerTaskHost::new(&mut client_player);
    client_host.persist_current_time = false;
    invoke_player_host_with_strings(
        &mut client_host,
        &mut client_variables,
        &mut client_strings,
        "GetCurrTime",
        vec![argument("variable", "临时", serde_json::Value::Null)],
    );
    invoke_player_host_with_strings(
        &mut client_host,
        &mut client_variables,
        &mut client_strings,
        "GetPassTime",
        vec![
            argument("variable", "临时", serde_json::Value::Null),
            argument("variable", "临时经过", serde_json::Value::Null),
        ],
    );
    assert!(client_host.player.task_strings.is_empty());
    assert!(!client_host.mutated);
    assert!(client_variables["临时经过"] <= 1);
}
#[test]
fn server_current_time_binds_and_restarts_the_following_timed_task_step() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(&mut player, "渡仙之法", "渡仙之法", 1, false)
        .unwrap();
    let mut variables = HashMap::new();
    let mut strings = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.catalogue = Some(&objectives);

    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetCurrTime",
        vec![argument("variable", "lut", serde_json::Value::Null)],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "SetTaskLog",
        vec![
            argument("variable", "渡仙之法", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(2)),
        ],
    );
    let id = "source-timer:渡仙之法:2";
    let first = host.player.task_state.presentation_timers[id].clone();
    assert_eq!(first.source_key, "lut");
    assert_eq!(first.duration_seconds, 900);
    assert_eq!(
        first.deadline_epoch_seconds,
        first.started_at_epoch_seconds + 900,
    );
    assert!(first.reliability_deviation);

    {
        let timer = host
            .player
            .task_state
            .presentation_timers
            .get_mut(id)
            .unwrap();
        timer.started_at_epoch_seconds -= 100;
        timer.deadline_epoch_seconds -= 100;
    }
    host.player
        .task_state
        .objectives
        .get_mut(id)
        .unwrap()
        .progress = 100;
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetCurrTime",
        vec![argument("variable", "lut", serde_json::Value::Null)],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "SetTaskLog",
        vec![
            argument("variable", "渡仙之法", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(2)),
        ],
    );
    let restarted = &host.player.task_state.presentation_timers[id];
    assert!(restarted.started_at_epoch_seconds > first.started_at_epoch_seconds - 100);
    assert_eq!(host.player.task_state.objectives[id].progress, 0);
    assert!(!host.player.task_state.objectives[id].complete);
}
#[test]
fn source_calendar_hosts_preserve_delphi_ranges_comparisons_and_fallbacks() {
    assert_eq!(
        source_time("9:05"),
        chrono::NaiveTime::from_hms_opt(9, 5, 0)
    );
    assert_eq!(
        source_time("12:00:30"),
        chrono::NaiveTime::from_hms_opt(12, 0, 30)
    );
    assert_eq!(source_clock_value("24:00"), Some(SOURCE_DAY_NANOS));
    assert_eq!(
        source_date("2007-3-3"),
        chrono::NaiveDate::from_ymd_opt(2007, 3, 3)
    );
    let fallback = chrono::NaiveDate::from_ymd_opt(2026, 7, 22)
        .unwrap()
        .and_hms_opt(16, 30, 0)
        .unwrap();
    assert_eq!(
        source_date_time_or("2013-07-01", fallback),
        chrono::NaiveDate::from_ymd_opt(2013, 7, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    );
    assert_eq!(
        source_date_time_or("2013-07-01 0:00:00", fallback),
        chrono::NaiveDate::from_ymd_opt(2013, 7, 1)
            .unwrap()
            .and_hms_opt(0, 0, 0)
            .unwrap()
    );
    assert_eq!(source_date_time_or("invalid", fallback), fallback);

    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(
        &mut host,
        &mut variables,
        "CheckTime",
        vec![
            argument("string", "00:00", serde_json::json!("00:00")),
            argument("string", "24:00", serde_json::json!("24:00")),
            argument("variable", "in_day", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "CheckDate",
        vec![
            argument("string", "invalid", serde_json::json!("invalid")),
            argument("string", "invalid", serde_json::json!("invalid")),
            argument("variable", "fallback_date", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "CompTime",
        vec![
            argument("string", "invalid", serde_json::json!("invalid")),
            argument("variable", "fallback_time", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "CompDateTime",
        vec![
            argument("string", "invalid", serde_json::json!("invalid")),
            argument("variable", "fallback_date_time", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "DayOfWeek",
        vec![argument("variable", "weekday", serde_json::Value::Null)],
    );

    assert_eq!(variables["in_day"], 1);
    assert_eq!(variables["fallback_date"], 1);
    assert_eq!(variables["fallback_time"], 0);
    assert_eq!(variables["fallback_date_time"], 0);
    assert!((1..=7).contains(&variables["weekday"]));
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn source_calendar_hosts_use_the_authoritative_injected_world_clock() {
    // Arrange
    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let sunday = chrono::Local
        .with_ymd_and_hms(2026, 9, 6, 9, 1, 0)
        .single()
        .expect("unambiguous selected-server Sunday");
    host.source_unix_ms =
        Some(u64::try_from(sunday.timestamp_millis()).expect("positive fixture Unix time"));

    // Act
    invoke_player_host(
        &mut host,
        &mut variables,
        "CheckTime",
        vec![
            argument("string", "9:00", serde_json::json!("9:00")),
            argument("string", "9:05", serde_json::json!("9:05")),
            argument("variable", "active", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "DayOfWeek",
        vec![argument("variable", "weekday", serde_json::Value::Null)],
    );

    // Assert
    assert_eq!(variables["active"], 1);
    assert_eq!(variables["weekday"], 7);
}
#[test]
fn selected_mirror_task_handoffs_commit_original_item_and_reward_actions() {
    const TASK: &str = "【启缘篇】东施借镜";
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(&mut player, TASK, TASK, 0, false).unwrap();
    crate::task_state::set_source_var(&mut player, "东施借镜", 1).unwrap();

    let yan = ir
        .script("talk/杭州城/颜碧玉.txt")
        .expect("颜碧玉 client script");
    let mut yan_session =
        TaskDialogueSession::new(yan, "yan-biyu".into(), &player).expect("颜碧玉 session");
    let advance = yan_session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &ir)
        .expect("start mirror handoff");
    let end = continue_source_lines(
        &mut yan_session,
        advance,
        &mut player,
        &objectives,
        &items,
        &skills,
        &ir,
    )
    .expect("finish mirror handoff");
    assert!(end.complete);
    assert!(end.effects.inventory_changed);
    assert_eq!(crate::task_state::source_log(&player, TASK), 1);
    assert_eq!(player.task_vars.get("东施借镜"), Some(&2));
    assert_eq!(
        player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|item| item.name == "铜镜")
            .map(|item| item.quantity)
            .sum::<u16>(),
        1
    );

    let before_gold = player.gold;
    let dongshi = ir
        .script("talk/杭州城/东施.txt")
        .expect("东施 client script");
    let mut dongshi_session =
        TaskDialogueSession::new(dongshi, "dongshi".into(), &player).expect("东施 session");
    let advance = dongshi_session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &ir)
        .expect("start completion dialogue");
    let end = continue_source_lines(
        &mut dongshi_session,
        advance,
        &mut player,
        &objectives,
        &items,
        &skills,
        &ir,
    )
    .expect("finish completion handoff");
    assert!(end.complete);
    assert!(end.effects.inventory_changed);
    assert!(end.effects.gold_changed);
    assert!(end.effects.fame_changed);
    assert!(end.effects.state_changed);
    assert_eq!(player.gold, before_gold + 20);
    assert_eq!(player.fame, 1);
    assert_eq!(player.exp, 6_500);
    assert_eq!(crate::task_state::source_log(&player, TASK), 2);
    assert_eq!(player.task_vars.get("东施借镜"), Some(&3));
    assert_eq!(
        player.task_state.records[TASK].status,
        xlqy3_shared::models::TaskLifecycleStatus::Completed
    );
    assert_eq!(player.task_state.records[TASK].completion_count, 1);
    assert!(!player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "铜镜"));
    let medicine = player
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|item| item.name == "止血散")
        .expect("source medicine reward");
    assert_eq!(medicine.quantity, 3);
    let weapon = player
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|item| item.name == "金鳞刀")
        .expect("male Buddhist/default source weapon");
    assert_eq!((weapon.item_class, weapon.quality), (1, 0));
    assert_eq!(weapon.appearance_flags, 7_340_032);
    assert!(weapon.bound);
}
