#![cfg(test)]

use super::*;

#[test]
fn selected_han_chuang_immediate_handoff_completes_xian_lu_qi_cheng_step_two() {
    const TASK: &str = "仙侣起程";
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(&mut player, TASK, TASK, 0, false).unwrap();
    crate::task_state::set_source_log(&mut player, TASK, 2).unwrap();
    crate::task_state::set_source_var(&mut player, TASK, 2).unwrap();
    let letter = items
        .new_source_slot("慧海禅师的书信", 1)
        .expect("source letter");
    crate::inventory::receive_source_item(&mut player.inventory, &items, letter)
        .expect("receive source letter");

    let han = ir
        .script("talk/杭州城/韩闯.txt")
        .expect("韩闯 client script");
    let mut session =
        TaskDialogueSession::new(han, "han-chuang".into(), &player).expect("韩闯 session");
    let advance = session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &ir)
        .expect("execute immediate 仙侣起程 handoff");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert_eq!(crate::task_state::source_log(&player, TASK), 3);
    assert_eq!(player.task_vars.get(TASK), Some(&3));
    assert_eq!(player.task_vars.get("捕捉山鸡"), Some(&1));
    assert_eq!(
        player.task_state.records[TASK].status,
        xlqy3_shared::models::TaskLifecycleStatus::Completed
    );
    assert!(!player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "慧海禅师的书信"));
}
#[test]
fn selected_source_ferry_script_relocates_through_catalogued_load_map_and_stand() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let script = ir
        .script("task/传送/杭_太.txt")
        .expect("Hangzhou to Taihu source ferry task");
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 11_000,
        y: 7_000,
        gold: 1_000,
        move_running: true,
        basic_attack_target: "npc/old-map".into(),
        ..PlayerState::default()
    };
    let mut session =
        TaskDialogueSession::new(script, "杭州船夫".into(), &player).expect("task session");

    let advance = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crate::crafting::CraftingCatalogue::default(),
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("execute source ferry task");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.gold_changed);
    assert!(advance.effects.state_changed);
    assert!(advance.effects.travel_changed);
    assert_eq!(player.gold, 913);
    assert_eq!(player.map, "太湖");
    assert_eq!(
        (player.x, player.y, player.move_direction),
        (5_380, 16_758, 5)
    );
    assert!(!player.move_running);
    assert!(player.basic_attack_target.is_empty());
}
#[test]
fn unknown_source_load_map_rolls_back_the_player_and_interpreter() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut load = row("host_call", 2);
    load.host_name = "LoadMap".into();
    load.arguments = vec![argument(
        "string",
        r"\map\不存在\伪造地图.map",
        serde_json::Value::String(r"\map\不存在\伪造地图.map".into()),
    )];
    let mut stand = row("host_call", 3);
    stand.host_name = "Stand".into();
    stand.arguments = vec![
        argument("integer", "", serde_json::json!(100)),
        argument("integer", "", serde_json::json!(200)),
        argument("integer", "", serde_json::json!(5)),
    ];
    let mut script = fixture_script(vec![proc, load, stand, row("end_proc", 4)]);
    script.runtime = "server".into();
    script.virtual_path = r"\Task\test\unknown-map.txt".into();
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 321,
        y: 654,
        gold: 777,
        ..PlayerState::default()
    };
    let checkpoint = serde_json::to_value(&player).unwrap();
    let mut session =
        TaskDialogueSession::new(&script, "fixture".into(), &player).expect("task session");

    let error = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crate::crafting::CraftingCatalogue::default(),
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect_err("unknown map must fail closed")
        .to_string();

    assert!(error.contains("unknown source map"), "{error}");
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);
    assert!(session.travel_profile.pending_map.is_none());
}
#[test]
fn save_return_map_uses_static_safe_map_and_silent_punishment_gate() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(portals.pk_mode("杭州城"), 0);
    assert_eq!(portals.pk_mode("江陵府"), 0);
    assert_eq!(portals.pk_mode("太湖"), 1);

    let mut live_hangzhou = crate::world::MapInstance::new("杭州城".into());
    live_hangzhou.pk_mode = 4;
    let maps = HashMap::from([("杭州城".into(), live_hangzhou)]);
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 6_496,
        y: 8_432,
        return_map: "江陵府".into(),
        return_x: 3_104,
        return_y: 4_096,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut player);
    host.portals = Some(&portals);
    host.maps = Some(&maps);

    invoke_player_host(&mut host, &mut HashMap::new(), "SaveReturnMap", Vec::new());
    assert_eq!(
        (
            host.player.return_map.as_str(),
            host.player.return_x,
            host.player.return_y,
        ),
        ("杭州城", 6_496, 8_432),
        "the selected map INI remains authoritative over live SetMapPk state",
    );
    assert!(host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert!(host.world_actions.is_empty());

    host.mutated = false;
    host.player.map = "太湖".into();
    host.player.x = 5_380;
    host.player.y = 16_758;
    invoke_player_host(&mut host, &mut HashMap::new(), "SaveReturnMap", Vec::new());
    assert_eq!(
        (
            host.player.return_map.as_str(),
            host.player.return_x,
            host.player.return_y,
        ),
        ("杭州城", 6_496, 8_432),
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());

    host.player.map = "江陵府".into();
    host.player.x = 2_048;
    host.player.y = 2_080;
    host.player.source_flags[crate::source_flags::PUNISH] = 1;
    invoke_player_host(&mut host, &mut HashMap::new(), "SaveReturnMap", Vec::new());
    assert_eq!(
        (
            host.player.return_map.as_str(),
            host.player.return_x,
            host.player.return_y,
        ),
        ("杭州城", 6_496, 8_432),
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert!(host.world_actions.is_empty());
}
#[test]
fn selected_save_return_map_surface_pins_windows_command_and_two_calls() {
    if !selected_windows_sources_available() {
        return;
    }
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let client_functions =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Function.cpp"))
            .expect("selected Windows client task-host implementation");
    let wrapper_start = client_functions
        .find("BOOL GmFuncSaveReturnMap()")
        .expect("source SaveReturnMap client wrapper");
    let wrapper_end = client_functions[wrapper_start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| wrapper_start + offset)
        .expect("source SaveReturnMap client wrapper boundary");
    let wrapper = &client_functions[wrapper_start..wrapper_end];
    assert!(wrapper.contains(r#"GpSpc->SendCommand("住店", "");"#));

    let server_gameplay = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows server gameplay implementation");
    let host_start = server_gameplay
        .find("void __fastcall TMainForm::SaveReturnMap(KsSpc* Spc)")
        .expect("source SaveReturnMap server host");
    let host_end = server_gameplay[host_start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| host_start + offset)
        .expect("source SaveReturnMap server host boundary");
    let body = &server_gameplay[host_start..host_end];
    let ordered = [
        "if (Spc->m_Flags[FLAG_PUNISH])",
        "GmExtractFileName(Buf, Spc->m_MapFile);",
        "GmChangeFileExt(Buf, \"\");",
        "m_IniFile.GetInt(\"Pk\", Buf, 1) == 0",
        "strcpy(Spc->m_ReturnMap, Spc->m_MapFile);",
        "Spc->m_ReturnX = Spc->m_X;",
        "Spc->m_ReturnY = Spc->m_Y;",
    ]
    .map(|needle| body.find(needle).expect("source SaveReturnMap step"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "SaveReturnMap order diverged from the selected Windows server",
    );

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = ir
        .client_scripts
        .iter()
        .chain(&ir.server_scripts)
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "SaveReturnMap")
                    .then_some((
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.trim(),
                        instruction.arguments.len(),
                    ))
            })
        })
        .collect::<Vec<_>>();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            (r"\Talk\杭州城\仓库管理员.txt", 14, "SaveReturnMap();", 0,),
            (r"\Talk\江陵府\仓库管理员.txt", 14, "SaveReturnMap();", 0,),
        ],
    );
}
#[test]
fn source_return_and_fixed_map_hosts_preserve_windows_single_player_state() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut hangzhou = crate::world::MapInstance::new("杭州城".into());
    hangzhou.pk_mode = 0;
    let mut taihu = crate::world::MapInstance::new("太湖".into());
    taihu.pk_mode = 1;
    let mut cave = crate::world::MapInstance::new("七星洞二层".into());
    cave.pk_mode = 2;
    let maps = HashMap::from([
        ("杭州城".into(), hangzhou),
        ("太湖".into(), taihu),
        ("七星洞二层".into(), cave),
    ]);
    let mut player = PlayerState {
        map: "太湖".into(),
        x: 5_380,
        y: 16_758,
        return_map: "杭州城".into(),
        return_x: 10_015,
        return_y: 11_534,
        move_running: true,
        basic_attack_target: "npc/source-target".into(),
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

    invoke_player_host(&mut host, &mut variables, "ReturnCity", vec![]);
    assert_eq!(
        (
            host.player.map.as_str(),
            host.player.x,
            host.player.y,
            host.player.fight_map.as_str(),
            host.player.fight_x,
            host.player.fight_y,
        ),
        ("杭州城", 10_015, 11_534, "太湖", 5_380, 16_758)
    );
    assert!(!host.player.move_running);
    assert!(host.player.basic_attack_target.is_empty());

    invoke_player_host(&mut host, &mut variables, "ReturnBack", vec![]);
    assert_eq!(
        (host.player.map.as_str(), host.player.x, host.player.y),
        ("太湖", 5_380, 16_758)
    );

    host.player.map = "杭州城".into();
    host.player.x = 8_142;
    host.player.y = 7_777;
    invoke_player_host(&mut host, &mut variables, "SaveFixedMap", vec![]);
    assert_eq!(
        (
            host.player.fixed_map.as_str(),
            host.player.fixed_x,
            host.player.fixed_y,
        ),
        ("杭州城", 8_142, 7_777)
    );
    host.player.map = "太湖".into();
    host.player.x = 1;
    host.player.y = 2;
    invoke_player_host(&mut host, &mut variables, "GotoFixedMap", vec![]);
    assert_eq!(
        (host.player.map.as_str(), host.player.x, host.player.y),
        ("杭州城", 8_142, 7_777)
    );

    host.player.map = "七星洞二层".into();
    host.player.x = 99;
    host.player.y = 100;
    invoke_player_host(&mut host, &mut variables, "SaveFixedMap", vec![]);
    assert_eq!(host.player.fixed_map, "杭州城");
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("当前地图不能定位")
    );
    assert!(host.effects.travel_changed);
}
#[test]
fn selected_mirror_reward_with_a_full_bag_completes_and_holds_the_overflow() {
    const TASK: &str = "【启缘篇】东施借镜";
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState::default();
    crate::task_state::activate_from_source(&mut player, TASK, TASK, 0, false).unwrap();
    crate::task_state::set_source_log(&mut player, TASK, 1).unwrap();
    crate::task_state::set_source_var(&mut player, "东施借镜", 2).unwrap();
    player.inventory.bag[0] = Some(items.new_slot("铜镜", 1).expect("mirror"));
    for slot in player.inventory.bag.iter_mut().skip(1) {
        *slot = Some(items.new_slot("古铜甲", 1).expect("filler equipment"));
    }
    let reward = ir
        .script("task/杭州城/东施借镜.txt")
        .expect("server reward script");
    let mut session =
        TaskDialogueSession::new(reward, "reward".into(), &player).expect("reward session");

    // Act
    let advance = session
        .start_with_runtime(&mut player, &objectives, &items, &skills, &ir)
        .expect("source AddSpcItem never fails on a full bag");

    // Assert: GameMain.cpp AddSpcItem appends to m_PickItem, so the reward
    // completes and the item that does not fit waits on the cursor.
    assert!(advance.complete);
    assert_eq!(crate::task_state::source_log(&player, TASK), 2);
    assert!(!player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "铜镜"));
    assert_eq!(
        player
            .inventory
            .cursor
            .as_ref()
            .map(|item| item.name.as_str()),
        Some("止血散")
    );
    assert!(advance
        .effects
        .system_messages
        .iter()
        .any(|text| text == "背包已满，止血散已放在鼠标上，请整理背包"));
}
#[test]
fn zang_xian_magic_soul_exchange_consumes_one_soul_and_grants_one_source_reward() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let mut map = crate::world::MapInstance::new("杭州城".into());
    map.npcs.push(task_test_npc(
        "藏仙",
        1_020,
        1_010,
        xlqy3_shared::models::EntityState::Stand,
    ));
    let maps = HashMap::from([("杭州城".into(), map)]);
    let mut rewards = crate::death_scripts::SourceDeathScriptCatalogue::default();
    let mut player = PlayerState {
        name: "魔魄兑换者".into(),
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        level: 80,
        asc_class: xlqy3_shared::models::AscClass::Third,
        exp: 0,
        numen: 0,
        gold: 0,
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(items.new_slot("魔魄", 1).expect("magic soul"));
    let script = ir
        .script("task/宝洞/魔魄奖励.txt")
        .expect("magic-soul reward script");
    let mut session =
        TaskDialogueSession::new_detached_script(script, "npc/藏仙".into(), &player)
            .expect("magic-soul exchange session");

    // Act
    let advance = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crate::crafting::CraftingCatalogue::default(),
            &skills,
            &ir,
            &maps,
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("execute source magic-soul exchange");

    // Assert
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert_eq!(player.effects.item_use_cooldown, 2);
    assert!(!player
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "魔魄"));
    // Without the fixed experience of the day's first 魔魄 (`soul_exp`).
    player.exp -= crate::v3_config::current().economy.soul_exchange.exp;
    let reward_deltas = [player.exp, i64::from(player.numen), player.gold as i64];
    assert_eq!(reward_deltas.iter().filter(|value| **value > 0).count(), 1);
    assert!(
        [1_000, 10_000, 100_000, 1_000_000].contains(&player.exp)
            || [100, 1_000, 10_000, 100_000].contains(&player.numen)
            || [1_000, 10_000, 100_000, 1_000_000].contains(&(player.gold as i64))
    );
    let effects = advance
        .effects
        .presentations
        .iter()
        .filter_map(|event| match event {
            TaskPresentationEvent::ActorEffect(effect) => Some(effect.skill_id.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(effects.len(), 1);
    assert!(["004", "005", "006", "007"]
        .iter()
        .any(|suffix| effects[0].contains(suffix)));
}
#[test]
fn source_item_use_zero_retains_the_item_while_the_patch_handoff_runs() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let script = ir
        .script("task/物品/一次飞升丹.txt")
        .expect("selected item script");
    let selected_item = items.new_slot("一次飞升丹", 2).expect("selected item");
    let mut player = PlayerState::default();
    player.inventory.bag[3] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 3,
        selected_item,
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(script, &player, &intent).expect("item session");

    let prompt = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crate::crafting::CraftingCatalogue::default(),
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("source item script");

    let (interaction_id, node_id) = match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Line,
            text,
            ..
        }) if text == "你的等级不到60级不能飞升" => (interaction_id, node_id),
        other => panic!("unexpected one-time ascension pill prompt: {other:#?}"),
    };
    assert!(!prompt.complete);
    assert!(!prompt.mutated);
    assert_eq!(session.item_was_consumed(), Some(false));
    assert_eq!(player.inventory.bag[3].as_ref().unwrap().quantity, 2);

    let advance = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Continue,
            "",
            "",
            &mut player,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                portals: Some(&portals),
                ..TaskRuntime::default()
            },
        )
        .expect("finish selected low-level ascension pill branch");
    assert!(advance.complete);
    assert!(!advance.mutated);
    assert_eq!(session.item_was_consumed(), Some(false));
    assert_eq!(player.inventory.bag[3].as_ref().unwrap().quantity, 2);
}
#[test]
fn server_runscript_continues_then_consumes_before_client_dialogue() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let mut ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");

    let mut client_proc = row("proc", 1);
    client_proc.name = "Main".into();
    let mut line = row("dialogue", 2);
    line.id = "item-dialogue".into();
    line.speaker = "主角".into();
    line.text = "物品脚本已经提交".into();
    let mut client = fixture_script(vec![client_proc, line, row("end_proc", 3)]);
    client.id = "talk\\fixture\\item-dialogue.txt".into();
    client.virtual_path = "\\Talk\\fixture\\item-dialogue.txt".into();
    ir.client_scripts.push(client);

    let mut server_proc = row("proc", 1);
    server_proc.name = "Main".into();
    let mut run_script = row("script_handoff", 2);
    run_script.host_name = "RunScript".into();
    run_script.target_runtime = "client".into();
    run_script.target = IrOperand {
        kind: "path".into(),
        name: "\\Talk\\fixture\\item-dialogue.txt".into(),
        raw: "\\Talk\\fixture\\item-dialogue.txt".into(),
        value: 0,
    };
    run_script.normalized_target = "talk\\fixture\\item-dialogue.txt".into();
    run_script.resolution = "resolved".into();
    let mut use_item = row("host_call", 3);
    use_item.host_name = "UseItem".into();
    use_item.arguments = vec![argument("integer", "", serde_json::json!(1))];
    let mut server =
        fixture_script(vec![server_proc, run_script, use_item, row("end_proc", 4)]);
    server.id = "task\\fixture\\item.txt".into();
    server.runtime = "server".into();
    server.virtual_path = "\\Task\\fixture\\item.txt".into();

    let selected_item = items.new_slot("比武礼包", 1).expect("selected item");
    let mut player = PlayerState::default();
    player.inventory.bag[0] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item,
        script_file: server.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(&server, &player, &intent).expect("item session");

    let advance = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crate::crafting::CraftingCatalogue::default(),
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("server then client item script");

    assert!(!advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert_eq!(session.item_was_consumed(), Some(true));
    assert!(player.inventory.bag[0].is_none());
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            text,
            ..
        }) if text == "物品脚本已经提交"
    ));
}
#[test]
fn production_lore_book_runs_patch_popup_teleport_and_story_elder_item_task() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let maps = HashMap::new();

    macro_rules! runtime {
        () => {
            TaskRuntime {
                objectives: Some(&objectives),
                items: Some(&items),
                crafting: None,
                skills: Some(&skills),
                ir: Some(&ir),
                online_players: None,
                maps: Some(&maps),
                portals: Some(&portals),
                passability: None,
                drops: None,
                flowers: None,
                rewards: None,
            }
        };
    }

    fn finish_fade(
        session: &mut TaskDialogueSession,
        player: &mut PlayerState,
        runtime: TaskRuntime<'_>,
    ) -> DialogueAdvance {
        let now = Instant::now();
        let (interaction_id, fade_id) = {
            let pending = session
                .pending_screen_fade
                .as_mut()
                .expect("selected popup screen fade");
            pending.deadline = now;
            (pending.interaction_id.clone(), pending.fade_id.clone())
        };
        match session
            .acknowledge_screen_fade_inner(&interaction_id, &fade_id, player, runtime, now)
            .expect("complete selected popup screen fade")
        {
            ScreenFadeCompletion::Advanced(advance) => advance,
            other => panic!("selected popup fade did not advance: {other:#?}"),
        }
    }

    fn continue_line(
        session: &mut TaskDialogueSession,
        player: &mut PlayerState,
        advance: &DialogueAdvance,
        runtime: TaskRuntime<'_>,
    ) -> DialogueAdvance {
        let Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Line,
            ..
        }) = advance.message.as_ref()
        else {
            panic!("selected dialogue did not yield a line: {advance:#?}");
        };
        session
            .respond_inner(
                interaction_id,
                node_id,
                DialogueResponseKind::Continue,
                "",
                "",
                player,
                runtime,
            )
            .expect("continue selected dialogue line")
    }

    let popup = ir
        .script(r"talk\主角\仙侣.txt")
        .expect("selected talk2 lore popup");
    assert_eq!(
        popup.source.sha256,
        "34a5676138697bf621713ecf25db6c90d7b73077d57c2c9b242a755f6376b7eb"
    );
    assert!(popup.source.path.contains("talk2.big::"));
    let story_elder = ir
        .script(r"talk\杭州城\故事老人.txt")
        .expect("selected talk2 Story Elder");
    assert_eq!(
        story_elder.source.sha256,
        "2247440a447cea946a7d0c371380ca4566fb3924a94b5fa36f83a48659003617"
    );
    let trap = ir
        .script(r"trap\华东\杭州城\新手\故事老人.txt")
        .expect("reachable selected Story Elder trap");
    assert_eq!(trap.runtime, "server");

    let item_script = ir
        .script(r"task\物品\尺素仙笺.txt")
        .expect("selected lore-book item script");
    let selected_item = items.new_slot("尺素仙笺", 1).expect("selected lore book");
    let mut player = PlayerState::default();
    player.inventory.bag[2] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 2,
        selected_item,
        script_file: item_script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut item_session = TaskDialogueSession::new_item_script(item_script, &player, &intent)
        .expect("lore-book item session");

    let fade_out = item_session
        .start_inner(&mut player, runtime!())
        .expect("start selected lore popup");
    assert!(matches!(
        fade_out.message,
        Some(S2cMsg::ScreenFade {
            from_level: 32,
            target_level: 0,
            requires_completion: true,
            ..
        })
    ));
    assert_eq!(
        player.inventory.bag[2].as_ref().map(|item| item.quantity),
        Some(1),
        "UseItem(0) must retain the lore book while its popup runs"
    );

    let expected_lore = [
        "上古传说，神魔大战，不周山折，天陷西北，地陷西南，五色灵石，女娲补天",
        "这传说至今已有数千年，然而却有几个秘密一直困扰着世人",
        "当年传说中的神通无穷的神魔今又何在？女娲补天所剩五块灵石又在何处？这五块灵石到底存在着什么秘密？现今流行的修仙修魔之说根据何在？除了艰难的修炼又有否捷径可走......",
        "让我们随着故事老人的娓娓道来,去追寻这一个个亘古相传的神秘传说吧!",
    ];
    let mut advance = finish_fade(&mut item_session, &mut player, runtime!());
    for expected in expected_lore {
        assert!(matches!(
            advance.message.as_ref(),
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::Line,
                text,
                ..
            }) if text == expected
        ));
        advance = continue_line(&mut item_session, &mut player, &advance, runtime!());
    }
    assert!(matches!(
        advance.message,
        Some(S2cMsg::ScreenFade {
            from_level: 0,
            target_level: 32,
            requires_completion: true,
            ..
        })
    ));
    advance = finish_fade(&mut item_session, &mut player, runtime!());
    assert!(matches!(
        advance.message.as_ref(),
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            text,
            ..
        }) if text == "我可以免费把你送到故事老人那，少侠是否需要我送你一程呢？"
    ));
    advance = continue_line(&mut item_session, &mut player, &advance, runtime!());
    let (interaction_id, node_id, accept_choice) = match advance.message.as_ref() {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Choice,
            choices,
            ..
        }) => {
            assert_eq!(
                choices
                    .iter()
                    .map(|choice| choice.label.as_str())
                    .collect::<Vec<_>>(),
                ["多谢帮忙", "不需要"]
            );
            (
                interaction_id.clone(),
                node_id.clone(),
                choices[0].id.clone(),
            )
        }
        other => panic!("unexpected lore transport choice: {other:#?}"),
    };
    advance = item_session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Choose,
            &accept_choice,
            "",
            &mut player,
            runtime!(),
        )
        .expect("accept selected Story Elder transport");
    assert!(advance.complete);
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::End,
            ..
        })
    ));
    assert_eq!(item_session.item_was_consumed(), Some(false));
    assert_eq!(
        player.map,
        portals
            .resolve_script_map(r"\map\华东\杭州城.map")
            .expect("selected Hangzhou map")
    );
    assert_eq!(
        (player.x, player.y, player.move_direction),
        (20_850, 8_999, 5)
    );
    assert_eq!(
        player.inventory.bag[2].as_ref().map(|item| item.quantity),
        Some(1)
    );

    let mut elder_session =
        TaskDialogueSession::new(story_elder, "story-elder".into(), &player)
            .expect("Story Elder dialogue session");
    advance = elder_session
        .start_inner(&mut player, runtime!())
        .expect("start selected Story Elder dialogue");
    assert!(matches!(
        advance.message.as_ref(),
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            text,
            ..
        }) if text == "我要讲的故事会很长、很久，你有耐心听吗？"
    ));
    advance = continue_line(&mut elder_session, &mut player, &advance, runtime!());
    let (interaction_id, node_id, listen_choice) = match advance.message.as_ref() {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Choice,
            choices,
            ..
        }) => {
            assert_eq!(
                choices
                    .iter()
                    .map(|choice| choice.label.as_str())
                    .collect::<Vec<_>>(),
                ["您讲吧!", "算了，我不想听了。"]
            );
            (
                interaction_id.clone(),
                node_id.clone(),
                choices[0].id.clone(),
            )
        }
        other => panic!("unexpected Story Elder choice: {other:#?}"),
    };
    advance = elder_session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Choose,
            &listen_choice,
            "",
            &mut player,
            runtime!(),
        )
        .expect("listen to selected Story Elder introduction");

    let mut story_lines = Vec::new();
    loop {
        match advance.message.as_ref() {
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::Line,
                text,
                ..
            }) => {
                story_lines.push(text.clone());
                advance = continue_line(&mut elder_session, &mut player, &advance, runtime!());
            }
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::End,
                ..
            }) => break,
            other => panic!("unexpected Story Elder progression: {other:#?}"),
        }
    }
    assert!(advance.complete);
    assert_eq!(story_lines.len(), 6);
    assert!(story_lines[0].starts_with("在这世上，有神、仙、妖、魔"));
    assert_eq!(story_lines[5], "先去找<color=255,128,64>韩闯</color>吧.");
    assert!(player.inventory.bag[2].is_none());
    assert_eq!(player.task_vars.get("序言"), Some(&1));
    assert_eq!(player.task_state.source_logs.get("序言"), Some(&0));
    assert_eq!(
        player.task_state.records["序言"].status,
        xlqy3_shared::models::TaskLifecycleStatus::Active
    );
}
#[test]
fn take_item_skips_the_current_source_item_and_use_item_typo_scans_its_integer() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut take = row("host_call", 2);
    take.host_name = "TakeItem".into();
    take.arguments = vec![
        argument("string", "一次飞升丹", serde_json::json!("一次飞升丹")),
        argument("integer", "", serde_json::json!(1)),
    ];
    let mut malformed = row("host_call", 3);
    malformed.host_name = "UseItem".into();
    malformed.raw = "UseItem(\"一次飞升丹\"，1）".into();
    malformed.arguments = vec![argument(
        "malformed-string",
        "",
        serde_json::json!("一次飞升丹\"，1）"),
    )];
    let mut script = fixture_script(vec![proc, take, malformed, row("end_proc", 4)]);
    script.runtime = "server".into();
    script.virtual_path = "\\Task\\fixture\\active-item.txt".into();
    let mut player = PlayerState::default();
    player.inventory.bag[0] = Some(items.new_slot("一次飞升丹", 2).expect("selected item"));
    player.inventory.bag[1] =
        Some(items.new_slot("一次飞升丹", 2).expect("second source item"));
    // Production item admission migrates stable list-node identities
    // before it creates ItemScriptUse. This synthetic VM fixture must
    // enter through the same invariant or TakeItem's list traversal would
    // legitimately change the selected item's previously-zero identity.
    player.inventory.normalize_source_item_order();
    let selected_item = player.inventory.bag[0]
        .as_ref()
        .expect("selected item after normalization")
        .clone();
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item,
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(&script, &player, &intent).expect("item session");

    let advance = session
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crate::crafting::CraftingCatalogue::default(),
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("source current-item protection");

    assert!(advance.complete);
    assert_eq!(session.item_was_consumed(), Some(true));
    assert_eq!(player.inventory.bag[0].as_ref().unwrap().quantity, 1);
    assert_eq!(player.inventory.bag[1].as_ref().unwrap().quantity, 2);
}
#[test]
fn painted_boat_reward_replays_source_numeric_scan_for_trailing_quote() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let script = ir
        .script("task/主线任务/杭州画舫奖励.txt")
        .expect("杭州画舫 reward script");
    let take = script
        .instructions
        .iter()
        .find(|instruction| {
            instruction.source_line == 27 && instruction.host_name == "TakeItem"
        })
        .expect("malformed source TakeItem");
    assert_eq!(take.raw, "TakeItem(\"柳府腰牌\",1\")");
    assert_eq!(take.arguments[1].kind, "raw");
    assert_eq!(source_scanned_integer_or(take, 1, 1), 1);

    let mut player = PlayerState::default();
    player.inventory.bag[0] = Some(xlqy3_shared::models::ItemSlot {
        name: "柳府腰牌".into(),
        quantity: 1,
        ..Default::default()
    });
    player.inventory.normalize_source_item_order();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.invoke_maps(take, &mut variables, &mut HashMap::new())
        .expect("selected source typo must retain original numeric scan");
    assert!(host.player.inventory.bag[0].is_none());
    assert!(host.mutated);
    assert!(host.effects.inventory_changed);
}
#[test]
fn selected_source_input_and_character_restore_surface_is_exact() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = [
        "InputValue",
        "GetInput",
        "SetTaskStr",
        "GetDelName",
        "RestorePlayer",
    ];
    let mut rows = HashMap::<String, Vec<(String, String, u32)>>::new();
    for script in ir.client_scripts.iter().chain(&ir.server_scripts) {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable
                && selected.contains(&instruction.host_name.as_str())
            {
                rows.entry(instruction.host_name.clone())
                    .or_default()
                    .push((
                        script.runtime.clone(),
                        script.virtual_path.clone(),
                        instruction.source_line,
                    ));
            }
        }
    }

    assert_eq!(rows["InputValue"].len(), 12);
    assert_eq!(rows["GetInput"].len(), 12);
    assert_eq!(rows["SetTaskStr"].len(), 10);
    assert_eq!(
        rows["GetDelName"],
        [(
            "server".into(),
            "\\Task\\特殊道具\\通灵恢复丹.txt".into(),
            9,
        )],
    );
    assert_eq!(
        rows["RestorePlayer"],
        [(
            "server".into(),
            "\\Task\\特殊道具\\通灵恢复丹.txt".into(),
            15,
        )],
    );
    let mut input_paths: Vec<_> = rows["InputValue"]
        .iter()
        .map(|(_, path, _)| path.as_str())
        .collect();
    input_paths.sort_unstable();
    assert_eq!(
        input_paths,
        [
            "\\Talk\\主角\\奇门遁甲符.txt",
            "\\Talk\\主角\\易名丹.txt",
            "\\Talk\\主角\\答题纸.txt",
            "\\Talk\\主角\\红名传送符.txt",
            "\\Talk\\主角\\红名召唤符.txt",
            "\\Talk\\主角\\通灵传送符.txt",
            "\\Talk\\主角\\通灵召唤符.txt",
            "\\Talk\\主角\\通灵恢复丹.txt",
            "\\Talk\\主角\\通缉流放符.txt",
            "\\Talk\\杭州城\\智者.txt",
            "\\Talk\\杭州城\\聚义碑.txt",
            "\\Talk\\杭州城\\茅山道士.txt",
        ],
    );
}
#[test]
fn set_task_string_retains_the_old_value_when_source_name_validation_rejects_input() {
    assert!(source_valid_task_string_value("NPC甲123Ab"));
    assert!(!source_valid_task_string_value("NPC 甲"));
    assert!(!source_valid_task_string_value("NPC-甲"));
    assert!(!source_valid_task_string_value("😀"));
    let (excluded, _, had_errors) = encoding_rs::GBK.decode(&[0xd7, 0xfc]);
    assert!(!had_errors);
    assert!(!source_valid_task_string_value(&excluded));

    let mut player = PlayerState::default();
    player.task_strings.insert("Name".into(), "月老".into());
    let mut variables = HashMap::new();
    let arguments = vec![argument("variable", "Name", serde_json::Value::Null)];

    let mut invalid_strings = HashMap::from([("Name".into(), "月 老".into())]);
    let mut invalid_host = PlayerTaskHost::new(&mut player);
    invalid_host.persist_current_time = false;
    invoke_player_host_with_strings(
        &mut invalid_host,
        &mut variables,
        &mut invalid_strings,
        "SetTaskStr",
        arguments.clone(),
    );
    assert_eq!(
        invalid_host
            .player
            .task_strings
            .get("Name")
            .map(String::as_str),
        Some("月老"),
    );
    assert!(!invalid_host.mutated);
    assert_eq!(
        invalid_host.effects.presentations,
        [TaskPresentationEvent::SystemMessage(
            "输入文字不合法".into(),
        )],
    );

    let mut valid_strings = HashMap::from([("Name".into(), "铁匠123".into())]);
    let mut valid_host = PlayerTaskHost::new(invalid_host.player);
    valid_host.persist_current_time = false;
    invoke_player_host_with_strings(
        &mut valid_host,
        &mut variables,
        &mut valid_strings,
        "SetTaskStr",
        arguments,
    );
    assert_eq!(
        valid_host
            .player
            .task_strings
            .get("Name")
            .map(String::as_str),
        Some("铁匠123"),
    );
    assert!(valid_host.mutated);
    assert!(valid_host.effects.system_messages.is_empty());
    assert!(valid_host.effects.presentations.is_empty());
}
#[test]
fn find_player_returns_the_exact_global_source_result_codes() {
    let active_names = HashSet::from(["主角".to_string(), "已占用".to_string()]);
    let mut player = PlayerState {
        name: "主角".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let arguments = vec![
        argument("variable", "Name", serde_json::Value::Null),
        argument("variable", "Result", serde_json::Value::Null),
    ];
    let mut host = PlayerTaskHost::new(&mut player);
    host.active_character_names = Some(&active_names);

    for (name, expected) in [
        ("已占用", 1),
        ("可用名", 0),
        ("含 空格", 2),
        ("😀", 2),
        ("", 0),
    ] {
        host.player.task_strings.insert("Name".into(), name.into());
        invoke_player_host(&mut host, &mut variables, "FindPlayer", arguments.clone());
        assert_eq!(
            variables["Result"], expected,
            "unexpected FindPlayer result for {name:?}",
        );
    }
    assert!(!host.mutated);
    assert!(host.database_actions.is_empty());
}
#[test]
fn rename_player_stages_the_identity_and_rebinds_later_audit_actor_names() {
    let mut player = PlayerState {
        name: "旧名".into(),
        ..PlayerState::default()
    };
    player.task_strings.insert("Name".into(), "新名".into());
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    invoke_player_host(
        &mut host,
        &mut variables,
        "RenamePlayer",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "MsgLog",
        vec![
            argument(
                "string",
                "易名丹",
                serde_json::Value::String("易名丹".into()),
            ),
            argument(
                "string",
                "改名成功",
                serde_json::Value::String("改名成功".into()),
            ),
        ],
    );

    assert_eq!(host.player.name, "旧名", "the session owns the commit");
    assert_eq!(
        host.database_actions,
        [TaskDatabaseAction::RenamePlayer {
            new_name: "新名".into(),
        }],
    );
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::AuditLog {
            category: "易名丹".into(),
            actor: "新名".into(),
            text: "改名成功".into(),
        }],
    );
    assert!(!host.mutated);
}
#[test]
fn selected_goto_player_surface_is_exactly_the_item_and_dormant_paid_server_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable && instruction.host_name == "GotoPlayer" {
                calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.arguments[0].variable(),
                ));
            }
        }
    }
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            (r"\Task\活动\通灵传送.txt", 14, Some("Name")),
            (r"\Task\特殊道具\通灵传送符.txt", 9, Some("Name"),),
        ],
    );
    assert!(
        ir.client_scripts
            .iter()
            .all(|script| script.virtual_path != r"\Talk2\杭州城\蔡邕.txt"),
        "the excluded talk2 paid route must not become a browser route",
    );
}
