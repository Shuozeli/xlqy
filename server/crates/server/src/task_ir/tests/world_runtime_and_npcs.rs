#![cfg(test)]

use super::*;

#[test]
fn selected_team_flower_item_copies_the_source_name_and_consumes_one() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let passability = crate::passability::PassabilityMap::new();
    let script = ir
        .script("task/物品/百花同名丹.txt")
        .expect("selected team-flower item script");
    let selected_item = items
        .new_slot("百花同名丹", 2)
        .expect("selected team-flower item");
    let mut actor = PlayerState {
        name: "主角".into(),
        map: "杭州城".into(),
        flower: "瑞圣花".into(),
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
    let mut teammate = online_player(
        "队友",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        900,
        700,
    );
    teammate.teammate_query.flower = "曼陀罗花".into();
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/team-flower-item".into(),
        leader: "队友".into(),
        members: vec!["队友".into(), "主角".into()],
    });
    let mut session =
        TaskDialogueSession::new_item_script(script, &actor, &intent).expect("item VM");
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
            &online,
            &HashMap::new(),
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("execute selected team-flower item script");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert!(advance.effects.state_changed);
    assert_eq!(
        advance.effects.system_messages,
        ["你已经和队友拥有相同的前世花名了"]
    );
    assert_eq!(advance.world_actions.len(), 1);
    assert_actor_effect(&advance.world_actions[0], "效果/升级/001");
    assert_eq!(actor.flower, "曼陀罗花");
    assert_eq!(
        actor.inventory.bag[0]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("百花同名丹", 1))
    );
    assert_eq!(session.item_was_consumed(), Some(true));
}
#[test]
fn source_skill_level_query_returns_the_exact_learned_level_or_zero() {
    let mut player = PlayerState::default();
    player.skills.push(xlqy3_shared::models::SkillEntry {
        skill_id: "生活/挖矿".into(),
        name: "采矿".into(),
        level: 7,
        exp: 321,
        cooldown_ticks: 4,
    });
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    for (name, target, expected) in [("采矿", "已学等级", 7), ("挖矿", "未学等级", 0)]
    {
        invoke_player_host(
            &mut host,
            &mut variables,
            "GetSkillLevel",
            vec![
                argument("string", name, serde_json::json!(name)),
                argument("variable", target, serde_json::Value::Null),
            ],
        );
        assert_eq!(variables[target], expected);
    }
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn selected_client_skill_level_query_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut names = Vec::new();
    for script in &ir.client_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "GetSkillLevel" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 2);
            names.push(
                instruction.arguments[0]
                    .string()
                    .expect("source skill name")
                    .to_string(),
            );
            assert!(instruction.arguments[1].variable().is_some());
        }
    }
    names.sort();
    assert_eq!(names.len(), 16);
    assert_eq!(
        names.iter().filter(|name| name.as_str() == "剥取").count(),
        2
    );
    names.dedup();
    assert_eq!(
        names,
        [
            "制药",
            "制造鞋",
            "剥取",
            "挖矿",
            "捕捉宠物",
            "摘取",
            "炼丹",
            "烹饪",
            "造帽子",
            "造护腕",
            "造武器",
            "造衣服",
            "酿酒",
            "采矿",
            "采集",
        ]
        .map(str::to_string)
    );
}
#[test]
fn source_npc_attack_queues_only_a_quoted_name_for_post_commit_publication() {
    let mut player = PlayerState {
        name: "挑战者".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(
        &mut host,
        &mut variables,
        "NpcAttack",
        vec![argument("string", "钟兴", serde_json::json!("钟兴"))],
    );
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::NpcAttackPlayer {
            map_id: "杭州城".into(),
            npc_name: "钟兴".into(),
            player_name: "挑战者".into(),
        }]
    );

    host.world_actions.clear();
    invoke_player_host(
        &mut host,
        &mut variables,
        "NpcAttack",
        vec![argument("variable", "魔界守门犬", serde_json::Value::Null)],
    );
    assert!(host.world_actions.is_empty());
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn selected_client_npc_attack_surface_preserves_all_scanner_forms() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut quoted = 0usize;
    let mut variable = Vec::new();
    let mut names = Vec::new();
    for script in &ir.client_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "NpcAttack" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            if let Some(name) = instruction.arguments[0].string() {
                quoted += 1;
                names.push(name.to_string());
            } else {
                variable.push(
                    instruction.arguments[0]
                        .variable()
                        .expect("NpcAttack source variable")
                        .to_string(),
                );
            }
        }
    }
    names.sort();
    names.dedup();
    assert_eq!(quoted, 153);
    assert_eq!(variable, ["魔界守门犬"]);
    assert_eq!(names.len(), 49);
}
#[test]
fn every_source_npc_attack_spelling_reaches_the_npc_attack_host() {
    // Arrange: the original has two spellings of one action. The client
    // script function `NpcAttack` (RegFunc, Function.cpp:32, 278-290)
    // sends the network command 「NPC攻击」, which the server applies in
    // GameMain.cpp:9180-9189 (ACT_TALK -> ACT_INIT). A script could also
    // send 「NPC攻击」 itself through SendCommand / SendCommandToMap.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let templates: std::collections::HashSet<String> = crate::world::load_npc_templates(&data)
        .expect("production NPC templates")
        .into_values()
        .map(|template| template.name)
        .collect();
    let mojibake_command = "NPC¹¥»÷"; // 「NPC攻击」 GBK bytes read as Latin-1

    // Act
    let mut host_calls = 0usize;
    let mut stray = Vec::new();
    let mut missing_templates = std::collections::BTreeSet::new();
    for (side, script) in ir
        .client_scripts
        .iter()
        .map(|script| ("client", script))
        .chain(ir.server_scripts.iter().map(|script| ("server", script)))
    {
        for instruction in &script.instructions {
            let raw = instruction.raw.to_lowercase();
            let mentions = raw.contains("npcattack")
                || instruction.raw.contains("NPC攻击")
                || instruction.raw.contains(mojibake_command);
            if instruction.host_name == "NpcAttack" && instruction.op == "host_call" {
                host_calls += 1;
                if side != "client" || !script.virtual_path.starts_with("\\Talk\\") {
                    stray.push(format!(
                        "{side} {}: {}",
                        script.virtual_path, instruction.raw
                    ));
                }
                if let Some(name) = instruction.arguments[0].string() {
                    let name = name.split('"').next().unwrap_or(name);
                    if !templates.contains(name) {
                        missing_templates.insert(name.to_string());
                    }
                }
            } else if mentions {
                // Any other spelling (case variant, SendCommand form,
                // unsupported or unresolved op) would bypass the host.
                stray.push(format!(
                    "{side} {} [{} {}]: {}",
                    script.virtual_path, instruction.op, instruction.host_name, instruction.raw
                ));
            }
        }
    }

    // Assert
    assert_eq!(host_calls, 154, "every NpcAttack call is a typed host call");
    assert!(stray.is_empty(), "{stray:#?}");
    assert!(
        missing_templates.is_empty(),
        "NpcAttack targets without an NPC template: {missing_templates:?}"
    );
}
#[test]
fn source_hide_npc_queues_the_player_local_nearby_action() {
    let mut player = PlayerState {
        name: "寻宝者".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(
        &mut host,
        &mut variables,
        "HideNpc",
        vec![argument(
            "string",
            "恩惠盒子",
            serde_json::json!("恩惠盒子"),
        )],
    );
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::HideNpc {
            map_id: "杭州城".into(),
            npc_name: "恩惠盒子".into(),
            player_name: "寻宝者".into(),
        }]
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn selected_server_hide_npc_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut names = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "HideNpc" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            names.push(
                instruction.arguments[0]
                    .string()
                    .expect("quoted HideNpc name")
                    .to_string(),
            );
        }
    }
    assert_eq!(names.len(), 33);
    assert_eq!(
        names
            .iter()
            .filter(|name| name.as_str() == "恩惠盒子")
            .count(),
        4
    );
    names.sort();
    names.dedup();
    assert_eq!(names.len(), 30);
}
#[test]
fn source_random_npc_pos_queues_the_player_local_nearby_action() {
    let mut player = PlayerState {
        name: "农夫".into(),
        map: "天目山".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(
        &mut host,
        &mut variables,
        "RandomNpcPos",
        vec![argument(
            "string",
            "天目山农田",
            serde_json::json!("天目山农田"),
        )],
    );
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::RandomizeNearNpc {
            map_id: "天目山".into(),
            npc_name: "天目山农田".into(),
            player_name: "农夫".into(),
        }]
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn selected_server_random_npc_pos_surface_preserves_reachability_and_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut actual = std::collections::BTreeSet::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.host_name != "RandomNpcPos" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            actual.insert((
                script.virtual_path.clone(),
                instruction.source_line,
                instruction.arguments[0]
                    .string()
                    .expect("quoted RandomNpcPos name")
                    .to_string(),
                instruction.source_vm_reachable,
            ));
        }
    }
    let expected = [
        (r"\Task\主线任务\万年草精奖励.txt", 10, "万年草精", true),
        (r"\Task\主线任务\太湖妖怪.txt", 12, "游客", true),
        (r"\Task\杭州城\山羊.txt", 4, "山羊", true),
        (
            r"\Task\活动\删除\圣诞\移动圣诞老人.txt",
            3,
            "圣诞老人",
            true,
        ),
        (r"\Task\活动\删除\庆典出怪.txt", 14, "周年庆典使者", true),
        (r"\Task\活动\青牛出怪脚本.txt", 26, "青牛", true),
        (r"\Task\活动\青牛出怪脚本.txt", 36, "青牛", true),
        (r"\Task\活动\青牛出怪脚本.txt", 46, "青牛", true),
        (r"\Task\活动\青牛出怪脚本.txt", 56, "青牛", true),
        (r"\Task\活动\青牛出怪脚本.txt", 66, "青牛", true),
        (r"\Task\物品\锄头.txt", 11, "天目山农田", true),
        (r"\Task\物品\锄头.txt", 22, "天台山农田", true),
        (r"\Task\物品\锄头.txt", 33, "天目山农田", true),
    ]
    .into_iter()
    .map(|(path, line, name, reachable)| (path.to_string(), line, name.to_string(), reachable))
    .collect();
    assert_eq!(actual, expected);
    assert_eq!(actual.len(), 13);
    assert_eq!(
        actual
            .iter()
            .filter(|(_, _, _, reachable)| *reachable)
            .count(),
        13
    );

    let truncated = ir
        .server_scripts
        .iter()
        .find(|script| script.virtual_path == r"\Task\主线任务\玲珑宝盒的奖励.txt")
        .expect("truncated source script");
    assert_eq!(truncated.source_vm_parse_status, "source-vm-truncated");
    assert_eq!(truncated.source_vm_first_invalid_line, Some(12));
}
#[test]
fn source_count_temp_var_updates_only_the_vm_local_integer() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    for (delta, expected) in [(3, 3), (-1, 2), (-9, 0)] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "CountTempVar",
            vec![
                argument("variable", "临时进度", serde_json::Value::Null),
                argument("integer", "", serde_json::json!(delta)),
            ],
        );
        assert_eq!(variables["临时进度"], expected);
    }

    assert!(host.player.task_vars.is_empty());
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert!(host.world_actions.is_empty());
}
#[test]
fn selected_server_count_temp_var_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut counts = HashMap::<String, usize>::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "CountTempVar" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 2);
            let name = instruction.arguments[0]
                .variable()
                .expect("CountTempVar temporary variable");
            assert_eq!(
                instruction.arguments[1].integer(),
                Some(1),
                "{}:{}",
                script.virtual_path,
                instruction.source_line
            );
            *counts.entry(name.to_string()).or_default() += 1;
        }
    }

    assert_eq!(
        counts,
        HashMap::from([
            ("怪物数量".into(), 3),
            ("妖王数目".into(), 4),
            ("天道进度".into(), 8),
            ("恶灵真元掉落".into(), 1),
            ("泰山死亡".into(), 1),
            ("滇池死亡".into(), 1),
            ("竹林沼泽死亡".into(), 1),
            ("森林覆盖率".into(), 2),
            ("端午放怪".into(), 6),
        ])
    );
}
#[test]
fn source_resource_percent_hosts_use_current_maxima_and_source_clamps() {
    let mut player = PlayerState {
        life: 20,
        life_max: 101,
        thew: 15,
        thew_max: 80,
        mana: 25,
        mana_max: 100,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let skills = crate::skills::SkillCatalogue::default();
    let mut host = PlayerTaskHost::with_skills(&mut player, &skills);

    for (name, percent) in [("AddLife", 50), ("AddThew", 100), ("AddMana", 100)] {
        invoke_player_host(
            &mut host,
            &mut variables,
            name,
            vec![argument("integer", "", serde_json::json!(percent))],
        );
    }
    assert_eq!(
        (host.player.life, host.player.thew, host.player.mana),
        (70, 80, 100)
    );

    invoke_player_host(
        &mut host,
        &mut variables,
        "AddLife",
        vec![argument("integer", "", serde_json::json!(-200))],
    );
    assert_eq!(host.player.life, 0);
    assert!(
        !host.player.dead,
        "resource depletion does not run death logic"
    );
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(!host.effects.attributes_changed);
    assert!(host.world_actions.is_empty());

    let mut full = PlayerState {
        life: 100,
        life_max: 100,
        ..PlayerState::default()
    };
    let mut no_op = PlayerTaskHost::with_skills(&mut full, &skills);
    invoke_player_host(
        &mut no_op,
        &mut variables,
        "AddLife",
        vec![argument("integer", "", serde_json::json!(100))],
    );
    assert!(!no_op.mutated);
    assert_eq!(no_op.effects, TaskMutationEffects::default());
}
#[test]
fn selected_server_resource_percent_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = ["AddLife", "AddThew", "AddMana"];
    let mut counts = HashMap::<String, usize>::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !selected.contains(&instruction.host_name.as_str())
            {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            assert_eq!(
                instruction.arguments[0].integer(),
                Some(100),
                "{}:{}",
                script.virtual_path,
                instruction.source_line
            );
            *counts.entry(instruction.host_name.clone()).or_default() += 1;
        }
    }

    assert_eq!(
        counts,
        HashMap::from([
            ("AddLife".into(), 2),
            ("AddThew".into(), 2),
            ("AddMana".into(), 2),
        ])
    );
}
#[test]
fn source_add_honor_clamps_announces_and_applies_the_selected_prison_profile() {
    // 3.0.8: negative AddHonor (善缘果) is blocked and never reduces honor_v2.
    let mut player = PlayerState {
        honor: 5,
        honor_v2: 30,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddHonor",
        vec![argument("integer", "-1", serde_json::json!(-1))],
    );
    assert_eq!(host.player.honor, 5);
    assert_eq!(host.player.honor_v2, 30);
    assert!(!host.mutated);
    assert!(host
        .effects
        .system_messages
        .iter()
        .any(|msg| msg.contains("每日任务")));

    // Positive AddHonor updates honor_v2 without wanted broadcasts (and without
    // automatic exile while AUTO_PRISON_ON_KILL is false).
    let mut killer = PlayerState {
        name: "测试红名".into(),
        honor: 2,
        honor_v2: 20,
        ..PlayerState::default()
    };
    let mut killer_host = PlayerTaskHost::new(&mut killer);
    invoke_player_host(
        &mut killer_host,
        &mut variables,
        "AddHonor",
        vec![argument("integer", "30", serde_json::json!(30))],
    );
    assert_eq!(killer_host.player.honor, 2);
    assert_eq!(killer_host.player.honor_v2, 50);
    assert!(killer_host.mutated && killer_host.effects.honor_changed);
    assert!(
        killer_host.world_actions.is_empty(),
        "3.0.8 removes wanted broadcasts"
    );
}
#[test]
fn goto_red_player_teleports_white_pursuer_and_blocks_red_or_locked_caller() {
    let mut maps = HashMap::new();
    let mut town = crate::world::MapInstance::new("杭州城".into());
    town.pk_mode = 0;
    let mut field = crate::world::MapInstance::new("太湖".into());
    field.pk_mode = 1;
    maps.insert(town.name.clone(), town);
    maps.insert(field.name.clone(), field);

    let mut red_target = online_player(
        "红名目标",
        xlqy3_shared::models::Gender::Male,
        "",
        "杭州城",
        4_200,
        3_600,
    );
    red_target.honor = 30;
    let white_target = online_player(
        "白名路人",
        xlqy3_shared::models::Gender::Female,
        "",
        "太湖",
        1_000,
        1_000,
    );
    let online = source_connections(2, vec![red_target, white_target]);

    let mut pursuer = PlayerState {
        name: "追击者".into(),
        map: "太湖".into(),
        x: 1_200,
        y: 1_200,
        ..PlayerState::default()
    };
    pursuer.task_strings.insert("Name".into(), "红名目标".into());
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut pursuer);
    host.maps = Some(&maps);
    host.online_players = Some(&online);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GotoRedPlayer",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );
    assert_eq!((host.player.map.as_str(), host.player.x, host.player.y), ("杭州城", 4_200, 3_600));
    assert!(host.effects.travel_changed);

    // White target is refused.
    let mut pursuer2 = PlayerState {
        name: "追击者二".into(),
        map: "太湖".into(),
        x: 1_200,
        y: 1_200,
        ..PlayerState::default()
    };
    pursuer2.task_strings.insert("Name".into(), "白名路人".into());
    let mut host2 = PlayerTaskHost::new(&mut pursuer2);
    host2.maps = Some(&maps);
    host2.online_players = Some(&online);
    invoke_player_host(
        &mut host2,
        &mut variables,
        "GotoRedPlayer",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );
    assert!(!host2.effects.travel_changed);
    assert!(host2
        .effects
        .system_messages
        .iter()
        .any(|msg| msg.contains("不是红名")));

    // Red caller is refused.
    let mut red_caller = PlayerState {
        name: "红名追击者".into(),
        honor_v2: 30,
        map: "太湖".into(),
        x: 1_200,
        y: 1_200,
        ..PlayerState::default()
    };
    red_caller.task_strings.insert("Name".into(), "红名目标".into());
    let mut host3 = PlayerTaskHost::new(&mut red_caller);
    host3.maps = Some(&maps);
    host3.online_players = Some(&online);
    invoke_player_host(
        &mut host3,
        &mut variables,
        "GotoRedPlayer",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );
    assert!(!host3.effects.travel_changed);
}
#[test]
fn selected_server_add_honor_surface_and_windows_order_are_exact() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let source = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows honor implementation");
    let function_start = source
        .find("void __fastcall TMainForm::AddSpcHonor")
        .expect("source AddSpcHonor function");
    let function_end = source[function_start..]
        .find("// 从身上随机掉落若干件物品")
        .map(|offset| function_start + offset)
        .expect("source AddSpcHonor function boundary");
    let body = &source[function_start..function_end];
    let ordered = [
        "Spc->m_Honor += Value;",
        "if (Spc->m_Honor < 0)",
        "Msg.New(NM_SPC_HONOR);",
        "SendMapMsg(&Msg, Spc->m_Map, Spc->m_X, Spc->m_Y);",
        "if (Spc->m_Honor > 20 && Value > 0)",
        "SendMsgToWorld(Buf);",
        "if (Spc->m_Honor >= m_PrisonPkValue && m_PrisonPkValue > 20 && Value > 0)",
        "SendSpcToPrison(Spc, Spc->m_Honor / 4);",
        "sprintf(Buf, \"『%s』因杀人过多被系统流放%d小时\"",
    ]
    .map(|needle| body.find(needle).expect("source honor mutation"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "honor mutation/publication order diverged from AddSpcHonor"
    );

    let prison_start = source
        .find("void __fastcall TMainForm::SendSpcToPrison")
        .expect("source SendSpcToPrison function");
    let prison_end = source[prison_start..]
        .find("void __fastcall TMainForm::PrisonRedPlayer")
        .map(|offset| prison_start + offset)
        .expect("source SendSpcToPrison boundary");
    let prison_body = &source[prison_start..prison_end];
    let prison_order = [
        "Spc->m_Flags[FLAG_PUNISH] = Hour * 3600;",
        "Spc->m_Flags[FLAG_BLOCK] = Hour * 3600;",
        "m_IniFile.GetString(\"流放\", \"地图\", \"\", Spc->m_ReturnMap);",
        "Spc->m_ReturnX = m_IniFile.GetInt(\"流放\", \"X\", 1600);",
        "Spc->m_ReturnY = m_IniFile.GetInt(\"流放\", \"Y\", 1200);",
        "if (Spc->m_State != NPC_DIE)",
        "SpcGotoReturnMap(Spc);",
    ]
    .map(|needle| prison_body.find(needle).expect("source prison mutation"));
    assert!(
        prison_order.windows(2).all(|pair| pair[0] < pair[1]),
        "source prison flag/return/travel order diverged"
    );

    let selected = std::fs::read_to_string(repository.join("Usr/GameServer/GameServer.inc"))
        .expect("selected GameServer.inc")
        .replace('\r', "");
    assert!(
        !selected.contains("自动流放数值="),
        "the selected deployment must retain AddSpcHonor's default threshold of 100"
    );
    assert!(selected.contains("[流放]\n地图=\\map\\海岛\\桃花岛.map\nX=12800\nY=10000"));

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let calls =
        ir.server_scripts
            .iter()
            .flat_map(|script| {
                script.instructions.iter().filter_map(|instruction| {
                    (instruction.source_vm_reachable && instruction.host_name == "AddHonor")
                        .then(|| {
                            (
                                script.virtual_path.clone(),
                                instruction.source_line,
                                instruction.arguments.len(),
                                source_scanned_integer_or(instruction, 0, i64::MIN),
                            )
                        })
                })
            })
            .collect::<Vec<_>>();
    assert_eq!(calls, [("\\Task\\物品\\善缘果.txt".into(), 9, 1, -1)]);
}
#[test]
fn source_recovery_reserve_hosts_retain_signed_addition_and_queries() {
    let mut player = PlayerState {
        recovery_reserves: [10, 20, 30, 40],
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddRecover",
        vec![
            argument("integer", "2", serde_json::json!(2)),
            argument("integer", "500000", serde_json::json!(500_000)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetRecover",
        vec![
            argument("variable", "reserve", serde_json::Value::Null),
            argument("integer", "2", serde_json::json!(2)),
        ],
    );
    assert_eq!(host.player.recovery_reserves, [10, 20, 500_030, 40]);
    assert_eq!(variables["reserve"], 500_030);
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(!host.effects.inventory_changed);

    let before = host.player.recovery_reserves;
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddRecover",
        vec![
            argument("integer", "9", serde_json::json!(9)),
            argument("integer", "7", serde_json::json!(7)),
        ],
    );
    assert_eq!(host.player.recovery_reserves, before);
}
#[test]
fn selected_server_recovery_pill_surface_and_windows_order_are_exact() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let source = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows recovery implementation");
    let function_start = source
        .find("void __fastcall TMainForm::AddSpcRecover")
        .expect("source AddSpcRecover function");
    let body = &source[function_start..];
    for (kind, command) in [(0, "生命"), (1, "体力"), (2, "法力"), (3, "怒气")] {
        let case = body
            .find(&format!("case {kind}:"))
            .expect("source recovery switch case");
        let addition = body[case..]
            .find(&format!("Spc->m_Recover[{kind}] += Value;"))
            .map(|offset| case + offset)
            .expect("source recovery addition");
        let publication = body[addition..]
            .find(&format!("SendSpcCommand(Spc, \"{command}\", Buf);"))
            .map(|offset| addition + offset)
            .expect("source recovery publication");
        assert!(case < addition && addition < publication);
    }

    let timer_start = source
        .find("void __fastcall TMainForm::SpcOnTimer")
        .expect("source one-second player timer");
    let timer = &source[timer_start..function_start];
    let ordered = [
        "// 藏珍阁道具恢复生命，体力，法力，怒气",
        "if (Spc->m_Recover[0] > 0 && Value > 0)",
        "AddSpcRecover(Spc, 0, -Value);",
        "if (Spc->m_Recover[1] > 0 && Value > 0)",
        "AddSpcRecover(Spc, 1, -Value);",
        "if (Spc->m_Recover[2] > 0 && Value > 0)",
        "AddSpcRecover(Spc, 2, -Value);",
        "if (Spc->m_Recover[3] > 0 && Value > 0)",
        "AddSpcRecover(Spc, 3, -Value);",
        "if (Life)",
        "AddSpcLife(Spc, Life);",
        "if (Thew)",
        "AddSpcThew(Spc, Thew);",
        "if (Mana)",
        "AddSpcMana(Spc, Mana);",
        "if (Dander)",
        "AddSpcDander(Spc, Dander);",
    ]
    .map(|needle| timer.find(needle).expect("source recovery timer step"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "recovery reserve order diverged from SpcOnTimer"
    );
    for (kind, name) in [(0, "生命"), (1, "体力"), (2, "法力"), (3, "怒气")] {
        assert!(source.contains(&format!(
            "Spc->m_Recover[{kind}] = Spc->m_TaskVar.GetInt(\"Flag\", \"{name}\", 0);"
        )));
        assert!(source.contains(&format!(
            "Spc->m_TaskVar.SetInteger(\"Flag\", \"{name}\", Spc->m_Recover[{kind}]);"
        )));
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let calls =
        ir.server_scripts
            .iter()
            .flat_map(|script| {
                script.instructions.iter().filter_map(|instruction| {
                    (instruction.source_vm_reachable && instruction.host_name == "AddRecover")
                        .then(|| {
                            (
                                script.virtual_path.clone(),
                                instruction.source_line,
                                source_scanned_integer_or(instruction, 0, i64::MIN),
                                source_scanned_integer_or(instruction, 1, i64::MIN),
                            )
                        })
                })
            })
            .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            ("\\Task\\物品\\补体丹.txt".into(), 3, 1, 500_000),
            ("\\Task\\物品\\补法丹.txt".into(), 3, 2, 500_000),
            ("\\Task\\物品\\补血丹.txt".into(), 3, 0, 500_000),
        ]
    );
}
#[test]
fn source_script_revive_changes_only_a_dead_player_and_ignores_arena_count() {
    let mut player = PlayerState {
        life: 19,
        life_max: 250,
        dead: true,
        relive_count: 3,
        move_running: true,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let skills = crate::skills::SkillCatalogue::default();
    let mut host = PlayerTaskHost::with_skills(&mut player, &skills);
    invoke_player_host(&mut host, &mut variables, "ReliveSpc", Vec::new());
    assert!(!host.player.dead);
    assert_eq!(host.player.life, 250);
    assert_eq!(host.player.relive_count, 3);
    assert!(!host.player.move_running);
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(!host.effects.inventory_changed);

    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host(&mut host, &mut variables, "ReliveSpc", Vec::new());
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}
#[test]
fn selected_server_script_revive_surface_and_windows_order_are_exact() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let game_func = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameFunc.cpp"),
    )
    .expect("selected Windows task-host implementation");
    let start = game_func
        .find("void GmFuncReliveSpc()")
        .expect("source ReliveSpc function");
    let end = game_func[start..]
        .find("// 复活宠物")
        .map(|offset| start + offset)
        .expect("source ReliveSpc function boundary");
    let body = &game_func[start..end];
    let ordered = [
        "if (GmSpc->m_State == NPC_DIE)",
        "GmSpc->m_State = NPC_STAND;",
        "MainForm->SendSpcCommand(GmSpc, \"复活\", \"\");",
        "MainForm->AddSpcLife(GmSpc, GmSpc->m_LifeMax);",
    ]
    .map(|needle| body.find(needle).expect("source ReliveSpc step"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "scripted revival order diverged from GmFuncReliveSpc"
    );

    let pill =
        std::fs::read_to_string(repository.join("Usr/GameServer/Task/特殊道具/还魂丹.txt"))
            .expect("selected revival-pill script");
    let pill_order = [
        "GetItem(\"还魂丹\",1,$tmp)",
        "TakeItem(\"还魂丹\",1)",
        "ReliveSpc();",
    ]
    .map(|needle| pill.find(needle).expect("source revival-pill step"));
    assert!(pill_order.windows(2).all(|pair| pair[0] < pair[1]));

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let calls =
        ir.server_scripts
            .iter()
            .flat_map(|script| {
                script.instructions.iter().filter_map(|instruction| {
                    (instruction.source_vm_reachable && instruction.host_name == "ReliveSpc")
                        .then(|| {
                            (
                                script.virtual_path.clone(),
                                instruction.source_line,
                                instruction.arguments.len(),
                            )
                        })
                })
            })
            .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [
            ("\\Task\\活动\\复活判断.txt".into(), 13, 0),
            ("\\Task\\特殊道具\\还魂丹.txt".into(), 8, 0),
        ]
    );
}
#[test]
fn source_item_service_and_enhancement_hosts_emit_exact_mutation_effects() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let mut player = PlayerState {
        name: "脚本物品测试者".into(),
        gold: 1_000,
        numen: 100,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.items = Some(&items);
    host.crafting = Some(&crafting);

    invoke_player_host(
        &mut host,
        &mut variables,
        "CheckItem",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert!(!host.mutated, "nothing is ever unidentified");

    let mut broken = items.new_slot("金鳞刀", 1).expect("repair item");
    broken.wear = 0;
    host.player.inventory.equip[7] = Some(broken);
    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host(&mut host, &mut variables, "RepairItem", Vec::new());
    let repaired = host.player.inventory.equip[7].as_ref().unwrap();
    assert_eq!(repaired.wear, repaired.wear_max);
    assert_eq!(host.player.gold, 960);
    assert!(host.mutated);
    assert!(host.effects.inventory_changed);
    assert!(host.effects.gold_changed);
    assert!(host.effects.attributes_changed);

    let mut equipment = items.new_slot("暗龙冠", 1).expect("enhancement equipment");
    equipment.item_class = 1;
    host.player.inventory.craft[0] = Some(equipment);
    host.player.inventory.bag[1] =
        Some(items.new_slot("强化宝石", 1).expect("enhancement gem"));
    host.player.inventory.bag[2] = Some(
        items
            .new_slot("强化幸运符", 1)
            .expect("enhancement luck charm"),
    );
    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    host.world_actions.clear();
    invoke_player_host(&mut host, &mut variables, "EnhanceItem", Vec::new());
    assert_eq!(host.player.inventory.craft[0].as_ref().unwrap().enchant, 1);
    assert_eq!((host.player.gold, host.player.numen), (900, 98));
    assert!(host.mutated);
    assert!(host.effects.inventory_changed);
    assert!(host.effects.gold_changed);
    assert!(host.effects.state_changed);
    assert_eq!(host.effects.system_messages, ["恭喜你，强化成功！"]);
    // 日志: the 强化 result with the star change and the gold it cost.
    assert_eq!(
        host.player
            .event_log
            .entries()
            .last()
            .map(|entry| entry.text()),
        Some("强化暗龙冠成功：0星→1星，花费60金钱".to_string())
    );
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::AuditLog {
            category: "装备强化".into(),
            actor: "脚本物品测试者".into(),
            text: "强化成功，物品=暗龙冠,次数=1".into(),
        }]
    );
}
#[test]
fn selected_source_equipment_enhancement_script_executes_through_world_runtime() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let script = ir
        .script("task/活动/装备强化.txt")
        .expect("selected source enhancement script");
    let mut player = PlayerState {
        name: "源脚本强化测试者".into(),
        gold: 1_000,
        numen: 100,
        ..PlayerState::default()
    };
    let mut equipment = items.new_slot("暗龙冠", 1).expect("source equipment");
    equipment.item_class = 1;
    player.inventory.craft[0] = Some(equipment);
    player.inventory.bag[0] = Some(items.new_slot("强化宝石", 1).expect("source gem"));
    player.inventory.bag[1] = Some(items.new_slot("强化幸运符", 1).expect("source luck charm"));
    let mut dialogue = TaskDialogueSession::new(script, "source/enhancement".into(), &player)
        .expect("source enhancement session");

    let advance = dialogue
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("execute selected source enhancement script");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!((player.gold, player.numen), (940, 98));
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
    assert!(player.inventory.bag[0].is_none());
    assert!(player.inventory.bag[1].is_none());
    assert_eq!(player.effects.item_use_cooldown, 0);
    assert_eq!(advance.effects.system_messages, ["恭喜你，强化成功！"]);
    assert_eq!(
        advance.effects.craft_results,
        [TaskCraftResultEffect {
            ok: true,
            operation: "装备强化".into(),
            output: "暗龙冠".into(),
            consumed: vec!["强化宝石×1".into(), "强化幸运符×1".into()],
            reason: "enhanced".into(),
            gold: 940,
            numen: 98,
        }]
    );
    assert_eq!(
        advance.world_actions,
        [TaskWorldAction::AuditLog {
            category: "装备强化".into(),
            actor: "源脚本强化测试者".into(),
            text: "强化成功，物品=暗龙冠,次数=1".into(),
        }]
    );
}
#[test]
fn selected_source_enhancement_script_enhances_a_pet_at_its_faith_adjusted_level() {
    // Arrange: 雪刃虎 (catalogue level 0, kind 8 passes `GetCombItemKind`
    // <= 8) at pet level 80 and faith 220, so `m_Level` is 10.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let script = ir
        .script("task/活动/装备强化.txt")
        .expect("selected source enhancement script");
    let mut player = PlayerState {
        name: "源脚本宠物强化者".into(),
        gold: 10_000,
        numen: 1_000,
        ..PlayerState::default()
    };
    let mut pet = items.new_slot("雪刃虎", 1).expect("source pet");
    pet.item_class = 4;
    pet.pet_level = 80;
    pet.pet_faith = 220;
    player.inventory.craft[0] = Some(pet);
    player.inventory.bag[0] = Some(items.new_slot("强化宝石", 1).expect("source gem"));
    player.inventory.bag[1] = Some(items.new_slot("强化幸运符", 1).expect("source luck charm"));
    let mut dialogue = TaskDialogueSession::new(script, "source/enhancement".into(), &player)
        .expect("source enhancement session");

    // Act: star 0 succeeds at 90% + 10% (luck charm).
    let advance = dialogue
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("execute selected source enhancement script");

    // Assert: 30 × 10 × 4 gold and 1 × 10 × 4 numen.
    assert!(advance.complete);
    assert_eq!(advance.effects.system_messages, ["恭喜你，强化成功！"]);
    assert_eq!((player.gold, player.numen), (8_800, 960));
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().enchant, 1);
    assert!(player.inventory.bag[0].is_none());
}
#[test]
fn a_taming_scroll_from_the_shop_raises_a_caught_pet_to_full_faith() {
    // Arrange: a caught pet starts at faith 50.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let crafting =
        crate::crafting::CraftingCatalogue::load(&data, &items).expect("source crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let price = crate::v3_config::current()
        .utility_shop_item("驯兽卷轴")
        .expect("藏珍阁 sells the scroll")
        .price;
    let script = ir.script("task/物品/驯兽卷轴.txt").expect("scroll script");
    let mut player = PlayerState { name: "驯兽者".into(), ..PlayerState::default() };
    let pet = items.new_slot("老虎", 1).expect("wild pet");
    assert_eq!(pet.pet_faith, 50);
    player.inventory.craft[0] = Some(pet);
    let mut dialogue = TaskDialogueSession::new(script, "source/taming".into(), &player)
        .expect("scroll session");

    // Act
    let advance = dialogue
        .start_with_world_runtime(
            &mut player,
            &objectives,
            &items,
            &crafting,
            &skills,
            &ir,
            &HashMap::new(),
            &portals,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut crate::death_scripts::SourceDeathScriptCatalogue::default(),
        )
        .expect("run the scroll");

    // Assert: cheaper than 170 五行驯化符.
    assert!(advance.complete);
    assert_eq!(player.inventory.craft[0].as_ref().unwrap().pet_faith, 220);
    assert!(price < 170 * 25_000);
}
#[test]
fn selected_item_service_and_enhancement_script_surface_is_exact() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let game_func = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameFunc.cpp"),
    )
    .expect("selected Windows task-host implementation");
    for snippet in [
        "GmScript->RegFunc(\"RepairItem\", GmFuncRepairItem);",
        "GmScript->RegFunc(\"CheckItem\", GmFuncCheckItem);",
        "GmScript->RegFunc(\"EnhanceItem\", GmFuncEnhanceItem);",
        "if (Value)\n\t\tMainForm->RepairSpcItem(GmSpc);\n\telse\n\t\tMainForm->RepairAllItem(GmSpc);",
        "if (Value)\n\t\tMainForm->CheckSpcItem(GmSpc);\n\telse\n\t\tMainForm->CheckUpAllItem(GmSpc);",
        "KsItem* Item = (KsItem*)GmSpc->m_CombItem.GetHead();\n\tif (Item)\n\t\tMainForm->EnhanceSpcItem(GmSpc, Item);",
    ] {
        assert!(
            game_func.contains(snippet),
            "selected host source lost {snippet}"
        );
    }

    let ir =
        TaskIrCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("task IR");
    let selected = ["CheckItem", "RepairItem", "EnhanceItem"];
    let mut calls = HashMap::<String, (String, u32, usize, i64)>::new();
    let mut retained_scrolls = Vec::new();
    for script in &ir.server_scripts {
        let selected_call = script.instructions.iter().find(|instruction| {
            instruction.source_vm_reachable
                && selected.contains(&instruction.host_name.as_str())
        });
        let Some(instruction) = selected_call else {
            continue;
        };
        calls.insert(
            script.virtual_path.clone(),
            (
                instruction.host_name.clone(),
                instruction.source_line,
                instruction.arguments.len(),
                source_scanned_integer_or(instruction, 0, 0),
            ),
        );
        if script.instructions.iter().any(|candidate| {
            candidate.source_vm_reachable
                && candidate.host_name == "UseItem"
                && source_scanned_integer_or(candidate, 0, 1) == 0
        }) {
            retained_scrolls.push(script.virtual_path.clone());
        }
    }

    assert_eq!(
        calls,
        HashMap::from([
            (
                "\\Task\\活动\\装备强化.txt".into(),
                ("EnhanceItem".into(), 28, 0, 0),
            ),
            (
                "\\Task\\物品\\五行修理符.txt".into(),
                ("RepairItem".into(), 2, 1, 1),
            ),
            (
                "\\Task\\物品\\五行鉴定符.txt".into(),
                ("CheckItem".into(), 2, 1, 1),
            ),
            (
                "\\Task\\物品\\免费修理符.txt".into(),
                ("RepairItem".into(), 2, 1, 1),
            ),
            (
                "\\Task\\物品\\免费鉴定符.txt".into(),
                ("CheckItem".into(), 2, 1, 1),
            ),
            (
                "\\Task\\物品\\修理卷轴.txt".into(),
                ("RepairItem".into(), 2, 0, 0),
            ),
            (
                "\\Task\\物品\\修理符.txt".into(),
                ("RepairItem".into(), 2, 0, 0),
            ),
            (
                "\\Task\\物品\\鉴定卷轴.txt".into(),
                ("CheckItem".into(), 2, 0, 0),
            ),
            (
                "\\Task\\物品\\鉴定符.txt".into(),
                ("CheckItem".into(), 2, 0, 0),
            ),
        ])
    );
    retained_scrolls.sort();
    assert_eq!(
        retained_scrolls,
        ["\\Task\\物品\\修理卷轴.txt", "\\Task\\物品\\鉴定卷轴.txt"]
    );
}
