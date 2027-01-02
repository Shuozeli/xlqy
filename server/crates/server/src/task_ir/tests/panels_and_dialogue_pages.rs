#![cfg(test)]

use super::*;

#[test]
fn selected_source_drop_item_surface_and_drop_tables_are_complete() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let drops = crate::loot::SourceDropCatalogue::load(&data).expect("source drop catalogue");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut selected = std::collections::BTreeSet::new();
    let mut count = 0_usize;

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "DropItem" {
                continue;
            }
            count += 1;
            assert_eq!(instruction.arguments.len(), 1);
            let section = instruction.arguments[0]
                .string()
                .expect("DropItem section string");
            assert_eq!(script.id, format!("task\\物品\\{section}.txt"));
            assert!(
                drops.has_player_section(section),
                "{}:{} has no converted DropItem.txt section",
                script.virtual_path,
                instruction.source_line
            );
            let row_names = drops.player_row_names(section);
            assert!(!row_names.is_empty(), "{section} has no converted rows");
            for item_name in row_names {
                assert!(
                    items.definition(&item_name).is_some(),
                    "{section} references unknown source item {item_name}"
                );
            }
            selected.insert(section.to_string());
        }
    }

    assert_eq!(count, 13);
    assert_eq!(
        selected,
        [
            "一级药包",
            "三级药包",
            "二级药包",
            "五级药包",
            "六级药包",
            "初级药包",
            "四级药包",
            "大布包",
            "大破包",
            "大麻包",
            "小布包",
            "小破包",
            "小麻包",
        ]
        .into_iter()
        .map(str::to_string)
        .collect()
    );
}
#[test]
fn authoritative_host_query_drives_source_branch_to_dialogue() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut get_level = row("host_call", 2);
    get_level.host_name = "GetLevel".into();
    get_level.arguments = vec![IrArgument {
        kind: "variable".into(),
        name: "L".into(),
        raw: "$L".into(),
        value: IrArgValue::Null,
    }];
    let mut condition = row("if", 3);
    condition.left = operand("variable", "L", 0);
    condition.right = operand("integer", "", 20);
    condition.operator.normalized = "<".into();
    let mut low = row("dialogue", 4);
    low.id = "low".into();
    low.text = "等级不足".into();
    let early_return = row("return", 5);
    let end_if = row("end_if", 6);
    let mut ready = row("dialogue", 7);
    ready.id = "ready".into();
    ready.text = "可以接受任务".into();
    let end_proc = row("end_proc", 8);
    let script = fixture_script(vec![
        proc,
        get_level,
        condition,
        low,
        early_return,
        end_if,
        ready,
        end_proc,
    ]);
    let mut host = FixtureHost {
        level: 25,
        ..FixtureHost::default()
    };
    let mut vm = TaskVm::new(&script).unwrap();
    assert_eq!(
        vm.run_until_yield(&mut host).unwrap(),
        VmYield::Dialogue(DialogueYield {
            node_id: "ready".into(),
            speaker: String::new(),
            portrait: String::new(),
            text: "可以接受任务".into(),
            source_line: 7,
        })
    );
    assert_eq!(host.calls, ["GetLevel"]);
    assert_eq!(vm.variables().get("L"), Some(&25));
}
#[test]
fn account_kind_and_membership_hosts_read_connection_owned_metadata() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut get_kind = row("host_call", 2);
    get_kind.host_name = "GetAccountKind".into();
    get_kind.arguments = vec![argument("variable", "Kind", serde_json::Value::Null)];
    let mut get_member = row("host_call", 3);
    get_member.host_name = "GetMember".into();
    get_member.arguments = vec![argument("variable", "Member", serde_json::Value::Null)];
    let script = fixture_script(vec![proc, get_kind, get_member, row("end_proc", 4)]);
    let mut player = PlayerState {
        account_kind: 7,
        member_remaining_seconds: 356_i64 * 24 * 60 * 60 + 1,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut player);
    let mut vm = TaskVm::new(&script).unwrap();
    assert_eq!(vm.run_until_yield(&mut host).unwrap(), VmYield::Complete);
    assert_eq!(vm.variables().get("Kind"), Some(&7));
    assert_eq!(vm.variables().get("Member"), Some(&1));

    player.member_remaining_seconds = 356_i64 * 24 * 60 * 60;
    let mut host = PlayerTaskHost::new(&mut player);
    let mut vm = TaskVm::new(&script).unwrap();
    assert_eq!(vm.run_until_yield(&mut host).unwrap(), VmYield::Complete);
    assert_eq!(vm.variables().get("Member"), Some(&0));
}
#[test]
fn open_panel_hosts_stage_ordered_private_typed_commands() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let calls = ["OpenShop", "OpenStore", "OpenTopTen"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let mut instruction = row("host_call", index as u32 + 2);
            instruction.host_name = name.into();
            instruction
        });
    let script = fixture_script(
        std::iter::once(proc)
            .chain(calls)
            .chain(std::iter::once(row("end_proc", 5)))
            .collect(),
    );
    let mut player = PlayerState::default();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut vm = TaskVm::new(&script).unwrap();
    assert_eq!(vm.run_until_yield(&mut host).unwrap(), VmYield::Complete);
    assert_eq!(
        host.effects.presentations,
        [
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Shop,
                value: String::new(),
                npc_id: String::new(),
            },
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Store,
                value: String::new(),
                npc_id: String::new(),
            },
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::TopTen,
                value: String::new(),
                npc_id: String::new(),
            },
        ]
    );
    assert!(!host.mutated);
}
#[test]
fn client_panel_hosts_resolve_shop_paths_and_stage_source_windows() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut normal_shop = row("host_call", 2);
    normal_shop.host_name = "Shop".into();
    normal_shop.arguments = vec![argument(
        "string",
        r"\shop\杭州城\杂货.txt",
        serde_json::json!(r"\shop\杭州城\杂货.txt"),
    )];
    let mut cash_shop = row("host_call", 3);
    cash_shop.host_name = "ShowItemShop".into();
    cash_shop.arguments = vec![argument(
        "string",
        r"\Shop\藏珍阁\最新.txt",
        serde_json::json!(r"\Shop\藏珍阁\最新.txt"),
    )];
    let calls = ["Store", "ShowTopTen", "ShowEquip", "ShowHelp"]
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let mut instruction = row("host_call", index as u32 + 4);
            instruction.host_name = name.into();
            instruction
        });
    let script = fixture_script(
        std::iter::once(proc)
            .chain([normal_shop, cash_shop])
            .chain(calls)
            .chain(std::iter::once(row("end_proc", 8)))
            .collect(),
    );
    let mut player = PlayerState::default();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut vm = TaskVm::new(&script).unwrap();
    assert_eq!(vm.run_until_yield(&mut host).unwrap(), VmYield::Complete);
    assert_eq!(
        host.effects.presentations,
        [
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Shop,
                value: "normal/杭州城/杂货".into(),
                npc_id: String::new(),
            },
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Shop,
                value: "cash/藏珍阁/最新".into(),
                npc_id: String::new(),
            },
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Store,
                value: String::new(),
                npc_id: String::new(),
            },
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::TopTen,
                value: String::new(),
                npc_id: String::new(),
            },
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Equipment,
                value: String::new(),
                npc_id: String::new(),
            },
            TaskPresentationEvent::Panel {
                kind: xlqy3_shared::models::TaskPanelKind::Help,
                value: String::new(),
                npc_id: String::new(),
            },
        ]
    );
    assert!(!host.mutated);
}
#[test]
fn selected_cash_shop_script_yields_eight_categories_and_typed_shop_panel() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("selected task IR");
    let script = catalogue
        .script(r"talk\主角\藏珍阁.txt")
        .expect("selected 藏珍阁 client script");
    let mut player = PlayerState::default();
    let mut session =
        TaskDialogueSession::new_detached_script(script, "cash-shop-menu".into(), &player)
            .expect("detached cash menu");
    assert!(
        !session.requires_character_catalogue_on_response(),
        "pure selected-client cash menu must not trigger global character scans"
    );
    let prompt = session.start(&mut player).expect("start cash menu");
    let (interaction_id, node_id, paper_choice) = match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::ChoiceTable,
            choices,
            requires_response: true,
            allow_cancel: true,
            ..
        }) => {
            // Nine source rows minus the delisted 钥匙 row.
            assert_eq!(choices.len(), 8);
            let paper = choices
                .iter()
                .find(|choice| choice.label == "符纸")
                .expect("符纸 category");
            (interaction_id, node_id, paper.id.clone())
        }
        other => panic!("unexpected cash menu prompt: {other:#?}"),
    };
    let completed = session
        .respond(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Choose,
            &paper_choice,
            &mut player,
        )
        .expect("choose cash category");
    assert!(completed.complete);
    assert_eq!(
        completed.effects.presentations,
        [TaskPresentationEvent::Panel {
            kind: xlqy3_shared::models::TaskPanelKind::Shop,
            value: "cash/藏珍阁/符纸".into(),
            npc_id: String::new(),
        }]
    );
}
#[test]
fn selected_client_find_file_queries_only_source_proven_package_entries() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("selected task IR");
    let mut calls = Vec::new();
    for script in &catalogue.client_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable && instruction.host_name == "FindFile" {
                let path =
                    source_string_argument(instruction, 0).expect("source FindFile path");
                assert!(script.source.path.contains("talk2.big::"));
                calls.push((
                    path.to_string(),
                    script.source.sha256.clone(),
                    instruction.source_line,
                    instruction,
                ));
            }
        }
    }
    assert_eq!(calls.len(), 2);
    let mut observed: Vec<_> = calls
        .iter()
        .map(|(path, hash, line, _)| (path.as_str(), hash.as_str(), *line))
        .collect();
    observed.sort_unstable();
    let mut expected = vec![
        (
            SELECTED_CLIENT_FIND_FILE_PATHS[0],
            "c1284b121a66796d3148a5543cc5fc59677e79a9cbbcccddb2c5eb676d92cb98",
            2,
        ),
        (
            SELECTED_CLIENT_FIND_FILE_PATHS[1],
            "e4cdc4cefade40ca3c5d703d33daf390e74ace855796424440b061db4340c9f8",
            2,
        ),
    ];
    expected.sort_unstable();
    assert_eq!(observed, expected);

    let mut player = PlayerState::default();
    let mut client = PlayerTaskHost::new(&mut player);
    client.persist_current_time = false;
    let mut variables = HashMap::new();
    let mut strings = HashMap::new();
    for (_, _, _, instruction) in &calls {
        client
            .invoke_maps(instruction, &mut variables, &mut strings)
            .expect("selected package entry");
        assert_eq!(variables.get("tmp"), Some(&1));
    }

    let mut missing = row("host_call", 3);
    missing.host_name = "FindFile".into();
    let missing_path = "\\Map\\\u{4e0d}\u{5b58}\u{5728}.obj";
    missing.arguments = vec![
        argument("string", missing_path, serde_json::json!(missing_path)),
        argument("variable", "tmp", serde_json::Value::Null),
    ];
    client
        .invoke_maps(&missing, &mut variables, &mut strings)
        .expect("unknown selected package entry is absent");
    assert_eq!(variables.get("tmp"), Some(&0));

    let mut server_player = PlayerState::default();
    let mut server = PlayerTaskHost::new(&mut server_player);
    let error = server
        .invoke_maps(calls[0].3, &mut variables, &mut strings)
        .expect_err("server runtime must not expose the client package query");
    assert!(error.to_string().contains("client-runtime"));
}
#[test]
fn wen_qu_xing_quiz_option_is_refused_after_the_quiz_removal() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("selected task IR");
    let source = catalogue
        .script("talk/杭州城/文曲星.txt")
        .expect("文曲星 selected client script");
    let mut player = PlayerState {
        gold: 10_000,
        level: 10,
        ..PlayerState::default()
    };
    let mut session = TaskDialogueSession::new(source, "npc/文曲星".into(), &player).unwrap();
    let advance = session.start(&mut player).expect("start 文曲星");
    let (interaction_id, node_id, quiz_choice) = match advance.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Choice,
            choices,
            ..
        }) => (interaction_id, node_id, choices[0].id.clone()),
        other => panic!("unexpected 文曲星 opening node: {other:#?}"),
    };
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut advance = session
        .respond_with_runtime(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Choose,
            &quiz_choice,
            &mut player,
            &objectives,
            &items,
            &skills,
            &catalogue,
        )
        .expect("choose the former quiz option");

    // Act
    let mut notices = advance.effects.system_messages.clone();
    while let Some(S2cMsg::DialogueNode {
        interaction_id,
        node_id,
        kind: DialogueNodeKind::Line,
        ..
    }) = advance.message.clone()
    {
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
            .expect("continue 文曲星");
        notices.extend(advance.effects.system_messages.clone());
    }

    // Assert
    assert!(advance.complete);
    assert_eq!(notices, vec![QUIZ_REMOVED_NOTICE.to_string()]);
    assert_eq!(player.gold, 10_000, "no quiz fee is charged");
    assert_eq!(
        crate::task_state::source_value(&player, "Day", "知识问答"),
        0
    );
    assert!(advance.world_actions.is_empty());
}
#[test]
fn removed_quiz_hosts_identify_only_the_quiz_and_minute_scripts() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("selected task IR");

    // Act
    let mut refused: Vec<&str> = catalogue
        .server_scripts
        .iter()
        .chain(&catalogue.client_scripts)
        .filter(|script| is_removed_quiz_script(script))
        .map(|script| script.id.as_str())
        .collect();
    refused.sort_unstable();

    // Assert
    assert_eq!(
        refused,
        [
            "task\\活动\\知识竞赛奖励.txt",
            "task\\活动\\知识竞赛题目.txt",
            "task\\活动\\知识问答奖励.txt",
            "task\\活动\\知识问答题目.txt",
            "task\\自动运行\\原始文件\\每分钟脚本.txt",
            "task\\自动运行\\每分钟脚本.txt",
        ]
    );
}
#[test]
fn final_client_hosts_use_typed_actions_and_authoritative_string_state() {
    let mut player = PlayerState::default();
    let mut host = PlayerTaskHost::new(&mut player);
    host.persist_current_time = false;
    let mut variables = HashMap::new();
    let mut strings = HashMap::from([
        ("帮派输入".into(), "青云会".into()),
        ("Cdkey".into(), "NOT-A-CONFIGURED-CODE".into()),
    ]);

    host.player.gold = 100;
    host.player.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
        name: "测试宠物".into(),
        quantity: 1,
        kind: 8,
        pet_faith: 50,
        pet_life: 1,
        ..Default::default()
    });
    for (line, command) in [(1, "复活宠物"), (2, "驯服宠物")] {
        let mut instruction = row("host_call", line);
        instruction.host_name = "SendCommand".into();
        instruction.arguments = vec![
            argument("string", command, serde_json::json!(command)),
            argument("string", "", serde_json::json!("")),
        ];
        host.invoke_maps(&instruction, &mut variables, &mut strings)
            .unwrap();
        assert!(!host
            .effects
            .presentations
            .iter()
            .any(|event| matches!(event, TaskPresentationEvent::Panel { .. })));
    }
    // RelivePet found no dead carried pet; TamePet bought one faith point.
    assert_eq!(host.player.gold, 0);
    assert_eq!(host.player.inventory.bag[0].as_ref().unwrap().pet_faith, 51);

    let mut group = row("host_call", 4);
    group.host_name = "SetGroupName".into();
    group.arguments = vec![argument("variable", "帮派输入", serde_json::Value::Null)];
    host.invoke_maps(&group, &mut variables, &mut strings)
        .unwrap();
    assert_eq!(host.player.task_strings.get("帮派"), Some(&"青云会".into()));

    let mut cdkey = row("host_call", 5);
    cdkey.host_name = "CdKey".into();
    cdkey.arguments = vec![argument("variable", "Cdkey", serde_json::Value::Null)];
    host.invoke_maps(&cdkey, &mut variables, &mut strings)
        .unwrap();
    assert!(matches!(
        host.effects.presentations.last(),
        Some(TaskPresentationEvent::SystemMessage(message))
            if message == "CDKEY激活失败，NOT-A-CONFIGURED-CODE"
    ));
    assert!(host.mutated);
}
#[test]
fn task_vm_passes_typed_strings_to_authoritative_hosts_across_a_yield() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut compare = row("host_call", 2);
    compare.host_name = "CompString".into();
    compare.arguments = vec![
        argument("variable", "文本", serde_json::Value::Null),
        argument("string", "青岚", serde_json::json!("青岚")),
        argument("variable", "结果", serde_json::Value::Null),
    ];
    let mut dialogue = row("dialogue", 3);
    dialogue.id = "typed-string-yield".into();
    dialogue.text = "比较完成".into();
    let script = fixture_script(vec![proc, compare, dialogue, row("end_proc", 4)]);
    let mut vm = TaskVm::new(&script).unwrap();
    vm.variable_list_mut()
        .insert_text("文本".into(), "青岚".into());
    let mut player = PlayerState::default();
    let mut host = PlayerTaskHost::new(&mut player);
    assert!(matches!(
        vm.run_until_yield(&mut host).unwrap(),
        VmYield::Dialogue(DialogueYield { node_id, .. }) if node_id == "typed-string-yield"
    ));
    assert_eq!(vm.variables()["结果"], 0);
    assert_eq!(vm.string_variables()["文本"], "青岚");
}
#[test]
fn source_dialogue_pages_preserve_markup_glyphs_wrap_offsets_and_color_reset() {
    let markup = source_dialogue_pages("<color=255,128,0>甲<BR>乙</color><土>", 422);
    assert_eq!(markup.len(), 1);
    assert_eq!(markup[0].plain_text, "甲\n乙<土>");
    assert_eq!(
        usize::from(markup[0].source_end),
        encoding_rs::GBK
            .encode("<color=255,128,0>甲<BR>乙</color><土>")
            .0
            .len(),
    );
    assert_eq!(markup[0].glyphs[0].color_rgb, 0xff8000);
    assert_eq!(markup[0].glyphs[1].color_rgb, 0xff8000);
    assert!(markup[0].glyphs[2..]
        .iter()
        .all(|glyph| glyph.color_rgb == 0xffffff));

    let crossing = format!("<color=1,2,3>{}", "A".repeat(281));
    let pages = source_dialogue_pages(&crossing, 422);
    assert_eq!(pages.len(), 2);
    assert_eq!(pages[0].source_start, 0);
    assert_eq!(
        usize::from(pages[0].source_end),
        "<color=1,2,3>".len() + 280
    );
    assert_eq!(
        usize::from(pages[1].source_start),
        "<color=1,2,3>".len() + 280
    );
    assert_eq!(pages[1].plain_text, "A");
    assert_eq!(pages[0].glyphs[0].color_rgb, 0x010203);
    assert_eq!(pages[1].glyphs[0].color_rgb, 0xffffff);
    assert_eq!(pages[0].glyphs.last().unwrap().line, 3);
    assert_eq!(pages[1].glyphs[0].line, 0);
}
#[test]
fn source_dialogue_presentation_resolves_protagonist_and_failed_heads_before_layout() {
    let player = PlayerState {
        name: "青岚".into(),
        gender: Gender::Female,
        portrait: 37,
        ..PlayerState::default()
    };
    let text = "A".repeat(220);
    let protagonist = source_dialogue_presentation(
        DialogueNodeKind::Line,
        "主角心声",
        "主角",
        &text,
        &player,
    );
    assert_eq!(protagonist.portrait_kind, DialoguePortraitKind::Protagonist);
    assert_eq!(protagonist.speaker_text, "青岚：");
    assert_eq!(protagonist.resolved_portrait, "head/主角/女主角/037.img");
    assert!(protagonist.portrait_loaded);
    assert_eq!(protagonist.pages.len(), 2);

    let compact =
        source_dialogue_presentation(DialogueNodeKind::Choice, "主角心声", "主角", "", &player);
    assert_eq!(compact.portrait_kind, DialoguePortraitKind::Protagonist);
    assert_eq!(compact.speaker_text, "青岚：");
    assert_eq!(compact.resolved_portrait, "head/主角/女主角/037.img");
    assert!(compact.portrait_loaded);
    assert!(compact.pages.is_empty());

    let explicit = source_dialogue_presentation(
        DialogueNodeKind::Line,
        "路人",
        r"\HEAD\城镇\路人\028.IMG",
        &text,
        &player,
    );
    assert_eq!(explicit.portrait_kind, DialoguePortraitKind::Explicit);
    assert_eq!(explicit.resolved_portrait, "HEAD/城镇/路人/028.IMG");
    assert!(explicit.portrait_loaded);
    assert_eq!(explicit.pages.len(), 2);

    let failed =
        source_dialogue_presentation(DialogueNodeKind::Line, "名字", "头像", &text, &player);
    assert_eq!(failed.portrait_kind, DialoguePortraitKind::Explicit);
    assert_eq!(failed.resolved_portrait, "头像");
    assert!(!failed.portrait_loaded);
    assert_eq!(failed.speaker_text, "名字：");
    assert_eq!(failed.pages.len(), 1);

    let absent =
        source_dialogue_presentation(DialogueNodeKind::Line, "路人", "", "一句话", &player);
    assert_eq!(absent.portrait_kind, DialoguePortraitKind::Absent);
    assert!(!absent.portrait_loaded);
    assert!(absent.resolved_portrait.is_empty());
}
#[test]
fn registered_input_password_uses_the_source_sixteen_byte_mask_contract() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut input = row("host_call", 2);
    input.host_name = "InputPassword".into();
    input.raw = r#"InputPassword("输入密码");"#.into();
    input.arguments = vec![argument(
        "string",
        "输入密码",
        serde_json::json!("输入密码"),
    )];
    let script = fixture_script(vec![proc, input, row("end_proc", 3)]);
    let mut vm = TaskVm::new(&script).expect("password-input VM");
    assert!(matches!(
        vm.run_until_yield(&mut FixtureHost::default()).unwrap(),
        VmYield::Input(InputYield {
            ref title,
            max_bytes: 16,
            password: true,
            source_line: 2,
            ..
        }) if title == "输入密码"
    ));
}
#[test]
fn source_input_cancel_resumes_get_input_with_an_empty_value() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut input = row("host_call", 2);
    input.host_name = "InputValue".into();
    input.arguments = vec![
        argument("string", "输入名称", serde_json::json!("输入名称")),
        argument("integer", "", serde_json::json!(16)),
    ];
    let mut get = row("host_call", 3);
    get.host_name = "GetInput".into();
    get.arguments = vec![argument("variable", "Name", serde_json::Value::Null)];
    let script = fixture_script(vec![proc, input, get, row("end_proc", 4)]);
    let mut player = PlayerState::default();
    let mut session = TaskDialogueSession::new(&script, "item/input-cancel".into(), &player)
        .expect("input dialogue session");
    let pending = session.start(&mut player).expect("input prompt");
    let (interaction_id, node_id) = match pending.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Input,
            allow_cancel: true,
            ..
        }) => (interaction_id, node_id),
        other => panic!("unexpected input prompt: {other:#?}"),
    };

    let completed = session
        .respond(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Cancel,
            "",
            &mut player,
        )
        .expect("cancel input through the source empty-value branch");
    assert!(completed.complete);
    // GmFuncGetInput uses SetString(Name, "") on cancellation. The
    // connection-global integer table is not the text-input result.
    assert_eq!(
        session.vm.string_variables().get("Name"),
        Some(&String::new())
    );
}
#[test]
fn selected_dialogue_corpus_has_the_exact_source_page_distribution() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("selected task IR");
    let player = PlayerState {
        name: "主角名称".into(),
        portrait: 0,
        ..PlayerState::default()
    };
    let mut page_counts = HashMap::<usize, usize>::new();
    let mut calls = 0usize;

    for instruction in ir
        .client_scripts
        .iter()
        .flat_map(|script| &script.instructions)
    {
        if !instruction.source_vm_reachable || instruction.op != "dialogue" {
            continue;
        }
        calls += 1;
        let presentation = source_dialogue_presentation(
            DialogueNodeKind::Line,
            &instruction.speaker,
            &instruction.portrait,
            &instruction.text,
            &player,
        );
        *page_counts.entry(presentation.pages.len()).or_default() += 1;
        let (encoded, _, had_errors) = encoding_rs::GBK.encode(&instruction.text);
        assert!(!had_errors, "{} is no longer CP936", instruction.raw);
        assert_eq!(
            presentation
                .pages
                .last()
                .map(|page| usize::from(page.source_end)),
            Some(encoded.len()),
            "{} did not consume its exact source bytes",
            instruction.raw,
        );
    }

    // 15_635 source calls minus the nine one-page gate lines that free
    // guild creation removes from 智者 and 聚义碑 (task_ir/free_guild_creation.rs),
    // the seven 欧冶子 强化 filler Talks (task_ir/ouyezi_enhance.rs),
    // the three advertisements (task_ir/source_line_repairs.rs) and the
    // eleven conversion lines of 万八卦 (task_ir/gear_class.rs), plus the
    // line about next Monday of 启缘使者 (task_ir/eight_immortals.rs) and
    // the one before the divorce (task_ir/divorce.rs), and the six with
    // which 天一居士 asks the master too and the two with which he says
    // why it cannot be (task_ir/masters.rs).
    assert_eq!(calls, 15_615);
    // One corrected line became short enough for a single page, and
    // the exchange of 天女, which says what comes with it, fills two.
    assert_eq!(
        page_counts,
        HashMap::from([(1usize, 15_481usize), (2, 131), (3, 3)])
    );
}
#[test]
fn source_item_name_drives_a_combination_transform_after_a_vm_yield() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut get_name = row("host_call", 2);
    get_name.host_name = "GetItemName".into();
    get_name.arguments = vec![argument("variable", "物品名称", serde_json::Value::Null)];
    let mut dialogue = row("dialogue", 3);
    dialogue.id = "item-name-yield".into();
    dialogue.text = "准备转换".into();
    let mut compare = row("host_call", 4);
    compare.host_name = "CompString".into();
    compare.arguments = vec![
        argument("variable", "物品名称", serde_json::Value::Null),
        argument("string", "古铜甲", serde_json::json!("古铜甲")),
        argument("variable", "比较结果", serde_json::Value::Null),
    ];
    let mut condition = row("if", 5);
    condition.left = operand("variable", "比较结果", 0);
    condition.right = operand("integer", "", 0);
    condition.operator.normalized = "==".into();
    let mut set_name = row("host_call", 6);
    set_name.host_name = "SetItemName".into();
    set_name.arguments = vec![argument(
        "string",
        "泣鬼封魔刀",
        serde_json::json!("泣鬼封魔刀"),
    )];
    let script = fixture_script(vec![
        proc,
        get_name,
        dialogue,
        compare,
        condition,
        set_name,
        row("end_if", 7),
        row("end_proc", 8),
    ]);
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut player = PlayerState::default();
    player.inventory.craft[4] = Some(items.new_slot("古铜甲", 1).expect("source item"));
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
    let mut vm = TaskVm::new(&script).expect("task VM");

    assert!(matches!(
        vm.run_until_yield(&mut host).unwrap(),
        VmYield::Dialogue(DialogueYield { node_id, .. }) if node_id == "item-name-yield"
    ));
    assert_eq!(vm.string_variables()["物品名称"], "古铜甲");
    assert_eq!(source_comb_item(host.player).unwrap().name, "古铜甲");
    assert_eq!(vm.run_until_yield(&mut host).unwrap(), VmYield::Complete);
    assert_eq!(vm.variables()["比较结果"], 0);
    assert_eq!(source_comb_item(host.player).unwrap().name, "泣鬼封魔刀");
    assert!(host.effects.inventory_changed);
}
#[test]
fn compact_selection_is_validated_connection_local_and_non_consuming() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut prompt = row("choice_prompt", 2);
    prompt.id = "prompt".into();
    prompt.choices = vec![
        IrChoice {
            id: "accept-id".into(),
            source_ordinal: 1,
            label: "接受".into(),
        },
        IrChoice {
            id: "decline-id".into(),
            source_ordinal: 2,
            label: "拒绝".into(),
        },
    ];
    let mut read = row("read_choice", 3);
    read.target = operand("variable", "Sel", 0);
    let mut read_again = row("read_choice", 4);
    read_again.target = operand("variable", "Again", 0);
    let end_proc = row("end_proc", 5);
    let script = fixture_script(vec![proc, prompt, read, read_again, end_proc]);
    let mut vm = TaskVm::new(&script).unwrap();
    let mut host = FixtureHost::default();
    assert!(matches!(
        vm.run_until_yield(&mut host).unwrap(),
        VmYield::Choice(_)
    ));
    assert!(vm.resume_choice("forged-id").is_err());
    vm.resume_choice("decline-id").unwrap();
    assert_eq!(vm.run_until_yield(&mut host).unwrap(), VmYield::Complete);
    assert_eq!(vm.variables().get("Sel"), Some(&2));
    assert_eq!(vm.variables().get("Again"), Some(&2));
    assert_eq!(vm.compact_selection(), 2);

    let mut orphan_proc = row("proc", 1);
    orphan_proc.name = "Main".into();
    let mut orphan_read = row("read_choice", 2);
    orphan_read.target = operand("variable", "Orphan", 0);
    let orphan_script = fixture_script(vec![orphan_proc, orphan_read, row("end_proc", 3)]);
    let mut fresh = TaskVm::new(&orphan_script).unwrap();
    assert_eq!(
        fresh.run_until_yield(&mut FixtureHost::default()).unwrap(),
        VmYield::Complete
    );
    assert_eq!(fresh.variables()["Orphan"], 0);

    let mut retained = TaskVm::new(&orphan_script).unwrap();
    retained.set_compact_selection(vm.compact_selection());
    assert_eq!(
        retained
            .run_until_yield(&mut FixtureHost::default())
            .unwrap(),
        VmYield::Complete
    );
    assert_eq!(retained.variables()["Orphan"], 2);
}
#[test]
fn source_line_and_compact_choice_reject_generic_close_without_losing_capability() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut line = row("dialogue", 2);
    line.id = "close-safe-line".into();
    line.text = "必须正常翻页".into();
    let mut prompt = row("choice_prompt", 3);
    prompt.id = "close-safe-choice".into();
    prompt.choices = vec![
        IrChoice {
            id: "first".into(),
            source_ordinal: 1,
            label: "第一项".into(),
        },
        IrChoice {
            id: "second".into(),
            source_ordinal: 2,
            label: "第二项".into(),
        },
    ];
    let script = fixture_script(vec![proc, line, prompt, row("end_proc", 4)]);
    let mut player = PlayerState::default();
    let player_checkpoint = serde_json::to_value(&player).unwrap();
    let mut session =
        TaskDialogueSession::new(&script, "npc/close-safe".into(), &player).unwrap();

    let line = session.start(&mut player).unwrap();
    let (interaction_id, line_node_id) = match line.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Line,
            ..
        }) => (interaction_id, node_id),
        other => panic!("unexpected source line: {other:#?}"),
    };
    let error = session
        .respond(
            &interaction_id,
            &line_node_id,
            DialogueResponseKind::Close,
            "",
            &mut player,
        )
        .expect_err("source Talk has no generic Close response")
        .to_string();
    assert!(error.contains("dialogue line requires Continue"), "{error}");
    assert_eq!(serde_json::to_value(&player).unwrap(), player_checkpoint);

    let choice = session
        .respond(
            &interaction_id,
            &line_node_id,
            DialogueResponseKind::Continue,
            "",
            &mut player,
        )
        .expect("the same line capability remains pending");
    let (choice_node_id, second_choice_id) = match choice.message {
        Some(S2cMsg::DialogueNode {
            interaction_id: next_interaction_id,
            node_id,
            kind: DialogueNodeKind::Choice,
            choices,
            ..
        }) => {
            assert_eq!(next_interaction_id, interaction_id);
            (node_id, choices[1].id.clone())
        }
        other => panic!("unexpected compact source choice: {other:#?}"),
    };
    let error = session
        .respond(
            &interaction_id,
            &choice_node_id,
            DialogueResponseKind::Close,
            "",
            &mut player,
        )
        .expect_err("compact Select has no generic Close response")
        .to_string();
    assert!(error.contains("dialogue prompt requires Choose"), "{error}");
    assert_eq!(serde_json::to_value(&player).unwrap(), player_checkpoint);

    let completed = session
        .respond(
            &interaction_id,
            &choice_node_id,
            DialogueResponseKind::Choose,
            &second_choice_id,
            &mut player,
        )
        .expect("the same compact-choice capability remains pending");
    assert!(completed.complete);
    assert_eq!(session.connection_compact_selection(), 2);

    let mut authoritative_abort =
        TaskDialogueSession::new(&script, "npc/close-safe".into(), &player).unwrap();
    assert!(!authoritative_abort.start(&mut player).unwrap().complete);
    let ended = authoritative_abort
        .abort_for_authoritative_lifecycle()
        .expect("the server can explicitly abort a vanished NPC target");
    assert!(ended.complete);
    assert!(matches!(
        ended.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::End,
            ..
        })
    ));
    assert!(authoritative_abort.pending_message().is_none());
}
#[test]
fn source_table_adapter_replays_shared_capped_cp936_cursor() {
    let mut malformed = row("host_call", 11);
    malformed.host_name = "AddChoice".into();
    malformed.raw = "AddChoice(\"  查询：\",\"28-35级任务\" \" \")".into();
    assert_eq!(
        source_capped_strings(&malformed, &[20, 20, 20]).unwrap(),
        ["  查询：", "28-35级任务", " "]
    );

    let oversized = "A".repeat(25);
    let mut capped = row("host_call", 12);
    capped.host_name = "AddChoice".into();
    capped.raw = format!("AddChoice(\"{oversized}\",\"乙\",\"丙\")");
    let values = source_capped_strings(&capped, &[20, 20, 20]).unwrap();
    assert_eq!(values, ["A".repeat(19), ",".into(), ",".into()]);
}
#[test]
fn compact_selection_survives_separate_client_script_sessions_but_not_a_fresh_connection() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut prompt = row("choice_prompt", 2);
    prompt.id = "connection-prompt".into();
    prompt.choices = vec![
        IrChoice {
            id: "first".into(),
            source_ordinal: 1,
            label: "第一项".into(),
        },
        IrChoice {
            id: "second".into(),
            source_ordinal: 2,
            label: "第二项".into(),
        },
    ];
    let selecting_script = fixture_script(vec![proc, prompt, row("end_proc", 3)]);
    let mut player = PlayerState::default();
    let mut selecting =
        TaskDialogueSession::new(&selecting_script, "npc/select".into(), &player).unwrap();
    let pending = selecting.start(&mut player).unwrap();
    let (interaction_id, node_id) = match pending.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Choice,
            ..
        }) => (interaction_id, node_id),
        other => panic!("unexpected compact prompt: {other:#?}"),
    };
    let advance = selecting
        .respond(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Choose,
            "second",
            &mut player,
        )
        .unwrap();
    assert!(advance.complete);
    assert_eq!(selecting.connection_compact_selection(), 2);

    let mut orphan_proc = row("proc", 1);
    orphan_proc.name = "Main".into();
    let mut orphan_read = row("read_choice", 2);
    orphan_read.target = operand("variable", "Orphan", 0);
    let orphan_script = fixture_script(vec![orphan_proc, orphan_read, row("end_proc", 3)]);

    let mut retained =
        TaskDialogueSession::new(&orphan_script, "npc/orphan".into(), &player).unwrap();
    retained.apply_connection_compact_selection(selecting.connection_compact_selection());
    assert!(retained.start(&mut player).unwrap().complete);
    assert_eq!(retained.connection_client_variables()["Orphan"], 2);

    let mut fresh =
        TaskDialogueSession::new(&orphan_script, "npc/fresh".into(), &player).unwrap();
    assert!(fresh.start(&mut player).unwrap().complete);
    assert_eq!(fresh.connection_client_variables()["Orphan"], 0);
}
#[test]
fn table_choice_show_advances_then_get_waits_with_columns_and_zero_cancel() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut title = row("host_call", 2);
    title.host_name = "ChoiceTitle".into();
    title.raw = "ChoiceTitle(\"选择要去的地点\")".into();
    title.arguments = vec![argument("string", "", serde_json::json!("选择要去的地点"))];
    let mut first = row("host_call", 3);
    first.host_name = "AddChoice".into();
    first.raw = "AddChoice(\"杭州城\",\" \",\"免费\")".into();
    first.arguments = vec![
        argument("string", "", serde_json::json!("杭州城")),
        argument("string", "", serde_json::json!(" ")),
        argument("string", "", serde_json::json!("免费")),
    ];
    let mut second = row("host_call", 4);
    second.host_name = "AddChoice".into();
    second.raw = "AddChoice(\"仙霞岭\",\" \",\"100两\")".into();
    second.arguments = vec![
        argument("string", "", serde_json::json!("仙霞岭")),
        argument("string", "", serde_json::json!(" ")),
        argument("string", "", serde_json::json!("100两")),
    ];
    let mut show = row("host_call", 5);
    show.host_name = "ShowChoice".into();
    let mut get = row("host_call", 6);
    get.host_name = "GetChoice".into();
    get.arguments = vec![argument("variable", "目的地", serde_json::Value::Null)];
    let mut send = row("host_call", 7);
    send.host_name = "SendTaskVar".into();
    send.arguments = vec![argument("variable", "目的地", serde_json::Value::Null)];
    let script = fixture_script(vec![
        proc,
        title,
        first,
        second,
        show,
        get,
        send,
        row("end_proc", 8),
    ]);
    let mut player = PlayerState::default();
    let mut session = TaskDialogueSession::new(&script, "item/土地符".into(), &player)
        .expect("legacy choice session");

    let prompt = session.start(&mut player).expect("show source table");
    let shown = match prompt.presentation_messages.as_slice() {
        [S2cMsg::DialogueNode {
            node_id,
            kind: DialogueNodeKind::ChoiceTable,
            text,
            choices,
            requires_response: false,
            allow_cancel: true,
            ..
        }] => {
            assert_eq!(text, "选择要去的地点");
            assert_eq!(choices[0].columns, ["杭州城", " ", "免费"]);
            assert_eq!(choices[1].columns, ["仙霞岭", " ", "100两"]);
            node_id.clone()
        }
        other => panic!("unexpected ShowChoice presentation: {other:#?}"),
    };
    let (interaction_id, node_id, choice_id) = match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::ChoiceTable,
            text,
            choices,
            requires_response: true,
            allow_cancel: true,
            ..
        }) => {
            assert_eq!(text, "选择要去的地点");
            assert_eq!(choices.len(), 2);
            assert_eq!(node_id, shown);
            assert_eq!(choices[0].label, "杭州城");
            assert_eq!(choices[0].columns, ["杭州城", " ", "免费"]);
            assert_eq!(choices[0].source_ordinal, 1);
            assert_eq!(choices[1].label, "仙霞岭");
            assert_eq!(choices[1].columns, ["仙霞岭", " ", "100两"]);
            assert_eq!(choices[1].source_ordinal, 2);
            (interaction_id, node_id, choices[1].id.clone())
        }
        other => panic!("unexpected source table wait node: {other:#?}"),
    };
    let completed = session
        .respond(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Choose,
            &choice_id,
            &mut player,
        )
        .expect("resume legacy choice");

    assert!(completed.complete);
    assert!(completed.mutated);
    assert_eq!(player.task_vars.get("目的地"), Some(&2));

    let mut cancelled_player = PlayerState::default();
    let mut cancelled =
        TaskDialogueSession::new(&script, "item/土地符".into(), &cancelled_player)
            .expect("cancelled table session");
    let pending = cancelled.start(&mut cancelled_player).unwrap();
    let (interaction_id, node_id) = match pending.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::ChoiceTable,
            ..
        }) => (interaction_id, node_id),
        other => panic!("unexpected cancel table node: {other:#?}"),
    };
    let completed = cancelled
        .respond(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Cancel,
            "",
            &mut cancelled_player,
        )
        .expect("cancel source table");
    assert!(completed.complete);
    assert_eq!(cancelled_player.task_vars.get("目的地"), Some(&0));
}
#[test]
fn selected_zhibaishi_patch_runs_the_source_quiz_instead_of_stale_information_tables() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let catalogue = TaskIrCatalogue::load(&data).expect("task IR");
    let source = catalogue
        .script("talk/杭州城/知百事.txt")
        .expect("知百事 selected client script");
    assert_eq!(
        source.source.sha256,
        "19dab0d1ad5ffd391e05fecf1342ee494e6f8491ec319c4d476a62c34cfe05b0"
    );
    assert!(source.source.path.contains("talk2.big::"));
    assert_eq!(
        source.procedure_indices,
        HashMap::from([("Main".into(), 0), ("QST".into(), 24), ("Q2".into(), 402)])
    );
    assert_eq!(source.operation_counts.get("dialogue"), Some(&160));
    assert_eq!(source.operation_counts.get("choice_prompt"), Some(&50));
    assert_eq!(
        source
            .instructions
            .iter()
            .map(|instruction| instruction.choices.len())
            .sum::<usize>(),
        134
    );

    let mut player = PlayerState::default();
    crate::task_state::set_source_log(&mut player, "千年之恋", 35)
        .expect("enter selected quiz gate");
    let mut session = TaskDialogueSession::new(source, "npc/知百事".into(), &player).unwrap();
    let mut advance = session.start(&mut player).expect("start selected quiz");
    let mut lines = Vec::new();
    loop {
        match advance.message.as_ref() {
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind: DialogueNodeKind::Line,
                text,
                ..
            }) => {
                lines.push(text.clone());
                advance = session
                    .respond(
                        interaction_id,
                        node_id,
                        DialogueResponseKind::Continue,
                        "",
                        &mut player,
                    )
                    .expect("continue selected quiz introduction");
            }
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::Choice,
                choices,
                ..
            }) => {
                assert!((2..=3).contains(&choices.len()));
                break;
            }
            other => panic!("unexpected selected 知百事 quiz node: {other:#?}"),
        }
    }
    assert_eq!(lines.len(), 4);
    assert_eq!(
        lines[0],
        "过去未来，天文地理，诗词歌赋，三教九流，无所不知，无所不精。"
    );
    assert_eq!(lines[2], "老规矩，答对我两个问题我才会回答你的问题");
    assert!(!advance.complete);
}
#[test]
fn selected_source_task_namespaces_use_the_durable_lifecycle_ledger() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    invoke_player_host(
        &mut host,
        &mut variables,
        "SetTaskVar",
        vec![
            argument("variable", "进度", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(4)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddTaskVar",
        vec![
            argument("variable", "进度", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(-1)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "CountTaskVar",
        vec![
            argument("variable", "进度", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(-9)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddTaskLog",
        vec![argument(
            "string",
            "源任务",
            serde_json::Value::String("源任务".into()),
        )],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "SetTaskLog",
        vec![
            argument("variable", "源任务", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(5)),
        ],
    );

    assert_eq!(host.player.task_vars["进度"], 0);
    assert_eq!(variables["进度"], 0);
    assert_eq!(crate::task_state::source_log(host.player, "源任务"), 5);
    assert_eq!(host.player.task_state.records["源任务"].step, 5);
    assert_eq!(
        host.player.task_state.records["源任务"].status,
        xlqy3_shared::models::TaskLifecycleStatus::Active
    );

    invoke_player_host(
        &mut host,
        &mut variables,
        "DeleTaskLog",
        vec![argument(
            "string",
            "源任务",
            serde_json::Value::String("源任务".into()),
        )],
    );
    assert_eq!(crate::task_state::source_log(host.player, "源任务"), 0);
    assert_eq!(
        host.player.task_state.records["源任务"].status,
        xlqy3_shared::models::TaskLifecycleStatus::Active
    );
}
