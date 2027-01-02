#![cfg(test)]

use super::*;

#[test]
fn task_screen_fade_emits_nonblocking_delayed_recovery_when_client_script_ends_dark() {
    let script = fade_fixture("client", "FadeOut", false);
    let mut player = PlayerState::default();
    let mut session =
        TaskDialogueSession::new(&script, "fade/recovery".into(), &player).unwrap();
    session.start(&mut player).expect("start recovery FadeOut");
    let (interaction_id, fade_id) = {
        let pending = session.pending_screen_fade.as_mut().unwrap();
        pending.deadline = Instant::now();
        (pending.interaction_id.clone(), pending.fade_id.clone())
    };
    let completed = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            Instant::now(),
        )
        .expect("complete dark script");
    let ScreenFadeCompletion::Advanced(advance) = completed else {
        panic!("dark script did not advance");
    };
    assert!(advance.complete);
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::End,
            ..
        })
    ));
    assert!(matches!(
        advance.presentation_messages.as_slice(),
        [S2cMsg::ScreenFade {
            from_level: 0,
            target_level: 32,
            step_ms: 40,
            first_step_immediate: false,
            requires_completion: false,
            ..
        }]
    ));
    let recovery_started_at = session
        .connection_screen_fade()
        .recovery_started_at
        .expect("automatic recovery clock");
    assert_eq!(
        session
            .connection_screen_fade()
            .level_at(recovery_started_at + Duration::from_millis(39)),
        0
    );
    assert_eq!(
        session
            .connection_screen_fade()
            .level_at(recovery_started_at + Duration::from_millis(40)),
        1
    );
}
#[test]
fn task_screen_fade_preserves_qixing_truncated_prefix_then_recovers() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let script = ir
        .script("talk/七星洞/传送.txt")
        .expect("selected truncated 七星洞 client script");
    assert_eq!(script.runtime, "client");
    assert_eq!(script.source_vm_parse_status, "source-vm-truncated");
    assert_eq!(script.source_vm_first_invalid_line, Some(4));

    let mut gated_player = PlayerState::default();
    let mut gated =
        TaskDialogueSession::new(script, "fade/qixing-gated".into(), &gated_player).unwrap();
    // The loaded prefix has no EndIf (it was after the invalid LoadMap
    // line), so KmScript::DoIf reports "No Matched EndIf" and runs the
    // next line: even a gated player gets the FadeOut.
    let gated_start = gated
        .start(&mut gated_player)
        .expect("run the selected fade prefix before 魔种初踪 step two");
    assert!(!gated_start.complete);
    assert!(matches!(
        gated_start.message,
        Some(S2cMsg::ScreenFade {
            target_level: 0,
            ..
        })
    ));
    assert!(gated.pending_screen_fade.is_some());

    let mut player = PlayerState::default();
    player.task_vars.insert("魔种初踪".into(), 2);
    let mut session = TaskDialogueSession::new(script, "fade/qixing".into(), &player).unwrap();
    session.apply_connection_screen_fade(&SourceScreenFadeState::from_level(1).unwrap());
    let first = session
        .start(&mut player)
        .expect("execute selected fade prefix at 魔种初踪 step two");
    let (interaction_id, fade_id) = match first.message {
        Some(S2cMsg::ScreenFade {
            interaction_id,
            fade_id,
            from_level: 1,
            target_level: 0,
            ..
        }) => (interaction_id, fade_id),
        other => panic!("unexpected 七星洞 fade prefix: {other:#?}"),
    };
    session
        .pending_screen_fade
        .as_mut()
        .expect("七星洞 fade capability")
        .deadline = Instant::now();
    let completion = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            Instant::now(),
        )
        .expect("finish selected truncated fade prefix");
    let ScreenFadeCompletion::Advanced(advance) = completion else {
        panic!("七星洞 parser boundary did not complete");
    };
    assert!(advance.complete);
    assert!(matches!(
        advance.presentation_messages.as_slice(),
        [S2cMsg::ScreenFade {
            from_level: 0,
            target_level: 32,
            first_step_immediate: false,
            requires_completion: false,
            ..
        }]
    ));
    assert!(
        !advance.effects.travel_changed,
        "the invalid selected client LoadMap must not be invented"
    );
    assert!(advance.world_actions.is_empty());
}
#[test]
fn source_sleep_suspends_for_client_activation_ticks_without_browser_frame() {
    let build_script = |ticks: i64| {
        let mut proc = row("proc", 1);
        proc.name = "Main".into();
        let mut sleep = row("host_call", 2);
        sleep.host_name = "Sleep".into();
        let mut count = argument("integer", "", serde_json::json!(ticks));
        count.raw = ticks.to_string();
        sleep.arguments = vec![count];
        let mut dialogue = row("dialogue", 3);
        dialogue.id = format!("after-sleep-{ticks}");
        dialogue.speaker = "计时人".into();
        dialogue.text = "等待结束".into();
        fixture_script(vec![proc, sleep, dialogue, row("end_proc", 4)])
    };

    let mut player = PlayerState::default();
    let checkpoint = serde_json::to_value(&player).unwrap();
    let mut session = TaskDialogueSession::new(&build_script(3), "sleep/test".into(), &player)
        .expect("source Sleep session");
    let started_at = Instant::now();
    let suspended = session.start(&mut player).expect("suspend source Sleep");
    let returned_at = Instant::now();
    let deadline = session
        .source_sleep_deadline()
        .expect("source Sleep deadline");
    assert!(suspended.message.is_none(), "Sleep emits no browser node");
    assert!(!suspended.complete);
    assert!(!suspended.mutated);
    assert_eq!(suspended.effects, TaskMutationEffects::default());
    assert!(suspended.world_actions.is_empty());
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);
    assert!(
        deadline >= started_at + Duration::from_millis(120)
            && deadline <= returned_at + Duration::from_millis(120),
        "Sleep(3) must wait three 40 ms client activations",
    );

    assert!(session
        .resume_source_sleep_inner(
            &mut player,
            TaskRuntime::default(),
            deadline - Duration::from_millis(1),
        )
        .is_err());
    assert_eq!(session.source_sleep_deadline(), Some(deadline));
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);

    let resumed = session
        .resume_source_sleep_inner(&mut player, TaskRuntime::default(), deadline)
        .expect("resume elapsed source Sleep");
    assert!(session.source_sleep_deadline().is_none());
    assert!(matches!(
        resumed.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ref speaker,
            ref text,
            ..
        }) if speaker == "计时人" && text == "等待结束"
    ));
    assert!(!resumed.mutated);
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);

    let mut zero = TaskDialogueSession::new(&build_script(0), "sleep/zero".into(), &player)
        .expect("zero source Sleep session");
    let zero_started = Instant::now();
    let zero_advance = zero.start(&mut player).expect("minimum source Sleep");
    assert!(zero_advance.message.is_none());
    assert!(
        zero.source_sleep_deadline().unwrap() >= zero_started + Duration::from_millis(40),
        "the first source call suspends even when its count is nonpositive",
    );
}
#[test]
fn a_revive_script_goes_on_when_its_player_lives_already() {
    // Arrange: revived by somebody else while the script slept
    let mut player = PlayerState::default();
    let mut session = sleeping_command("复活", "0", &player);
    session.start(&mut player).unwrap();
    let deadline = session.source_sleep_deadline().unwrap();

    // Act
    let resumed = session
        .resume_source_sleep_inner(&mut player, TaskRuntime::default(), deadline)
        .unwrap();

    // Assert
    assert!(session.source_sleep_deadline().is_none());
    assert!(matches!(
        resumed.message,
        Some(S2cMsg::DialogueNode { ref text, .. }) if text == "继续"
    ));
}
#[test]
fn a_timer_that_keeps_failing_waits_longer_each_time() {
    // Arrange
    let mut player = PlayerState::default();
    let mut session = sleeping_command("没有的命令", "", &player);
    session.start(&mut player).unwrap();
    let mut now = session.source_sleep_deadline().unwrap();

    // Act
    let mut waits = Vec::new();
    while session
        .resume_source_sleep_inner(&mut player, TaskRuntime::default(), now)
        .is_err()
        && session.postpone_failed_timers(now)
    {
        let next = session.source_sleep_deadline().unwrap();
        waits.push((next - now).as_millis());
        now = next;
    }

    // Assert
    assert_eq!(waits, [100, 400, 1600, 6400]);
}
#[test]
fn selected_get_task_log_raw_suffixes_follow_original_get_param_var_boundary() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let raw_calls = ir
        .client_scripts
        .iter()
        .chain(&ir.server_scripts)
        .flat_map(|script| {
            script.instructions.iter().filter_map(move |instruction| {
                (instruction.source_vm_reachable
                    && instruction.host_name == "GetTaskLog"
                    && instruction
                        .arguments
                        .first()
                        .is_some_and(|argument| argument.kind == "raw"))
                .then_some((script, instruction))
            })
        })
        .collect::<Vec<_>>();

    assert_eq!(
        raw_calls.len(),
        14,
        "selected raw GetTaskLog surface changed"
    );
    let expected = HashMap::from([
        ("task\\主线任务\\文龙的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\妙善的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\天涯的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\巧姑的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\方竹的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\王维的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\红叶居士的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\赵大侠的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\元元师太的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\文丑丑的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\浪翻云的奖励.txt", "秋风鸿雁"),
        ("task\\主线任务\\魔云上师的奖励.txt", "秋风鸿雁"),
        ("task\\杭州城\\帮助凤仙的奖励.txt", "帮助凤仙"),
        ("task\\杭州城\\情侣任务2.txt", "两小无猜"),
    ]);
    for (script, instruction) in raw_calls {
        let expected_name = expected
            .get(script.id.as_str())
            .unwrap_or_else(|| panic!("unexpected raw GetTaskLog in {}", script.id));
        assert_eq!(
            argument_source_variable_name(instruction, 0).expect("source GetParamVar token"),
            *expected_name,
            "{}:{}",
            script.virtual_path,
            instruction.source_line,
        );
        assert_eq!(
            source_task_context(script).as_deref(),
            Some(*expected_name),
            "{}",
            script.virtual_path,
        );
    }
}
#[test]
fn selected_long_wen_letter_handoff_commits_before_source_sleep_and_resumes() {
    const TASK: &str = "秋风鸿雁";
    const LETTER: &str = "慧明方丈的信";

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let crafting = crate::crafting::CraftingCatalogue::load(&data, &items).expect("crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let flowers = crate::flowers::SourceFlowerCatalogue::default();
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();

    let mut map = crate::world::MapInstance::new("仙霞岭".into());
    map.npcs.push(task_test_npc(
        "龙文",
        2_360,
        467,
        xlqy3_shared::models::EntityState::Stand,
    ));
    let maps = HashMap::from([("仙霞岭".into(), map)]);

    let mut player = PlayerState {
        name: "青岚".into(),
        map: "仙霞岭".into(),
        x: 2_528,
        y: 560,
        ..PlayerState::default()
    };
    crate::task_state::activate_from_source(&mut player, TASK, TASK, 1, false)
        .expect("activate autumn letter task");
    crate::task_state::set_source_var(&mut player, TASK, 1)
        .expect("select first letter recipient");
    let letters = items
        .new_source_slot(LETTER, 12)
        .expect("source autumn letters");
    crate::inventory::receive_source_item(&mut player.inventory, &items, letters)
        .expect("receive autumn letters");

    let script = ir
        .script("talk/仙霞岭/龙文.txt")
        .expect("selected 龙文 client script");
    let mut session =
        TaskDialogueSession::new(script, "long-wen".into(), &player).expect("龙文 session");
    let mut advance = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &maps,
            &portals,
            &flowers,
            &mut rewards,
        )
        .expect("start 龙文 letter handoff");

    let expected_lines = [
        "请问你是龙文吗？",
        "正是在下。请问有什么事吗？",
        "这是慧明方丈要我交给你的信。",
        "哦，谢谢你啊。",
    ];
    for expected in expected_lines {
        let Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Line,
            ref text,
            ..
        }) = advance.message
        else {
            panic!("龙文 dialogue did not yield expected line '{expected}'");
        };
        assert_eq!(text, expected);
        advance = session
            .respond_with_world_runtime(
                &interaction_id,
                &node_id,
                DialogueResponseKind::Continue,
                "",
                &mut player,
                &objectives,
                &items,
                &crafting,
                &skills,
                &ir,
                &maps,
                &portals,
                &flowers,
                &mut rewards,
            )
            .expect("continue 龙文 letter handoff");
    }

    let deadline = session
        .source_sleep_deadline()
        .expect("龙文 source Sleep(3) deadline");
    assert!(
        advance.message.is_none(),
        "Sleep must not invent a dialogue node"
    );
    assert!(!advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert_eq!(advance.world_actions.len(), 1);
    assert_actor_effect(&advance.world_actions[0], "效果/任务/003");
    assert_eq!(crate::task_state::source_log(&player, TASK), 2);
    assert_eq!(player.task_vars.get(TASK), Some(&2));
    assert_eq!(
        player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|item| item.name == LETTER)
            .map(|item| item.quantity)
            .sum::<u16>(),
        11,
    );

    let resumed = session
        .resume_source_sleep_inner(
            &mut player,
            TaskRuntime {
                objectives: Some(&objectives),
                items: Some(&items),
                crafting: Some(&crafting),
                skills: Some(&skills),
                ir: Some(&ir),
                maps: Some(&maps),
                portals: Some(&portals),
                flowers: Some(&flowers),
                rewards: Some(&mut rewards),
                ..TaskRuntime::default()
            },
            deadline,
        )
        .expect("resume 龙文 source Sleep(3)");
    assert!(resumed.complete);
    assert!(matches!(
        resumed.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::End,
            ..
        })
    ));
    assert!(session.source_sleep_deadline().is_none());
    assert_eq!(crate::task_state::source_log(&player, TASK), 2);
    assert_eq!(player.task_vars.get(TASK), Some(&2));
}
#[test]
fn selected_sleep_surface_pins_client_timer_vm_and_all_fifty_one_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let client_functions =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Function.cpp"))
            .expect("selected Windows client task hosts");
    assert!(
        client_functions.contains(r#"GpScript->RegFunc("Sleep", GmFuncSleep);"#),
        "selected client must register Sleep",
    );
    let sleep_start = client_functions
        .find("BOOL GmFuncSleep()")
        .expect("source Sleep client host");
    let sleep_end = client_functions[sleep_start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| sleep_start + offset)
        .expect("source Sleep boundary");
    let sleep_body = &client_functions[sleep_start..sleep_end];
    let sleep_order = [
        "static int Time = 0;",
        "if (GpScript->IsRunFunc())",
        "Time--;",
        "return (Time <= 0);",
        "GpScript->GetParamInt(&Time);",
        "return FALSE;",
    ]
    .map(|needle| sleep_body.find(needle).expect("source Sleep step"));
    assert!(
        sleep_order.windows(2).all(|pair| pair[0] < pair[1]),
        "selected Sleep no longer suspends once then decrements per activation",
    );

    let script_vm =
        std::fs::read_to_string(repository.join("originalxlqy2/blade2/src/KmScript.cpp"))
            .expect("selected Windows script VM");
    let execute_start = script_vm
        .find("void KmScript::Execute()")
        .expect("source script activation");
    let execute_end = script_vm[execute_start..]
        .find("void KmScript::DoIf()")
        .map(|offset| execute_start + offset)
        .expect("source script activation boundary");
    let execute_body = &script_vm[execute_start..execute_end];
    let function_start = execute_body
        .find("case eFunction:")
        .expect("source function case");
    let function_end = execute_body[function_start..]
        .find("default:")
        .map(|offset| function_start + offset)
        .expect("source function case boundary");
    let execute_body = &execute_body[function_start..function_end];
    let execute_order = [
        "if (DoFunction())",
        "m_bRunFunc = FALSE;",
        "break;",
        "m_bRunFunc = TRUE;",
        "return;",
    ]
    .map(|needle| {
        execute_body
            .find(needle)
            .expect("source suspended-function VM step")
    });
    assert!(
        execute_order.windows(2).all(|pair| pair[0] < pair[1]),
        "selected VM must revisit a false-returning host on later activations",
    );

    let client_main =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Main.cpp"))
            .expect("selected Windows client timer");
    assert!(
        client_main.contains("timeSetEvent(40, 5, TimeProc, 0, TIME_PERIODIC)"),
        "selected client activation period remains 40 ms",
    );
    let client_game =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/GameMain.cpp"))
            .expect("selected Windows game activation");
    let activate_start = client_game
        .find("void __fastcall KmGame::Activate()")
        .expect("source game activation");
    let activate_end = client_game[activate_start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| activate_start + offset)
        .expect("source game activation boundary");
    let activate_body = &client_game[activate_start..activate_end];
    assert!(
        activate_body.find("m_Script.Execute();").unwrap()
            < activate_body.find("m_Spc.Activate();").unwrap(),
        "source client advances the script once inside every game activation",
    );

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = HashMap::<&str, Vec<(u32, i64)>>::new();
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "Sleep" {
                continue;
            }
            assert_eq!(script.runtime, "client");
            assert_eq!(instruction.arguments.len(), 1);
            calls
                .entry(script.virtual_path.as_str())
                .or_default()
                .push((
                    instruction.source_line,
                    instruction.arguments[0].integer().expect("Sleep integer"),
                ));
        }
    }
    let expected = HashMap::from([
        (r"\Talk\七星洞\浪翻云.txt", vec![(8, 3)]),
        (
            r"\Talk\主角\主角复活.txt",
            vec![(7, 50), (17, 50), (24, 50), (36, 50)],
        ),
        (r"\Talk\主角\强化.txt", vec![(2, 75)]),
        (r"\Talk\仙霞岭\龙文.txt", vec![(13, 3)]),
        (r"\Talk\仙霞岭秘道\巧姑.txt", vec![(8, 3)]),
        (r"\Talk\天台山\妙善.txt", vec![(8, 3)]),
        (r"\Talk\天目山\天涯.txt", vec![(8, 3)]),
        (r"\Talk\太湖\元元师太.txt", vec![(12, 3)]),
        (r"\Talk\太湖湖底\王维.txt", vec![(8, 3)]),
        (r"\Talk\奇石洞\赵大侠.txt", vec![(8, 3)]),
        (
            r"\Talk\情缘岛\夫妻对拜.txt",
            vec![
                (7, 30),
                (14, 30),
                (21, 30),
                (28, 30),
                (35, 30),
                (42, 30),
                (49, 30),
            ],
        ),
        (
            r"\Talk\情缘岛\拜天地.txt",
            vec![
                (9, 30),
                (15, 30),
                (22, 30),
                (28, 30),
                (34, 30),
                (40, 30),
                (46, 30),
            ],
        ),
        (
            r"\Talk\情缘岛\拜恩师.txt",
            vec![
                (7, 30),
                (14, 30),
                (21, 30),
                (28, 30),
                (35, 30),
                (42, 30),
                (49, 30),
            ],
        ),
        (
            r"\Talk\情缘岛\礼成.txt",
            vec![
                (10, 30),
                (20, 30),
                (30, 30),
                (40, 30),
                (50, 30),
                (60, 30),
                (70, 30),
            ],
        ),
        (r"\Talk\情缘岛\鸾凤合鸣.txt", vec![(5, 30), (8, 30)]),
        (r"\Talk\情缘岛\龙凤两仪.txt", vec![(5, 50), (8, 50)]),
        (r"\Talk\杭州城\金仆一.txt", vec![(34, 30)]),
        (r"\Talk\桐柏山\尸鬼魔人.txt", vec![(105, 30)]),
        (r"\Talk\武夷山\红叶居士.txt", vec![(12, 3)]),
        (r"\Talk\武夷山秘道\文丑丑.txt", vec![(8, 3)]),
        (r"\Talk\花雨洞\魔云上师.txt", vec![(8, 3)]),
        (r"\Talk\雁荡山\方竹.txt", vec![(8, 3)]),
    ]);
    assert_eq!(calls, expected);
    assert_eq!(calls.values().map(Vec::len).sum::<usize>(), 51);
}
#[test]
fn selected_source_npc_query_surface_is_fully_typed_and_resolved() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut counts = HashMap::<String, usize>::new();
    let mut malformed_near = 0_usize;

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(
                    instruction.host_name.as_str(),
                    "GetNpcNum" | "GetNpc" | "GetMapNpc"
                )
            {
                continue;
            }
            *counts.entry(instruction.host_name.clone()).or_default() += 1;
            match instruction.host_name.as_str() {
                "GetNpcNum" => {
                    if instruction.arguments[0].kind == "raw" {
                        malformed_near += 1;
                    } else {
                        assert!(instruction.arguments[0].string().is_some());
                        assert!(instruction.arguments[1].variable().is_some());
                    }
                }
                "GetNpc" => {
                    assert!(instruction.arguments[0].string().is_some());
                    assert!(instruction.arguments[1].variable().is_some());
                }
                "GetMapNpc" => {
                    let map_name = instruction.arguments[0]
                        .string()
                        .expect("selected GetMapNpc map string");
                    assert_eq!(
                        portals.resolve_source_map_name(map_name),
                        Some(map_name),
                        "{}:{}",
                        script.virtual_path,
                        instruction.source_line
                    );
                    assert!(instruction.arguments[1].string().is_some());
                    assert!(instruction.arguments[2].variable().is_some());
                }
                _ => unreachable!(),
            }
        }
    }

    assert_eq!(counts.get("GetNpcNum"), Some(&697));
    assert_eq!(counts.get("GetNpc"), Some(&4));
    assert_eq!(counts.get("GetMapNpc"), Some(&75));
    assert_eq!(malformed_near, 6);
}
#[test]
fn dialogue_world_runtime_injects_authoritative_npc_map_view() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut query = row("host_call", 2);
    query.host_name = "GetNpcNum".into();
    query.arguments = vec![
        argument("string", "元元师太", serde_json::json!("元元师太")),
        argument("variable", "N", serde_json::Value::Null),
    ];
    let mut dialogue = row("dialogue", 3);
    dialogue.id = "npc-query-result".into();
    dialogue.text = "检查完成".into();
    let mut script = fixture_script(vec![proc, query, dialogue]);
    script.id = "task/test-npc-query.txt".into();
    script.runtime = "server".into();
    script.virtual_path = "\\Task\\test-npc-query.txt".into();

    let mut map = crate::world::MapInstance::new("杭州城".into());
    map.npcs.push(task_test_npc(
        "元元师太",
        1_020,
        1_010,
        xlqy3_shared::models::EntityState::Stand,
    ));
    let maps = HashMap::from([("杭州城".into(), map)]);
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut player = PlayerState {
        name: "青岚".into(),
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    let mut session = TaskDialogueSession::new(&script, "npc/test".into(), &player)
        .expect("NPC query dialogue");
    let advance = session
        .start_with_world_runtime(
            &mut player,
            &crate::task_objectives::TaskObjectiveCatalogue::default(),
            &crate::items::ItemCatalogue::default(),
            &crate::crafting::CraftingCatalogue::default(),
            &crate::skills::SkillCatalogue::default(),
            &ir,
            &maps,
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("world-backed NPC query");

    assert_eq!(session.vm.variables()["N"], 1);
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode { ref text, .. }) if text == "检查完成"
    ));
    assert!(!advance.mutated);
}
#[test]
fn source_body_hosts_share_the_durable_word_and_rebuild_equipment_on_revert() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let clothes = items
        .definitions()
        .find(|item| item.kind.source_id == 4 && (0..=255).contains(&item.equip_id))
        .expect("source clothes with byte appearance");
    let clothes_name = clothes.name.clone();
    let clothes_appearance = clothes.equip_id as u16;
    let mount = items
        .definitions()
        .find(|item| item.kind.source_id == 7 && (1..=255).contains(&item.equip_id))
        .expect("source mount with byte appearance");
    let mount_name = mount.name.clone();
    let mount_id = mount.equip_id as u8;

    let mut player = PlayerState::default();
    player.inventory.equip[5] = Some(
        items
            .new_slot(&clothes_name, 1)
            .expect("equipped source clothes"),
    );
    player.inventory.equip[8] = Some(
        items
            .new_slot(&mount_name, 1)
            .expect("equipped source mount"),
    );
    player.mount_active = true;
    player.mount_id = mount_id;
    player.speed = 9;
    let mut variables = HashMap::new();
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

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetBody",
        vec![
            argument("integer", "", serde_json::json!(1)),
            argument("integer", "", serde_json::json!(99)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetBodyChange",
        vec![
            argument("variable", "body", serde_json::Value::Null),
            argument("variable", "cloth", serde_json::Value::Null),
        ],
    );
    assert_eq!(host.player.cloth_appearance, (1 << 8) | 99);
    assert_eq!((variables["body"], variables["cloth"]), (1, 99));
    assert!(!host.player.mount_active);
    assert_eq!((host.player.mount_id, host.player.speed), (0, 4));

    invoke_player_host(
        &mut host,
        &mut variables,
        "ChangeBody",
        vec![
            argument("integer", "", serde_json::json!(2)),
            argument("integer", "", serde_json::json!(30)),
        ],
    );
    assert_eq!(host.player.cloth_appearance >> 8, 2);
    assert!((1..=30).contains(&(host.player.cloth_appearance & 0xff)));

    invoke_player_host(&mut host, &mut variables, "RevertBody", vec![]);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetBodyChange",
        vec![
            argument("variable", "reverted_body", serde_json::Value::Null),
            argument("variable", "reverted_cloth", serde_json::Value::Null),
        ],
    );
    assert_eq!(host.player.cloth_appearance, clothes_appearance);
    assert_eq!(
        (variables["reverted_body"], variables["reverted_cloth"]),
        (0, i64::from(clothes_appearance))
    );
    assert_eq!((host.player.mount_id, host.player.speed), (mount_id, 4));
    assert!(
        !host.player.mount_active,
        "revert restores but does not ride"
    );
    assert!(host.mutated);
    assert!(host.effects.state_changed);
}
#[test]
fn selected_source_body_host_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut counts = HashMap::<(String, String), usize>::new();
    let mut change_arguments = Vec::new();
    let mut set_arguments = Vec::new();
    let mut partner_arguments = Vec::new();

    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(
                    instruction.host_name.as_str(),
                    "GetBodyChange"
                        | "ChangeBody"
                        | "SetBody"
                        | "RevertBody"
                        | "SetPartnerBody"
                )
            {
                continue;
            }
            *counts
                .entry((script.runtime.clone(), instruction.host_name.clone()))
                .or_default() += 1;
            match instruction.host_name.as_str() {
                "GetBodyChange" => {
                    assert_eq!(instruction.arguments.len(), 2);
                    assert!(instruction
                        .arguments
                        .iter()
                        .all(|arg| arg.variable().is_some()));
                }
                "ChangeBody" => {
                    assert_eq!(instruction.arguments.len(), 2);
                    change_arguments.push((
                        instruction.arguments[0].integer().expect("body integer"),
                        instruction.arguments[1].integer().expect("cloth maximum"),
                    ));
                }
                "SetBody" => {
                    assert_eq!(instruction.arguments.len(), 2);
                    set_arguments.push((
                        instruction.arguments[0].integer().expect("body integer"),
                        instruction.arguments[1].integer().expect("cloth integer"),
                    ));
                }
                "RevertBody" => assert!(instruction.arguments.is_empty()),
                "SetPartnerBody" => {
                    assert_eq!(instruction.arguments.len(), 2);
                    assert!(instruction
                        .arguments
                        .iter()
                        .all(|arg| arg.integer().is_some()));
                    partner_arguments.push((
                        instruction.arguments[0]
                            .integer()
                            .expect("partner body integer"),
                        instruction.arguments[1]
                            .integer()
                            .expect("partner cloth integer"),
                    ));
                }
                _ => unreachable!(),
            }
        }
    }

    change_arguments.sort_unstable();
    set_arguments.sort_unstable();
    partner_arguments.sort_unstable();
    assert_eq!(
        counts.get(&("client".into(), "GetBodyChange".into())),
        Some(&9)
    );
    assert_eq!(
        counts.get(&("server".into(), "GetBodyChange".into())),
        Some(&7)
    );
    assert_eq!(
        counts.get(&("server".into(), "ChangeBody".into())),
        Some(&4)
    );
    assert_eq!(counts.get(&("server".into(), "SetBody".into())), Some(&3));
    assert_eq!(
        counts.get(&("server".into(), "RevertBody".into())),
        Some(&7)
    );
    assert_eq!(
        counts.get(&("server".into(), "SetPartnerBody".into())),
        Some(&2)
    );
    assert_eq!(change_arguments, [(1, 98), (2, 30), (2, 30), (3, 5)]);
    assert_eq!(set_arguments, [(1, 40), (1, 41), (1, 99)]);
    assert_eq!(partner_arguments, [(1, 40), (1, 41)]);
}
#[test]
fn selected_romance_scripts_stage_complete_actor_and_partner_mutations() {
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

    for (script_id, gender, rose, favor, actor_appearance, partner_appearance) in [
        (
            "task/活动/庞龙活动3.txt",
            Gender::Male,
            "白玫瑰",
            50,
            None,
            None,
        ),
        (
            "task/活动/庞龙活动4.txt",
            Gender::Male,
            "红玫瑰",
            80,
            Some((1 << 8) | 40),
            Some((1 << 8) | 41),
        ),
        (
            "task/活动/庞龙活动4.txt",
            Gender::Female,
            "红玫瑰",
            80,
            Some((1 << 8) | 41),
            Some((1 << 8) | 40),
        ),
    ] {
        let script = ir.script(script_id).expect("selected romance script");
        let mut player = PlayerState {
            name: "玄川".into(),
            gender,
            partner: "青岚".into(),
            map: "杭州城".into(),
            favor: 7,
            ..PlayerState::default()
        };
        player.inventory.bag[0] =
            Some(items.new_slot(rose, 99).expect("selected source roses"));
        let mut online = source_connections(
            2,
            vec![online_player(
                "青岚",
                if gender == Gender::Male {
                    Gender::Female
                } else {
                    Gender::Male
                },
                "玄川",
                "杭州城",
                900,
                700,
            )],
        );
        online.parties.push(crate::party::SourcePartySnapshot {
            id: "party/romance".into(),
            leader: "青岚".into(),
            members: vec!["青岚".into(), "玄川".into()],
        });
        let mut dialogue =
            TaskDialogueSession::new(script, format!("source/{script_id}"), &player)
                .expect("romance script session");
        let mut drops = crate::loot::SourceDropCatalogue::default();
        let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();

        let advance = dialogue
            .start_with_authoritative_world_runtime(
                &mut player,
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
            .expect("execute selected romance script");

        assert!(advance.complete);
        assert!(advance.mutated);
        assert!(advance.effects.inventory_changed);
        assert_eq!(player.favor, 7 + favor);
        assert!(player
            .inventory
            .bag
            .iter()
            .flatten()
            .all(|item| { item.name != rose }));
        if let Some(appearance) = actor_appearance {
            assert_eq!(player.cloth_appearance, appearance);
            assert!(!player.mount_active);
        } else {
            assert_eq!(player.cloth_appearance, 0);
        }

        let expected = partner_appearance.map_or_else(
            || {
                vec![TaskWorldAction::RemoteTeammateMutation(
                    TaskRemoteTeammateMutationIntent {
                        target_name: "青岚".into(),
                        actor_map: "杭州城".into(),
                        party_id: "party/romance".into(),
                        mutation: TaskTeammateMutation::AddPartnerFavor { value: favor },
                    },
                )]
            },
            |appearance| {
                vec![
                    TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                        target_name: "青岚".into(),
                        actor_map: "杭州城".into(),
                        party_id: "party/romance".into(),
                        mutation: TaskTeammateMutation::SetPartnerBody { appearance },
                    }),
                    TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                        target_name: "青岚".into(),
                        actor_map: "杭州城".into(),
                        party_id: "party/romance".into(),
                        mutation: TaskTeammateMutation::AddPartnerFavor { value: favor },
                    }),
                ]
            },
        );
        let non_effect_actions = advance
            .world_actions
            .iter()
            .filter(|action| !matches!(action, TaskWorldAction::ActorEffect(_)))
            .cloned()
            .collect::<Vec<_>>();
        assert_eq!(non_effect_actions, expected);
        let effect_index = if script_id.ends_with("庞龙活动4.txt") {
            0
        } else {
            advance.world_actions.len() - 1
        };
        assert_eq!(
            advance
                .world_actions
                .iter()
                .filter(|action| matches!(action, TaskWorldAction::ActorEffect(_)))
                .count(),
            1,
        );
        assert_firework_effect(&advance.world_actions[effect_index], 14);
    }
}
#[test]
fn source_identity_hosts_preserve_string_values_and_runtime_specific_menpai_semantics() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let flowers = crate::flowers::SourceFlowerCatalogue::load(&data).expect("source flowers");
    let mut player = PlayerState {
        menpai: "临安盟".into(),
        flower: "瑞圣花".into(),
        master: "天一居士".into(),
        prentice: "青岚".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut strings = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.flowers = Some(&flowers);

    for (name, target) in [
        ("GetMenpai", "门派"),
        ("GetFlower", "花名"),
        ("GetMaster", "师傅"),
        ("GetPrentice", "徒弟"),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    assert_eq!(strings["门派"], "临安盟");
    assert_eq!(strings["花名"], "瑞圣花");
    assert_eq!(strings["师傅"], "天一居士");
    assert_eq!(strings["徒弟"], "青岚");

    for (requested, target, expected) in [
        ("临安盟", "同门", 1),
        ("", "无门派", 0),
        ("别派", "异门", 0),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            "GetMenpai",
            vec![
                argument("string", requested, serde_json::json!(requested)),
                argument("variable", target, serde_json::Value::Null),
            ],
        );
        assert_eq!(variables[target], expected);
    }
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());

    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "SetFlower",
        vec![],
    );
    assert_eq!(host.player.flower, "瑞圣花");
    assert!(!host.mutated);
    assert_eq!(host.effects.system_messages, ["你已经有花名了"]);
    assert!(host.world_actions.is_empty());
}
#[test]
fn source_set_flower_draws_from_the_catalogue_and_emits_the_sex_specific_world_message() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let flowers = crate::flowers::SourceFlowerCatalogue::load(&data).expect("source flowers");

    for (gender, name, suffix) in [
        (xlqy3_shared::models::Gender::Male, "云峥", "使者"),
        (xlqy3_shared::models::Gender::Female, "青岚", "仙子"),
    ] {
        let mut player = PlayerState {
            name: name.into(),
            gender,
            ..PlayerState::default()
        };
        let mut variables = HashMap::new();
        let mut strings = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut player);
        host.flowers = Some(&flowers);
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            "SetFlower",
            vec![],
        );

        assert!((1..=flowers.len()).any(|index| {
            flowers.name_at_source_index(index) == Some(host.player.flower.as_str())
        }));
        assert!(host.mutated);
        assert!(host.effects.state_changed);
        assert!(host.effects.system_messages.is_empty());
        assert_eq!(host.world_actions.len(), 1);
        assert!(matches!(
            &host.world_actions[0],
            TaskWorldAction::WorldMessage { text, kind: xlqy3_shared::models::SystemLineKind::Celebration }
                if text == &format!("『{}』的前世是『{}』{}", name, host.player.flower, suffix)
        ));
    }
}
#[test]
fn source_clear_flower_clears_only_the_durable_profile_string() {
    let mut player = PlayerState {
        flower: "瑞圣花".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut strings = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "ClearFlower",
        vec![],
    );

    assert!(host.player.flower.is_empty());
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(host.effects.system_messages.is_empty());
    assert!(host.world_actions.is_empty());

    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "ClearFlower",
        vec![],
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn source_set_team_flower_copies_only_the_actor_from_the_live_teammate() {
    use xlqy3_shared::models::Gender;

    let mut teammate = online_player("队友", Gender::Female, "", "杭州城", 900, 700);
    teammate.dead = true;
    teammate.teammate_query.flower = "曼陀罗花".into();
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/team-flower".into(),
        leader: "主角".into(),
        members: vec!["主角".into(), "队友".into()],
    });
    let online_before = online.clone();
    let mut actor = PlayerState {
        name: "主角".into(),
        partner: String::new(),
        flower: "瑞圣花".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.online_players = Some(&online);
    invoke_player_host(&mut host, &mut HashMap::new(), "SetTeamFlower", vec![]);

    assert_eq!(host.player.flower, "曼陀罗花");
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(host.effects.system_messages.is_empty());
    assert!(host.world_actions.is_empty());
    assert!(host.database_actions.is_empty());
    assert_eq!(
        online, online_before,
        "SetTeamFlower must never mutate the teammate snapshot"
    );

    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host(&mut host, &mut HashMap::new(), "SetTeamFlower", vec![]);
    assert!(
        !host.mutated,
        "an equal copied value changes no durable field"
    );
    assert!(
        host.effects.state_changed,
        "Windows still sends the actor's flower command after lookup"
    );

    let mut missing_online = online.clone();
    missing_online.player_list.players[0].map = "江陵城".into();
    let mut missing_actor = host.player.clone();
    let missing_before = missing_actor.clone();
    let mut missing = PlayerTaskHost::new(&mut missing_actor);
    missing.online_players = Some(&missing_online);
    invoke_player_host(&mut missing, &mut HashMap::new(), "SetTeamFlower", vec![]);
    assert_eq!(
        serde_json::to_value(&*missing.player).unwrap(),
        serde_json::to_value(&missing_before).unwrap()
    );
    assert!(!missing.mutated);
    assert_eq!(missing.effects, TaskMutationEffects::default());

    let mut client_actor = host.player.clone();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    client.online_players = Some(&online);
    let mut instruction = row("host_call", 1);
    instruction.host_name = "SetTeamFlower".into();
    assert!(client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("server-only team-flower host")
        .to_string()
        .contains("registered only by the selected server VM"));
}
