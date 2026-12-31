#![cfg(test)]

use super::*;
use chrono::TimeZone;
use std::collections::HashSet;

fn selected_windows_sources_available() -> bool {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../originalxlqy2")
        .is_dir()
}

#[derive(Default)]
struct FixtureHost {
    level: i64,
    calls: Vec<String>,
}

/// Test adapter for hosts exercised with the historical two-map view of a
/// script variable list: text-only cells appear in the string map and the
/// `atoi` projection of every cell in the integer map.
trait InvokeMaps {
    fn invoke_maps(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut HashMap<String, i64>,
        string_variables: &mut HashMap<String, String>,
    ) -> Result<HostControl>;
}

impl<T: TaskIrHost> InvokeMaps for T {
    fn invoke_maps(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut HashMap<String, i64>,
        string_variables: &mut HashMap<String, String>,
    ) -> Result<HostControl> {
        let mut list = SourceVarList::from_texts(string_variables.clone());
        for (name, value) in variables.iter() {
            if list.get(name) != Some(value) {
                list.insert(name.clone(), *value);
            }
        }
        let result = self.invoke(instruction, &mut list);
        let mut texts = HashMap::new();
        for (name, text) in list.texts() {
            if string_variables.contains_key(name)
                || list.get(name).map(i64::to_string).as_ref() != Some(text)
            {
                texts.insert(name.clone(), text.clone());
            }
        }
        *variables = list.integers().clone();
        *string_variables = texts;
        result
    }
}

impl TaskIrHost for FixtureHost {
    fn invoke(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<HostControl> {
        self.calls.push(instruction.host_name.clone());
        if instruction.host_name == "GetLevel" {
            let target = instruction
                .arguments
                .first()
                .and_then(IrArgument::variable)
                .ok_or_else(|| anyhow!("GetLevel fixture needs a variable"))?;
            variables.insert(target.to_string(), self.level);
        }
        Ok(HostControl::Continue)
    }
}

fn operand(kind: &str, name: &str, value: i64) -> IrOperand {
    IrOperand {
        kind: kind.into(),
        name: name.into(),
        value,
        raw: String::new(),
    }
}

pub(super) fn online_player(
    name: &str,
    gender: xlqy3_shared::models::Gender,
    partner: &str,
    map: &str,
    x: u16,
    y: u16,
) -> crate::world::SourceOnlinePlayerSnapshot {
    crate::world::SourceOnlinePlayerSnapshot {
        name: name.into(),
        gender,
        partner: partner.into(),
        master: String::new(),
        prentice: String::new(),
        map: map.into(),
        x,
        y,
        level: 1,
        dead: false,
        favor: 0,
        asc_class: xlqy3_shared::models::AscClass::Mortal,
        fame: 0,
        honor: 0,
        on_sale: false,
        punished: false,
        teammate_query: crate::world::SourceTeammateQuerySnapshot::default(),
    }
}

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

pub(super) fn source_connections(
    connection_count: usize,
    players: Vec<crate::world::SourceOnlinePlayerSnapshot>,
) -> crate::world::SourceConnectionSnapshot {
    let mut map_players =
        HashMap::<String, Vec<crate::world::SourceOnlinePlayerSnapshot>>::new();
    for player in &players {
        map_players
            .entry(player.map.clone())
            .or_default()
            .push(player.clone());
    }
    crate::world::SourceConnectionSnapshot {
        connection_count,
        player_list: crate::world::SourcePlayerListSnapshot {
            players: players.clone(),
        },
        players,
        map_players,
        parties: Vec::new(),
        guilds: HashMap::new(),
        quest_ring: Default::default(),
        client_players: None,
        client_friends: None,
    }
}

fn assert_actor_effect(action: &TaskWorldAction, expected_skill_id: &str) {
    let TaskWorldAction::ActorEffect(effect) = action else {
        panic!("expected actor effect, got {action:#?}");
    };
    assert_eq!(effect.skill_id, expected_skill_id);
}

fn assert_firework_effect(action: &TaskWorldAction, maximum: i64) {
    let TaskWorldAction::ActorEffect(effect) = action else {
        panic!("expected firework actor effect, got {action:#?}");
    };
    let selected = effect
        .skill_id
        .strip_prefix("效果/烟花/")
        .expect("source firework skill prefix")
        .parse::<i64>()
        .expect("source firework number");
    assert!((1..=maximum).contains(&selected));
}

fn row(op: &str, line: u32) -> IrInstruction {
    IrInstruction {
        op: op.into(),
        source_line: line,
        raw: op.into(),
        source_vm_reachable: true,
        id: String::new(),
        name: String::new(),
        target: IrOperand::default(),
        value: IrOperand::default(),
        left: IrOperand::default(),
        right: IrOperand::default(),
        operator: IrOperator::default(),
        host_name: String::new(),
        arguments: Vec::new(),
        portrait: String::new(),
        speaker: String::new(),
        text: String::new(),
        choices: Vec::new(),
        target_runtime: String::new(),
        normalized_target: String::new(),
        resolution: String::new(),
        resolved_sources: Vec::new(),
        token: String::new(),
        reason: String::new(),
        jump_target: None,
    }
}

fn fixture_script(instructions: Vec<IrInstruction>) -> IrScript {
    IrScript {
        id: "talk/test.txt".into(),
        runtime: "client".into(),
        virtual_path: "\\Talk\\test.txt".into(),
        source: IrSource::default(),
        entry_procedure: "Main".into(),
        source_vm_parse_status: "source-vm-parseable".into(),
        source_vm_first_invalid_line: None,
        operation_counts: HashMap::new(),
        procedure_indices: HashMap::from([("Main".into(), 0)]),
        label_indices: HashMap::new(),
        instructions,
        solo_team_gate_blocked: false,
    }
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

fn argument(kind: &str, name: &str, value: serde_json::Value) -> IrArgument {
    IrArgument {
        kind: kind.into(),
        name: name.into(),
        raw: name.into(),
        value: value.into(),
    }
}

pub(super) fn task_test_npc(
    name: &str,
    x: u16,
    y: u16,
    state: xlqy3_shared::models::EntityState,
) -> xlqy3_shared::models::NpcInstance {
    use xlqy3_shared::models::{
        EntityInteraction, EntityKind, NpcInstance, NpcSpawnProvenance, NpcTargetKind,
        NpcTemplate,
    };
    NpcInstance {
        id: format!("entity/test/{name}/{x}/{y}"),
        spawn_id: format!("spawn/test/{name}/{x}/{y}"),
        entity_kind: EntityKind::FriendlyNpc,
        chr_file: String::new(),
        direction: 0,
        state,
        interaction: EntityInteraction::Talk,
        source_action: 0,
        anchor_x: x,
        anchor_y: y,
        has_anchor: true,
        home_x: x,
        home_y: y,
        provenance: NpcSpawnProvenance::default(),
        template: std::sync::Arc::new(NpcTemplate {
            name: name.into(),
            life_max: 100,
            ..NpcTemplate::default()
        }),
        element: xlqy3_shared::wu_xing::WuXing::None,
        hp: if state == xlqy3_shared::models::EntityState::Dead {
            0
        } else {
            100
        },
        x,
        y,
        relive_timer: u32::from(state == xlqy3_shared::models::EntityState::Dead),
        temporary_lifetime_secs: 0,
        ai_timer: 0,
        death_effect_cleanup_pending: false,
        effects: Default::default(),
        target_player: String::new(),
        owner_name: String::new(),
        target_kind: NpcTargetKind::Player,
        owned_target_id: String::new(),
        active_ai: false,
        contributions: Vec::new(),
    }
}

fn invoke_player_host(
    host: &mut PlayerTaskHost<'_>,
    variables: &mut HashMap<String, i64>,
    name: &str,
    arguments: Vec<IrArgument>,
) {
    let mut instruction = row("host_call", 9);
    instruction.host_name = name.into();
    instruction.arguments = arguments;
    host.invoke_maps(&instruction, variables, &mut HashMap::new())
        .unwrap();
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

fn invoke_player_host_with_strings(
    host: &mut PlayerTaskHost<'_>,
    variables: &mut HashMap<String, i64>,
    string_variables: &mut HashMap<String, String>,
    name: &str,
    arguments: Vec<IrArgument>,
) {
    let mut instruction = row("host_call", 9);
    instruction.host_name = name.into();
    instruction.arguments = arguments;
    host.invoke_maps(&instruction, variables, string_variables)
        .unwrap();
}

fn source_guild(
    name: &str,
    master: &str,
    members: &[(&str, &str)],
) -> crate::guild::SourceGuildSnapshot {
    crate::guild::SourceGuildSnapshot {
        name: name.into(),
        master: master.into(),
        member_places: members
            .iter()
            .map(|(member, place)| ((*member).into(), (*place).into()))
            .collect(),
        members: members.iter().map(|(member, _)| (*member).into()).collect(),
    }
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
        TaskWorldAction::WorldMessage { text } if text == "青云会赢得战魔挑战"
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
        invoke_player_host(&mut host, &mut variables, "AddNumen", reward());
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
    // Audits raw source-archive counts (including comments and unreachable lines).
    let catalogue = TaskIrCatalogue::load_from_json(&data).expect("load production task IR");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("task objectives");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    assert_eq!(catalogue.summary.client_script_count, 948);
    assert_eq!(catalogue.summary.server_script_count, 2_640);
    assert_eq!(catalogue.summary.instruction_count, 177_616);
    assert_eq!(catalogue.summary.choice_option_count, 4_322);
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

fn continue_source_lines(
    session: &mut TaskDialogueSession,
    mut advance: DialogueAdvance,
    player: &mut PlayerState,
    objectives: &crate::task_objectives::TaskObjectiveCatalogue,
    items: &crate::items::ItemCatalogue,
    skills: &crate::skills::SkillCatalogue,
    ir: &TaskIrCatalogue,
) -> Result<DialogueAdvance> {
    loop {
        match advance.message.clone() {
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind: DialogueNodeKind::Line,
                ..
            }) => {
                advance = session.respond_with_runtime(
                    &interaction_id,
                    &node_id,
                    DialogueResponseKind::Continue,
                    "",
                    player,
                    objectives,
                    items,
                    skills,
                    ir,
                )?;
            }
            Some(S2cMsg::DialogueNode {
                kind: DialogueNodeKind::End,
                ..
            }) => return Ok(advance),
            other => bail!("unexpected dialogue while draining source task: {other:?}"),
        }
    }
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
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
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
            r#"AddItemDate("2008-05-20 00:00:00", 3)"#.to_string(),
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
            TaskWorldAction::WorldMessage {
                text: "恭喜『青岚』完成任务".into(),
            },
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
            TaskWorldAction::WorldMessage {
                text: "恭喜『玄川』和『青岚』成为情侣".into(),
            },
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
            TaskWorldAction::WorldMessage {
                text: "『玄川』和『青岚』解除了情侣关系".into(),
            },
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
        [TaskWorldAction::WorldMessage {
            text: "『玄川』和『青岚』解除了情侣关系".into(),
        }],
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

#[test]
fn marriage_lifecycle_preserves_source_gates_mutations_audits_and_wedding_message() {
    use xlqy3_shared::models::Gender;

    let mut teammate = online_player("青岚", Gender::Female, "玄川", "杭州城", 900, 700);
    teammate.dead = true;
    let mut online = source_connections(2, vec![teammate.clone()]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/make-marriage".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        favor: 30_000,
        ..PlayerState::default()
    };
    let mut make = PlayerTaskHost::new(&mut actor);
    make.online_players = Some(&online);
    invoke_player_host(&mut make, &mut HashMap::new(), "MakeMarry", vec![]);

    assert!(make.player.married);
    assert_eq!(make.player.partner, "青岚");
    assert_eq!(make.player.favor, 30_000);
    assert!(make.mutated);
    assert!(make.effects.state_changed);
    assert_eq!(
        make.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/make-marriage".into(),
                mutation: TaskTeammateMutation::MakeMarry,
            }),
            TaskWorldAction::WorldMessage {
                text: "恭喜『玄川』和『青岚』结婚了，祝福他们携手仙侣，共谱奇缘。".into(),
            },
            TaskWorldAction::RemoteTeammateAudits {
                target_name: "青岚".into(),
                audits: vec![
                    TaskAuditIntent {
                        category: "社会关系".into(),
                        actor: "玄川".into(),
                        text: "『玄川』和『青岚』结婚".into(),
                    },
                    TaskAuditIntent {
                        category: "社会关系".into(),
                        actor: "青岚".into(),
                        text: "『玄川』和『青岚』结婚".into(),
                    },
                ],
            },
        ]
    );

    let mut no_team_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let no_team_online = source_connections(2, vec![teammate.clone()]);
    let no_team_before = serde_json::to_value(&no_team_actor).unwrap();
    let mut no_team = PlayerTaskHost::new(&mut no_team_actor);
    no_team.online_players = Some(&no_team_online);
    invoke_player_host(&mut no_team, &mut HashMap::new(), "MakeMarry", vec![]);
    assert_eq!(no_team.effects.system_messages, ["你还没有组队"]);
    assert_eq!(
        serde_json::to_value(&*no_team.player).unwrap(),
        no_team_before
    );

    let mut same_gender_online = online.clone();
    same_gender_online.player_list.players[0].gender = Gender::Male;
    let mut same_gender_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        married: true,
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let mut same_gender = PlayerTaskHost::new(&mut same_gender_actor);
    same_gender.online_players = Some(&same_gender_online);
    invoke_player_host(&mut same_gender, &mut HashMap::new(), "MakeMarry", vec![]);
    assert_eq!(same_gender.effects.system_messages, ["性别相同不能结婚"]);

    let mut already_married_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        married: true,
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let mut already_married = PlayerTaskHost::new(&mut already_married_actor);
    already_married.online_players = Some(&online);
    invoke_player_host(
        &mut already_married,
        &mut HashMap::new(),
        "MakeMarry",
        vec![],
    );
    assert_eq!(already_married.effects.system_messages, ["你已经结过婚了"]);

    let mut actor_mismatch = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "别人".into(),
        ..PlayerState::default()
    };
    let mut actor_mismatch_host = PlayerTaskHost::new(&mut actor_mismatch);
    actor_mismatch_host.online_players = Some(&online);
    invoke_player_host(
        &mut actor_mismatch_host,
        &mut HashMap::new(),
        "MakeMarry",
        vec![],
    );
    assert_eq!(
        actor_mismatch_host.effects.system_messages,
        ["不是情侣不能结婚"]
    );

    let mut target_mismatch_online = online.clone();
    target_mismatch_online.player_list.players[0].partner = "别人".into();
    let mut target_mismatch = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        ..PlayerState::default()
    };
    let mut target_mismatch_host = PlayerTaskHost::new(&mut target_mismatch);
    target_mismatch_host.online_players = Some(&target_mismatch_online);
    invoke_player_host(
        &mut target_mismatch_host,
        &mut HashMap::new(),
        "MakeMarry",
        vec![],
    );
    assert_eq!(
        target_mismatch_host.effects.system_messages,
        ["不是情侣不能结婚"]
    );

    let mut cross_map_target =
        online_player("青岚", Gender::Female, "玄川", "江陵城", 900, 700);
    cross_map_target.dead = true;
    let free_online = source_connections(2, vec![cross_map_target]);
    let mut freeing_actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        married: true,
        partner: "青岚".into(),
        favor: 77,
        ..PlayerState::default()
    };
    let mut free = PlayerTaskHost::new(&mut freeing_actor);
    free.online_players = Some(&free_online);
    invoke_player_host(&mut free, &mut HashMap::new(), "FreeMarry", vec![]);
    assert!(!free.player.married);
    assert!(free.player.partner.is_empty());
    assert_eq!(free.player.favor, 0);
    assert_eq!(
        free.world_actions,
        [
            TaskWorldAction::WorldMessage {
                text: "『玄川』和『青岚』离婚了".into(),
            },
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: String::new(),
                mutation: TaskTeammateMutation::FreeMarry,
            }),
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
        ]
    );

    let mut offline_actor = PlayerState {
        name: "玄川".into(),
        married: true,
        partner: "青岚".into(),
        favor: 19,
        ..PlayerState::default()
    };
    let offline_connections = source_connections(1, vec![]);
    let mut offline = PlayerTaskHost::new(&mut offline_actor);
    offline.online_players = Some(&offline_connections);
    invoke_player_host(&mut offline, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(
        offline.world_actions,
        [
            TaskWorldAction::WorldMessage {
                text: "『玄川』和『青岚』离婚了".into(),
            },
            TaskWorldAction::AuditLog {
                category: "社会关系".into(),
                actor: "玄川".into(),
                text: "『玄川』和『青岚』单方离婚".into(),
            },
        ]
    );

    let stale_connections = source_connections(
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
        married: true,
        partner: "青岚".into(),
        favor: 25,
        ..PlayerState::default()
    };
    let mut stale = PlayerTaskHost::new(&mut stale_actor);
    stale.online_players = Some(&stale_connections);
    invoke_player_host(&mut stale, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(
        stale.world_actions,
        [TaskWorldAction::WorldMessage {
            text: "『玄川』和『青岚』离婚了".into(),
        }]
    );

    let mut unmarried_actor = PlayerState::default();
    let mut unmarried = PlayerTaskHost::new(&mut unmarried_actor);
    invoke_player_host(&mut unmarried, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(unmarried.effects.system_messages, ["你还没有结婚"]);

    let mut no_spouse_actor = PlayerState {
        married: true,
        ..PlayerState::default()
    };
    let mut no_spouse = PlayerTaskHost::new(&mut no_spouse_actor);
    invoke_player_host(&mut no_spouse, &mut HashMap::new(), "FreeMarry", vec![]);
    assert_eq!(no_spouse.effects.system_messages, ["你还没有配偶"]);

    let mut wedding_actor = PlayerState {
        name: "玄川".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut wedding = PlayerTaskHost::new(&mut wedding_actor);
    wedding.online_players = Some(&online);
    invoke_player_host(
        &mut wedding,
        &mut HashMap::new(),
        "WeddingMsg",
        vec![argument(
            "string",
            "\"桃花岛\"",
            serde_json::json!("桃花岛"),
        )],
    );
    assert_eq!(
        wedding.world_actions,
        [TaskWorldAction::WorldMessage {
            text: "玄川和青岚准备在桃花岛举行婚礼，特发请柬，欢迎大家前来参加。".into(),
        }]
    );

    let mut missing_wedding_actor = wedding.player.clone();
    let mut missing_wedding = PlayerTaskHost::new(&mut missing_wedding_actor);
    missing_wedding.online_players = Some(&no_team_online);
    invoke_player_host(
        &mut missing_wedding,
        &mut HashMap::new(),
        "WeddingMsg",
        vec![argument(
            "string",
            "\"情缘岛\"",
            serde_json::json!("情缘岛"),
        )],
    );
    assert!(missing_wedding.world_actions.is_empty());

    for host_name in ["MakeMarry", "FreeMarry", "WeddingMsg"] {
        let mut client_actor = PlayerState::default();
        let mut client = PlayerTaskHost::new(&mut client_actor);
        client.persist_current_time = false;
        let mut instruction = row("host_call", 1);
        instruction.host_name = host_name.into();
        if host_name == "WeddingMsg" {
            instruction.arguments = vec![argument(
                "string",
                "\"桃花岛\"",
                serde_json::json!("桃花岛"),
            )];
        }
        assert!(client
            .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
            .expect_err("server-only marriage host")
            .to_string()
            .contains("registered only by the selected server VM"));
    }
}

#[test]
fn master_lifecycle_preserves_source_gate_order_levels_and_one_sided_breaks() {
    use xlqy3_shared::models::Gender;

    let mut apprentice = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    apprentice.level = 18;
    apprentice.dead = true;
    let mut online = source_connections(2, vec![apprentice.clone()]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/master-create".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        dead: true,
        ..PlayerState::default()
    };
    let mut become_host = PlayerTaskHost::new(&mut actor);
    become_host.online_players = Some(&online);
    invoke_player_host(
        &mut become_host,
        &mut HashMap::new(),
        "BecomeMaster",
        vec![],
    );
    assert_eq!(become_host.player.prentice, "青岚");
    assert!(become_host.player.master.is_empty());
    assert!(become_host.mutated);
    assert!(become_host.effects.state_changed);
    assert_eq!(
        become_host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/master-create".into(),
                mutation: TaskTeammateMutation::BecomeMaster,
            }),
            TaskWorldAction::WorldMessage {
                text: "恭喜『青岚』拜『玄川』为师".into(),
            },
        ],
        "death and party leadership are not source gates"
    );

    let mut no_team_actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let no_team_before = serde_json::to_value(&no_team_actor).unwrap();
    let no_team_online = source_connections(2, vec![apprentice.clone()]);
    let mut no_team = PlayerTaskHost::new(&mut no_team_actor);
    no_team.online_players = Some(&no_team_online);
    invoke_player_host(&mut no_team, &mut HashMap::new(), "BecomeMaster", vec![]);
    assert_eq!(no_team.effects.system_messages, ["没有组队不能结为师徒"]);
    assert_eq!(
        serde_json::to_value(&*no_team.player).unwrap(),
        no_team_before
    );

    struct RejectedBecome {
        actor_level: u8,
        actor_master: &'static str,
        actor_prentice: &'static str,
        target_level: u8,
        target_master: &'static str,
        target_prentice: &'static str,
        message: &'static str,
    }
    for case in [
        RejectedBecome {
            actor_level: 29,
            actor_master: "旧师傅",
            actor_prentice: "旧徒弟",
            target_level: 30,
            target_master: "别人",
            target_prentice: "别人",
            message: "师傅的等级必须在30级以上",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "旧师傅",
            actor_prentice: "旧徒弟",
            target_level: 30,
            target_master: "别人",
            target_prentice: "别人",
            message: "徒弟的等级必须在30级以下",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "旧师傅",
            actor_prentice: "旧徒弟",
            target_level: 18,
            target_master: "别人",
            target_prentice: "别人",
            message: "你已经有师傅了",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "",
            actor_prentice: "旧徒弟",
            target_level: 18,
            target_master: "别人",
            target_prentice: "别人",
            message: "你已经有徒弟了",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "",
            actor_prentice: "",
            target_level: 18,
            target_master: "别人",
            target_prentice: "别人",
            message: "你要收的徒弟有师傅了",
        },
        RejectedBecome {
            actor_level: 30,
            actor_master: "",
            actor_prentice: "",
            target_level: 18,
            target_master: "",
            target_prentice: "别人",
            message: "你要收的徒弟有徒弟了",
        },
    ] {
        let mut target = apprentice.clone();
        target.level = case.target_level;
        target.master = case.target_master.into();
        target.prentice = case.target_prentice.into();
        let mut rejected_online = source_connections(2, vec![target]);
        rejected_online
            .parties
            .extend(online.parties.iter().cloned());
        let mut rejected_actor = PlayerState {
            name: "玄川".into(),
            level: case.actor_level,
            map: "杭州城".into(),
            master: case.actor_master.into(),
            prentice: case.actor_prentice.into(),
            ..PlayerState::default()
        };
        let before = serde_json::to_value(&rejected_actor).unwrap();
        let mut rejected = PlayerTaskHost::new(&mut rejected_actor);
        rejected.online_players = Some(&rejected_online);
        invoke_player_host(&mut rejected, &mut HashMap::new(), "BecomeMaster", vec![]);
        assert_eq!(rejected.effects.system_messages, [case.message]);
        assert_eq!(serde_json::to_value(&*rejected.player).unwrap(), before);
        assert!(rejected.world_actions.is_empty());
        assert!(!rejected.mutated);
    }

    let mut graduate = apprentice.clone();
    graduate.level = 30;
    graduate.master = "玄川".into();
    let mut graduate_online = source_connections(2, vec![graduate]);
    graduate_online
        .parties
        .push(crate::party::SourcePartySnapshot {
            id: "party/master-release".into(),
            leader: "玄川".into(),
            members: vec!["玄川".into(), "青岚".into()],
        });
    let mut teacher = PlayerState {
        name: "玄川".into(),
        level: 1,
        map: "杭州城".into(),
        prentice: "青岚".into(),
        ..PlayerState::default()
    };
    let mut release_variables = HashMap::new();
    let mut release = PlayerTaskHost::new(&mut teacher);
    release.online_players = Some(&graduate_online);
    invoke_player_host(
        &mut release,
        &mut release_variables,
        "ReleaseMaster",
        vec![argument("variable", "是否出师", serde_json::Value::Null)],
    );
    assert_eq!(release_variables["是否出师"], 1);
    assert!(release.player.prentice.is_empty());
    assert_eq!(
        release.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/master-release".into(),
                mutation: TaskTeammateMutation::ReleaseMaster,
            }),
            TaskWorldAction::WorldMessage {
                text: "恭喜『玄川』的徒弟『青岚』正式出师".into(),
            },
        ]
    );

    for (label, team, actor_prentice, target_level, target_master, message) in [
        (
            "no-team",
            false,
            "青岚",
            30,
            "玄川",
            "师徒必须组队后才能出师",
        ),
        (
            "low-level",
            true,
            "青岚",
            29,
            "玄川",
            "徒弟必须达到30级才能出师",
        ),
        ("actor-mismatch", true, "别人", 30, "玄川", "他不是你的徒弟"),
        (
            "target-mismatch",
            true,
            "青岚",
            30,
            "别人",
            "你不是他的师傅",
        ),
    ] {
        let mut target = apprentice.clone();
        target.level = target_level;
        target.master = target_master.into();
        let mut rejected_online = source_connections(2, vec![target]);
        if team {
            rejected_online
                .parties
                .extend(graduate_online.parties.iter().cloned());
        }
        let mut rejected_actor = PlayerState {
            name: "玄川".into(),
            map: "杭州城".into(),
            prentice: actor_prentice.into(),
            ..PlayerState::default()
        };
        let before = serde_json::to_value(&rejected_actor).unwrap();
        let mut variables = HashMap::from([("是否出师".into(), 77)]);
        let mut rejected = PlayerTaskHost::new(&mut rejected_actor);
        rejected.online_players = Some(&rejected_online);
        invoke_player_host(
            &mut rejected,
            &mut variables,
            "ReleaseMaster",
            vec![argument("variable", "是否出师", serde_json::Value::Null)],
        );
        assert_eq!(variables["是否出师"], 0, "{label}");
        assert_eq!(rejected.effects.system_messages, [message], "{label}");
        assert_eq!(
            serde_json::to_value(&*rejected.player).unwrap(),
            before,
            "{label}"
        );
        assert!(rejected.world_actions.is_empty(), "{label}");
    }

    let mut leaving_actor = PlayerState {
        name: "青岚".into(),
        master: "玄川".into(),
        ..PlayerState::default()
    };
    let mut leaving = PlayerTaskHost::new(&mut leaving_actor);
    invoke_player_host(&mut leaving, &mut HashMap::new(), "KickMaster", vec![]);
    assert!(leaving.player.master.is_empty());
    assert_eq!(
        leaving.world_actions,
        [TaskWorldAction::WorldMessage {
            text: "『青岚』离开了『玄川』的师门".into(),
        }],
        "KickMaster deliberately does not repair the other owner"
    );

    let mut kicking_actor = PlayerState {
        name: "玄川".into(),
        prentice: "青岚".into(),
        ..PlayerState::default()
    };
    let mut kicking = PlayerTaskHost::new(&mut kicking_actor);
    invoke_player_host(&mut kicking, &mut HashMap::new(), "KickPrentice", vec![]);
    assert!(kicking.player.prentice.is_empty());
    assert_eq!(
        kicking.world_actions,
        [TaskWorldAction::WorldMessage {
            text: "『玄川』把徒弟『青岚』赶出了师门".into(),
        }],
        "KickPrentice deliberately does not repair the other owner"
    );

    for (host_name, message) in [
        ("KickMaster", "你没有拜过师傅"),
        ("KickPrentice", "你没有收过徒弟"),
    ] {
        let mut unrelated = PlayerState::default();
        let before = serde_json::to_value(&unrelated).unwrap();
        let mut host = PlayerTaskHost::new(&mut unrelated);
        invoke_player_host(&mut host, &mut HashMap::new(), host_name, vec![]);
        assert_eq!(host.effects.system_messages, [message]);
        assert_eq!(serde_json::to_value(&*host.player).unwrap(), before);
        assert!(!host.mutated);
    }

    for host_name in [
        "BecomeMaster",
        "ReleaseMaster",
        "KickMaster",
        "KickPrentice",
    ] {
        let mut client_actor = PlayerState::default();
        let mut client = PlayerTaskHost::new(&mut client_actor);
        client.persist_current_time = false;
        let mut instruction = row("host_call", 1);
        instruction.host_name = host_name.into();
        if host_name == "ReleaseMaster" {
            instruction.arguments =
                vec![argument("variable", "是否出师", serde_json::Value::Null)];
        }
        assert!(client
            .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
            .expect_err("server-only master lifecycle")
            .to_string()
            .contains("registered only by the selected server VM"));
    }
}

#[test]
fn teammate_reward_hosts_stage_only_the_exact_live_member_owner() {
    use xlqy3_shared::models::Gender;

    let mut target = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    target.dead = true;
    let mut online = source_connections(2, vec![target]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/team-reward".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let actor = PlayerState {
        name: "玄川".into(),
        map: "杭州城".into(),
        dead: true,
        ..PlayerState::default()
    };
    let before = serde_json::to_value(&actor).unwrap();
    let mut rewarded_actor = actor.clone();
    let mut host = PlayerTaskHost::new(&mut rewarded_actor);
    host.online_players = Some(&online);
    for (host_name, value) in [
        ("AddTeamExp", 100_000),
        ("GiveTeamGold", 1_000),
        ("AddTeamFame", 1),
    ] {
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            host_name,
            vec![argument(
                "integer",
                &value.to_string(),
                serde_json::json!(value),
            )],
        );
    }
    assert_eq!(serde_json::to_value(&*host.player).unwrap(), before);
    assert!(!host.mutated);
    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/team-reward".into(),
                mutation: TaskTeammateMutation::AddExperience { value: 100_000 },
            }),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/team-reward".into(),
                mutation: TaskTeammateMutation::GiveGold { value: 1_000 },
            }),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/team-reward".into(),
                mutation: TaskTeammateMutation::AddFame { value: 1 },
            }),
        ],
        "death and party leadership are not source reward gates"
    );

    let mut no_team_actor = actor.clone();
    let no_team_online = source_connections(2, vec![online.players[0].clone()]);
    let mut no_team = PlayerTaskHost::new(&mut no_team_actor);
    no_team.online_players = Some(&no_team_online);
    invoke_player_host(
        &mut no_team,
        &mut HashMap::new(),
        "AddTeamExp",
        vec![argument("integer", "10000", serde_json::json!(10_000))],
    );
    assert!(no_team.world_actions.is_empty());
    assert!(!no_team.mutated);

    for host_name in ["AddTeamExp", "GiveTeamGold", "AddTeamFame"] {
        let mut client_actor = actor.clone();
        let mut client = PlayerTaskHost::new(&mut client_actor);
        client.persist_current_time = false;
        let mut instruction = row("host_call", 1);
        instruction.host_name = host_name.into();
        instruction.arguments = vec![argument("integer", "1", serde_json::json!(1))];
        assert!(client
            .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
            .expect_err("server-only teammate reward host")
            .to_string()
            .contains("registered only by the selected server VM"));
    }
}

#[test]
fn add_exp_to_team_rewards_only_living_same_map_roster_members_in_join_order() {
    use xlqy3_shared::models::Gender;

    let mut first = online_player("先入队", Gender::Female, "", "杭州城", 900, 700);
    first.level = 30;
    let mut dead = online_player("已死亡", Gender::Male, "", "杭州城", 910, 710);
    dead.dead = true;
    let cross_map = online_player("跨地图", Gender::Female, "", "江陵", 920, 720);
    let second = online_player("后入队", Gender::Male, "", "杭州城", 930, 730);
    let mut online = source_connections(6, vec![first, dead, cross_map, second]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/arbitrary-size-exp".into(),
        leader: "后入队".into(),
        members: vec![
            "先入队".into(),
            "发起者".into(),
            "已死亡".into(),
            "跨地图".into(),
            "离线成员".into(),
            "后入队".into(),
        ],
    });
    let mut actor = PlayerState {
        name: "发起者".into(),
        level: 10,
        exp: 10_i64.pow(4) - 1,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.online_players = Some(&online);
    invoke_player_host(
        &mut host,
        &mut HashMap::new(),
        "AddExpToTeam",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(host.player.exp, 10_i64.pow(4));
    assert_eq!(host.player.level, 11);
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(host.effects.attributes_changed);
    assert!(host.effects.leveled_up);
    assert_eq!(
        host.world_actions,
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "先入队".into(),
                actor_map: "杭州城".into(),
                party_id: "party/arbitrary-size-exp".into(),
                mutation: TaskTeammateMutation::AddPartyExperience { value: 1 },
            }),
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "后入队".into(),
                actor_map: "杭州城".into(),
                party_id: "party/arbitrary-size-exp".into(),
                mutation: TaskTeammateMutation::AddPartyExperience { value: 1 },
            }),
        ],
        "roster order, not online snapshot order, owns source reward order"
    );

    let mut dead_actor = PlayerState {
        name: "发起者".into(),
        dead: true,
        level: 10,
        exp: 77,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut dead_host = PlayerTaskHost::new(&mut dead_actor);
    dead_host.online_players = Some(&online);
    invoke_player_host(
        &mut dead_host,
        &mut HashMap::new(),
        "AddExpToTeam",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(dead_host.player.exp, 77);
    assert!(!dead_host.mutated);
    assert_eq!(dead_host.world_actions.len(), 2);

    let no_party_online = source_connections(1, Vec::new());
    let mut no_party_actor = PlayerState {
        name: "发起者".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut no_party = PlayerTaskHost::new(&mut no_party_actor);
    no_party.online_players = Some(&no_party_online);
    invoke_player_host(
        &mut no_party,
        &mut HashMap::new(),
        "AddExpToTeam",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert!(!no_party.mutated);
    assert!(no_party.world_actions.is_empty());

    let mut client_actor = PlayerState::default();
    let mut client = PlayerTaskHost::new(&mut client_actor);
    client.persist_current_time = false;
    let mut instruction = row("host_call", 1);
    instruction.host_name = "AddExpToTeam".into();
    instruction.arguments = vec![argument("integer", "1", serde_json::json!(1))];
    assert!(client
        .invoke_maps(&instruction, &mut HashMap::new(), &mut HashMap::new())
        .expect_err("server-only party experience host")
        .to_string()
        .contains("registered only by the selected server VM"));
}

#[test]
fn selected_add_exp_to_team_surface_is_exactly_one_hundred_forty_one_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "AddExpToTeam" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            calls.push((
                script.virtual_path.as_str(),
                instruction.source_line,
                instruction.arguments[0]
                    .integer()
                    .expect("selected party EXP integer"),
            ));
        }
    }
    assert_eq!(calls.len(), 141);
    assert_eq!(
        calls
            .iter()
            .map(|call| call.0)
            .collect::<std::collections::BTreeSet<_>>()
            .len(),
        74
    );
    assert_eq!(
        calls.first(),
        Some(&(r"\Task\宝洞\七星洞绿怪死亡脚本.txt", 38, 100_000,))
    );
    assert_eq!(calls.last(), Some(&(r"\Task\活动\黄风怪.txt", 40, 10_000)));
    let value_counts = calls.iter().fold(
        std::collections::BTreeMap::<i64, usize>::new(),
        |mut counts, call| {
            *counts.entry(call.2).or_default() += 1;
            counts
        },
    );
    assert_eq!(
        value_counts.into_iter().collect::<Vec<_>>(),
        [
            (400, 1),
            (600, 1),
            (800, 1),
            (1_200, 1),
            (2_000, 2),
            (3_000, 2),
            (4_000, 1),
            (6_000, 1),
            (7_000, 2),
            (8_000, 1),
            (10_000, 10),
            (12_000, 1),
            (20_000, 6),
            (25_000, 1),
            (30_000, 3),
            (40_000, 9),
            (50_000, 9),
            (60_000, 9),
            (80_000, 10),
            (100_000, 25),
            (120_000, 4),
            (150_000, 6),
            (160_000, 4),
            (200_000, 26),
            (250_000, 1),
            (300_000, 1),
            (500_000, 1),
            (1_000_000, 2),
        ]
    );
}

#[test]
fn selected_five_poison_boss_script_rewards_actor_and_living_party_member() {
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

    let living = online_player("活队友", Gender::Female, "", "杭州城", 900, 700);
    let mut dead = online_player("死队友", Gender::Male, "", "杭州城", 910, 710);
    dead.dead = true;
    let mut online = source_connections(3, vec![living, dead]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/five-poison-script".into(),
        leader: "死队友".into(),
        members: vec!["活队友".into(), "击杀者".into(), "死队友".into()],
    });
    let mut actor = PlayerState {
        name: "击杀者".into(),
        level: 30,
        map: "杭州城".into(),
        x: 800,
        y: 600,
        ..PlayerState::default()
    };
    // TMainForm::NpcDie sets the shared server m_VarList entry named for
    // the dying NPC before loading its die script (GameMain.cpp:19541).
    rewards
        .source_variables_mut()
        .insert("五毒虫王".into(), "1".into());
    let script = ir
        .script("task/活动/五毒虫王.txt")
        .expect("selected five-poison boss script");
    let mut dialogue =
        TaskDialogueSession::new(script, "source/five-poison-boss".into(), &actor)
            .expect("five-poison VM");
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
        .expect("execute selected five-poison boss script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!(actor.exp, 300_000);
    assert_eq!(actor.numen, 300);
    assert_eq!(
        advance
            .world_actions
            .iter()
            .filter_map(|action| match action {
                TaskWorldAction::RemoteTeammateMutation(intent) => {
                    Some((intent.target_name.as_str(), intent.mutation.clone()))
                }
                _ => None,
            })
            .collect::<Vec<_>>(),
        [(
            "活队友",
            TaskTeammateMutation::AddPartyExperience { value: 50_000 },
        )],
        "the dead roster member is skipped while the living target is rewarded"
    );
    assert_eq!(
        advance
            .world_actions
            .iter()
            .filter(|action| matches!(action, TaskWorldAction::Spawn(_)))
            .count(),
        5
    );
    assert!(advance.world_actions.iter().any(|action| {
        matches!(
            action,
            TaskWorldAction::WorldMessage { text }
                if text == "恭喜『击杀者』打败五毒虫王，获得30万经验，队友每人获得5万经验"
        )
    }));
}

#[test]
fn selected_teammate_rewards_are_the_ones_of_the_release_and_one_festival_call() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let calls = |hosts: &[&str]| {
        ir.server_scripts
            .iter()
            .flat_map(|script| script.instructions.iter().map(move |line| (script, line)))
            .filter(|(_, line)| {
                line.source_vm_reachable && hosts.contains(&line.host_name.as_str())
            })
            .map(|(script, line)| {
                let values = line.arguments.iter().filter_map(IrArgument::integer);
                (script.virtual_path.as_str(), values.collect::<Vec<_>>())
            })
            .collect::<Vec<_>>()
    };

    // Act
    let to_the_other = calls(&["AddTeamExp", "GiveTeamGold", "AddTeamFame"]);
    let release = calls(&[masters::PAY]);

    // Assert
    assert_eq!(
        to_the_other,
        [(
            r"\Task\活动\删除\元旦攻城\幽冥界之鬼.txt",
            vec![10_000]
        )]
    );
    assert!(release.iter().all(|call| call.0 == r"\Task\师徒\出师.txt"));
    let experience = [
        100_000, 200_000, 150_000, 300_000, 200_000, 400_000, 250_000, 500_000, 300_000,
        600_000, 300_000, 600_000, 300_000, 600_000, 400_000, 800_000, 500_000, 1_000_000,
        550_000, 1_100_000, 600_000, 1_200_000, 600_000, 1_200_000,
    ];
    assert_eq!(
        release.into_iter().map(|call| call.1).collect::<Vec<_>>(),
        experience.map(|exp| vec![exp, 1_000, 1])
    );
}

#[test]
fn selected_partner_lifecycle_surface_is_exactly_seven_zero_argument_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(
                    instruction.host_name.as_str(),
                    "MakePartner" | "FreePartner"
                )
            {
                continue;
            }
            assert!(instruction.arguments.is_empty());
            calls.push((
                instruction.host_name.as_str(),
                script.virtual_path.as_str(),
                instruction.source_line,
            ));
        }
    }
    assert_eq!(
        calls,
        [
            ("MakePartner", r"\Task\情侣任务\结为情侣.txt", 10),
            ("MakePartner", r"\Task\情侣任务\结为情侣.txt", 47),
            ("MakePartner", r"\Task\情侣任务\结情侣.txt", 2),
            ("FreePartner", r"\Task\杭州城\收忘情水.txt", 18),
            ("MakePartner", r"\Task\杭州城\结为情侣.txt", 42),
            ("MakePartner", r"\Task\结婚\结为情侣.txt", 45),
            ("FreePartner", r"\Task\结婚\解除情侣.txt", 8),
        ]
    );
}

#[test]
fn selected_marriage_surface_is_exactly_six_source_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !matches!(
                    instruction.host_name.as_str(),
                    "MakeMarry" | "FreeMarry" | "WeddingMsg"
                )
            {
                continue;
            }
            calls.push((
                instruction.host_name.as_str(),
                script.virtual_path.as_str(),
                instruction.source_line,
                instruction
                    .arguments
                    .first()
                    .and_then(IrArgument::string)
                    .unwrap_or(""),
            ));
        }
    }
    assert_eq!(
        calls,
        [
            ("FreeMarry", r"\Task\物品\休书.txt", 8, ""),
            ("WeddingMsg", r"\Task\结婚\发放兰请柬.txt", 24, "桃花岛"),
            ("WeddingMsg", r"\Task\结婚\发放菊请柬.txt", 24, "情缘岛"),
            ("FreeMarry", r"\Task\结婚\离婚.txt", 13, ""),
            ("MakeMarry", r"\Task\结婚\结婚.txt", 89, ""),
            ("FreeMarry", r"\Task\结婚\解除婚姻关系.txt", 13, ""),
        ]
    );
}

#[test]
fn selected_master_lifecycle_surface_is_exactly_five_source_calls() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let selected = [
        "BecomeMaster",
        "ReleaseMaster",
        "KickMaster",
        "KickPrentice",
    ];
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable
                || !selected.contains(&instruction.host_name.as_str())
            {
                continue;
            }
            calls.push((
                instruction.host_name.as_str(),
                script.virtual_path.as_str(),
                instruction.source_line,
                instruction
                    .arguments
                    .first()
                    .and_then(IrArgument::variable)
                    .unwrap_or(""),
            ));
        }
    }
    assert_eq!(
        calls,
        [
            ("ReleaseMaster", r"\Task\师徒\出师.txt", 24, "是否出师"),
            ("BecomeMaster", r"\Task\师徒\拜师.txt", 26, ""),
            ("KickPrentice", r"\Task\师徒\解除师徒.txt", 14, ""),
            ("KickMaster", r"\Task\师徒\解除师徒.txt", 27, ""),
            ("KickMaster", r"\Task\师徒\解除师徒1.txt", 10, ""),
        ]
    );
}

/// 青岚 and 玄川, who acts, have both agreed.
fn both_have_agreed(
    target: &mut crate::world::SourceOnlinePlayerSnapshot,
    actor: &mut PlayerState,
    purpose: xlqy3_shared::models::CouplePurpose,
) {
    let yes = |with: &str| {
        let now = Some(std::time::Instant::now());
        Some(xlqy3_shared::models::CoupleConsent {
            with: with.into(),
            purpose,
            asked: std::time::Instant::now(),
            agreed: now,
        })
    };
    target.teammate_query.couple_consent = yes(&actor.name);
    actor.couple_consent = yes(&target.name);
}

#[test]
fn selected_master_scripts_execute_creation_and_every_one_sided_break_call() {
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

    let mut target = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    target.level = 18;
    target.dead = true;
    let mut online = source_connections(2, vec![target]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/source-master-create".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        dead: true,
        ..PlayerState::default()
    };
    both_have_agreed(
        &mut online.player_list.players[0],
        &mut actor,
        xlqy3_shared::models::CouplePurpose::Apprentice,
    );
    let script = ir
        .script("task/师徒/拜师.txt")
        .expect("selected master-create script");
    let mut dialogue = TaskDialogueSession::new(script, "source/master-create".into(), &actor)
        .expect("master-create VM");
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
        .expect("execute selected master-create script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert_eq!(actor.prentice, "青岚");
    assert_eq!(
        &advance.world_actions[..2],
        [
            TaskWorldAction::RemoteTeammateMutation(TaskRemoteTeammateMutationIntent {
                target_name: "青岚".into(),
                actor_map: "杭州城".into(),
                party_id: "party/source-master-create".into(),
                mutation: TaskTeammateMutation::BecomeMaster,
            }),
            TaskWorldAction::WorldMessage {
                text: "恭喜『青岚』拜『玄川』为师".into(),
            },
        ]
    );
    assert_eq!(advance.world_actions.len(), 3);
    assert_firework_effect(&advance.world_actions[2], 14);

    for (script_id, actor_name, master, prentice, expected_message) in [
        (
            "task/师徒/解除师徒.txt",
            "玄川",
            "",
            "青岚",
            "『玄川』把徒弟『青岚』赶出了师门",
        ),
        (
            "task/师徒/解除师徒.txt",
            "青岚",
            "玄川",
            "",
            "『青岚』离开了『玄川』的师门",
        ),
        (
            "task/师徒/解除师徒1.txt",
            "青岚",
            "玄川",
            "",
            "『青岚』离开了『玄川』的师门",
        ),
    ] {
        let script = ir.script(script_id).expect("selected master-break script");
        let mut actor = PlayerState {
            name: actor_name.into(),
            gold: 1_000,
            master: master.into(),
            prentice: prentice.into(),
            ..PlayerState::default()
        };
        let mut dialogue = TaskDialogueSession::new(
            script,
            format!("source/master-break/{script_id}/{actor_name}"),
            &actor,
        )
        .expect("master-break VM");
        let advance = dialogue
            .start_with_authoritative_world_runtime(
                &mut actor,
                &objectives,
                &items,
                &crafting,
                &skills,
                &ir,
                &source_connections(1, vec![]),
                &HashMap::new(),
                &portals,
                &passability,
                &mut drops,
                &crate::flowers::SourceFlowerCatalogue::default(),
                &mut rewards,
            )
            .expect("execute selected master-break script");
        assert!(advance.complete);
        assert!(advance.mutated);
        assert!(advance.effects.gold_changed);
        assert_eq!(actor.gold, 0);
        assert!(actor.master.is_empty());
        assert!(actor.prentice.is_empty());
        let message = TaskWorldAction::WorldMessage {
            text: expected_message.into(),
        };
        if script_id == "task/师徒/解除师徒.txt" {
            assert_eq!(advance.world_actions.len(), 2, "{script_id}/{actor_name}");
            assert_actor_effect(&advance.world_actions[0], "效果/任务/002");
            assert_eq!(
                advance.world_actions[1], message,
                "{script_id}/{actor_name}"
            );
        } else {
            assert_eq!(advance.world_actions, [message], "{script_id}/{actor_name}");
        }
    }
}

#[test]
fn selected_graduation_script_completes_actor_and_teammate_rewards_in_source_order() {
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

    let mut target = online_player("青岚", Gender::Female, "", "杭州城", 900, 700);
    target.level = 30;
    target.master = "玄川".into();
    target.fame = 0;
    target.dead = true;
    let mut online = source_connections(2, vec![target]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/source-graduation".into(),
        leader: "青岚".into(),
        members: vec!["青岚".into(), "玄川".into()],
    });
    let mut actor = PlayerState {
        name: "玄川".into(),
        level: 30,
        map: "杭州城".into(),
        prentice: "青岚".into(),
        gold: 0,
        fame: 0,
        exp: 0,
        dead: true,
        ..PlayerState::default()
    };
    both_have_agreed(
        &mut online.player_list.players[0],
        &mut actor,
        xlqy3_shared::models::CouplePurpose::Release,
    );
    let script = ir
        .script("task/师徒/出师.txt")
        .expect("selected graduation script");
    let mut dialogue =
        TaskDialogueSession::new(script, "source/master-graduation".into(), &actor)
            .expect("graduation VM");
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
        .expect("execute selected graduation script");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.gold_changed);
    assert!(advance.effects.fame_changed);
    assert!(advance.effects.state_changed);
    assert!(actor.prentice.is_empty());
    assert_eq!(actor.exp, 100_000);
    assert_eq!(actor.gold, 1_000);
    assert_eq!(actor.fame, 1);
    assert_eq!(crate::task_state::source_value(&actor, "Day", "出师"), 1);

    let teammate_mutations = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::RemoteTeammateMutation(intent) => Some(intent.mutation.clone()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        teammate_mutations,
        [
            TaskTeammateMutation::ReleaseMaster,
            TaskTeammateMutation::PayApprentice {
                reward: ReleaseReward {
                    exp: 100_000,
                    gold: 1_000,
                    fame: 1,
                },
            },
        ]
    );
    let world_messages = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::WorldMessage { text } => Some(text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        world_messages,
        ["恭喜『玄川』的徒弟『青岚』正式出师"]
    );
    let logged = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::AuditLog { actor, text, .. } => {
                Some((actor.as_str(), text.as_str()))
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        logged,
        [("玄川", "获得10万出师奖励"), ("青岚", "获得10万出师奖励")]
    );
}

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
            TaskWorldAction::WorldMessage {
                text: "恭喜『玄川』和『青岚』成为情侣".into(),
            },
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
            TaskWorldAction::WorldMessage {
                text: "『玄川』和『青岚』解除了情侣关系".into(),
            },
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
                TaskWorldAction::WorldMessage {
                    text: "『玄川』和『青岚』离婚了".into(),
                },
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
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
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

    assert_eq!(all.len(), 20);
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

#[test]
fn selected_random_spc_pos_items_retain_source_consumption_and_pk_rejection() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let passability = crate::passability::PassabilityMap::load(&data);

    for (item_name, pk_mode, consumed, travelled) in [
        ("随机传送卷轴", 1, false, true),
        ("随机传送符", 1, true, true),
        ("随机传送卷轴", 2, false, false),
        ("随机传送符", 2, true, false),
    ] {
        let script = ir
            .script(&format!("task/物品/{item_name}.txt"))
            .unwrap_or_else(|| panic!("source item script {item_name}"));
        let selected_item = items
            .new_slot(item_name, 1)
            .unwrap_or_else(|_| panic!("source item {item_name}"));
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 6_500,
            y: 8_400,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.pk_mode = pk_mode;
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut session = TaskDialogueSession::new_item_script(script, &player, &intent)
            .expect("source item session");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    maps: Some(&maps),
                    portals: Some(&portals),
                    passability: Some(&passability),
                    skills: Some(&skills),
                    ..TaskRuntime::default()
                },
            )
            .expect("source random teleport item");

        assert!(advance.complete, "{item_name} must complete immediately");
        assert_eq!(advance.effects.travel_changed, travelled, "{item_name}");
        assert_eq!(session.item_was_consumed(), Some(consumed), "{item_name}");
        assert_eq!(player.inventory.bag[0].is_none(), consumed, "{item_name}");
        if travelled {
            assert_eq!(player.x % crate::passability::CELL_WIDTH, 32);
            assert_eq!(player.y % crate::passability::CELL_HEIGHT, 16);
            assert!(passability.is_passable("杭州城", player.x, player.y, false));
            assert!(!passability.source_city_contains("杭州城", player.x, player.y));
            assert!(advance.effects.system_messages.is_empty());
        } else {
            assert_eq!((player.x, player.y), (6_500, 8_400));
            assert_eq!(
                advance.effects.system_messages,
                ["你所在的地图不能随机传送"],
            );
        }
    }
}

#[test]
fn selected_random_spc_pos_surface_is_exactly_the_two_item_scripts() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable && instruction.host_name == "RandomSpcPos" {
                assert_eq!(instruction.op, "host_call");
                assert!(instruction.arguments.is_empty());
                calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.raw.trim(),
                ));
            }
        }
    }
    assert_eq!(
        calls,
        [
            (r"\Task\物品\随机传送卷轴.txt", 3, "RandomSpcPos();"),
            (r"\Task\物品\随机传送符.txt", 3, "RandomSpcPos();"),
        ]
    );
}

#[test]
fn goto_team_head_uses_source_leader_lookup_pk_region_and_actor_only_move() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let maps = HashMap::from([
        ("杭州城".into(), {
            let mut map = crate::world::MapInstance::new("杭州城".into());
            map.pk_mode = 2;
            map
        }),
        ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
        ("仙霞岭".into(), {
            let mut map = crate::world::MapInstance::new("仙霞岭".into());
            map.pk_mode = 2;
            map
        }),
        (
            "江陵府".into(),
            crate::world::MapInstance::new("江陵府".into()),
        ),
    ]);
    let leader_party = crate::party::SourcePartySnapshot {
        id: "party/team-head".into(),
        leader: "队长".into(),
        members: vec!["队长".into(), "队员".into()],
    };

    let execute =
        |party: Option<crate::party::SourcePartySnapshot>,
         players: Vec<crate::world::SourceOnlinePlayerSnapshot>| {
            let mut online = source_connections(players.len(), players);
            online.parties = party.into_iter().collect();
            let mut actor = PlayerState {
                name: "队员".into(),
                map: "杭州城".into(),
                x: 1_024,
                y: 1_056,
                move_direction: 7,
                move_running: true,
                basic_attack_target: "npc/team-head/old-target".into(),
                on_sale: true,
                dead: true,
                ..PlayerState::default()
            };
            actor.source_flags[crate::source_flags::PUNISH] = 3_600;
            let before = actor.clone();
            let mut host = PlayerTaskHost::new(&mut actor);
            host.maps = Some(&maps);
            host.portals = Some(&portals);
            host.online_players = Some(&online);
            invoke_player_host(&mut host, &mut HashMap::new(), "GotoTeamHead", Vec::new());
            let mutated = host.mutated;
            let effects = std::mem::take(&mut host.effects);
            drop(host);
            (actor, before, mutated, effects)
        };

    let (actor, before, mutated, effects) = execute(None, Vec::new());
    assert_eq!(
        serde_json::to_value(actor).unwrap(),
        serde_json::to_value(before).unwrap()
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你没有组队"]);

    let actor_party = crate::party::SourcePartySnapshot {
        id: "party/self-leader".into(),
        leader: "队员".into(),
        members: vec!["队员".into()],
    };
    let (_, _, mutated, effects) = execute(Some(actor_party), Vec::new());
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你就是队长"]);

    let (_, _, mutated, effects) = execute(Some(leader_party.clone()), Vec::new());
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["队长不在线"]);

    let (_, _, mutated, effects) = execute(
        Some(leader_party.clone()),
        vec![online_player(
            "队长",
            Gender::Female,
            "",
            "不存在",
            2_000,
            2_016,
        )],
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["队长所在的地图不能传送"]);

    let (_, _, mutated, effects) = execute(
        Some(leader_party.clone()),
        vec![online_player(
            "队长",
            Gender::Female,
            "",
            "仙霞岭",
            2_048,
            2_080,
        )],
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["队长所在的地图不能传送"]);

    let (_, _, mutated, effects) = execute(
        Some(leader_party.clone()),
        vec![online_player(
            "队长",
            Gender::Female,
            "",
            "江陵府",
            3_072,
            3_104,
        )],
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["跨区域不能组队传送"]);

    let mut leader = online_player("队长", Gender::Female, "", "太湖", 4_096, 4_128);
    leader.on_sale = true;
    leader.punished = true;
    let leader_before = leader.clone();
    let (actor, before, mutated, effects) = execute(Some(leader_party), vec![leader.clone()]);
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
            actor.basic_attack_target.as_str(),
            actor.on_sale,
            actor.source_flags[crate::source_flags::PUNISH],
            actor.dead,
        ),
        ("太湖", 4_096, 4_128, 7, false, "", true, 3_600, true),
        "caller-map PK, vending, punishment, and death are not host filters",
    );
    assert_eq!(
        leader, leader_before,
        "the online leader snapshot remains read-only"
    );
    assert_ne!(
        serde_json::to_value(actor).unwrap(),
        serde_json::to_value(before).unwrap()
    );
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
}

#[test]
fn selected_goto_team_head_items_preserve_scroll_retention_and_talisman_consumption() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut calls = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "GotoTeamHead")
                    .then_some((
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.trim(),
                    ))
            })
        })
        .collect::<Vec<_>>();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            (r"\Task\物品\组队传送卷轴.txt", 3, "GotoTeamHead();",),
            (r"\Task\物品\组队传送符.txt", 3, "GotoTeamHead();"),
        ],
    );

    for (item_name, script_path, client_use_mode, consumed) in [
        ("组队传送卷轴", r"\task\物品\组队传送卷轴.txt", 0, false),
        ("组队传送符", r"\task\物品\组队传送符.txt", 1, true),
    ] {
        let definition = items.definition(item_name).expect("team-head item");
        assert_eq!(
            (
                definition.kind.source_id,
                definition.behavior.script_file.as_deref(),
                definition.behavior.client_use_mode,
                definition.behavior.duration_seconds,
            ),
            (15, Some(script_path), Some(client_use_mode), 1,),
            "{item_name}",
        );
        let script = ir.script(script_path).expect("team-head item script");
        assert!(script.instructions.iter().any(|instruction| {
            instruction.source_line == 2
                && instruction.host_name == "AddEffect"
                && instruction.arguments[0].string() == Some(r"\Skill\效果\升级\001.txt")
        }));
        assert!(script.instructions.iter().any(|instruction| {
            instruction.source_line == 3
                && instruction.host_name == "GotoTeamHead"
                && instruction.arguments.is_empty()
        }));
        assert_eq!(
            script.instructions.iter().any(|instruction| {
                instruction.source_line == 4
                    && instruction.host_name == "UseItem"
                    && instruction.arguments[0].integer() == Some(0)
            }),
            !consumed,
            "{item_name}",
        );

        let maps = HashMap::from([
            (
                "杭州城".into(),
                crate::world::MapInstance::new("杭州城".into()),
            ),
            ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
        ]);
        let mut online = source_connections(
            1,
            vec![online_player(
                "队长",
                xlqy3_shared::models::Gender::Female,
                "",
                "太湖",
                2_048,
                2_080,
            )],
        );
        online.parties.push(crate::party::SourcePartySnapshot {
            id: "party/production-team-head".into(),
            leader: "队长".into(),
            members: vec!["队长".into(), "队员".into()],
        });

        let selected_item = items
            .new_slot(item_name, 2)
            .expect("production team-head item");
        let mut actor = PlayerState {
            name: "队员".into(),
            map: "杭州城".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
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
        let mut session =
            TaskDialogueSession::new_item_script(script, &actor, &intent).expect("item VM");
        let advance = session
            .start_inner(
                &mut actor,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    online_players: Some(&online),
                    maps: Some(&maps),
                    portals: Some(&portals),
                    skills: Some(&skills),
                    ..TaskRuntime::default()
                },
            )
            .expect("source team-head item");
        assert!(advance.complete, "{item_name}");
        assert!(advance.mutated, "{item_name}");
        assert!(advance.effects.inventory_changed == consumed, "{item_name}");
        assert!(advance.effects.travel_changed, "{item_name}");
        assert_eq!(session.item_was_consumed(), Some(consumed), "{item_name}");
        assert_eq!(
            (
                actor.map.as_str(),
                actor.x,
                actor.y,
                actor.move_direction,
                actor.move_running,
                actor.inventory.bag[0].as_ref().map(|item| item.quantity),
            ),
            (
                "太湖",
                2_048,
                2_080,
                6,
                false,
                Some(if consumed { 1 } else { 2 }),
            ),
            "{item_name}",
        );
    }
}

#[test]
fn both_fly_uses_exact_partner_rejections_and_relocates_only_the_actor() {
    use xlqy3_shared::models::Gender;

    let mut home = crate::world::MapInstance::new("起点".into());
    home.pk_mode = 0;
    let mut remote = crate::world::MapInstance::new("远方".into());
    remote.pk_mode = 1;
    let mut blocked = crate::world::MapInstance::new("禁地".into());
    blocked.pk_mode = 2;
    let maps = HashMap::from([
        ("起点".into(), home),
        ("远方".into(), remote),
        ("禁地".into(), blocked),
    ]);
    let target = online_player("青岚", Gender::Female, "云峥", "远方", 7_104, 8_208);
    let mut variables = HashMap::new();

    for (partner, online, expected) in [
        ("", Vec::new(), "你还没有情侣"),
        ("未上线", vec![target.clone()], "你的情侣没有在线"),
        (
            "青岚",
            vec![online_player(
                "青岚",
                Gender::Female,
                "云峥",
                "不存在",
                1,
                2,
            )],
            "情侣所在的地图不能传送",
        ),
        (
            "青岚",
            vec![online_player("青岚", Gender::Female, "云峥", "禁地", 3, 4)],
            "情侣所在的地图不能传送",
        ),
    ] {
        let mut actor = PlayerState {
            name: "云峥".into(),
            gender: Gender::Male,
            partner: partner.into(),
            map: "起点".into(),
            x: 1_000,
            y: 2_000,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        let online = source_connections(online.len(), online);
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        invoke_player_host(&mut host, &mut variables, "BothFly", Vec::new());
        assert_eq!(host.effects.system_messages, [expected], "{partner}");
        assert_eq!(
            (
                host.player.map.as_str(),
                host.player.x,
                host.player.y,
                host.player.move_direction,
                host.player.move_running,
            ),
            ("起点", 1_000, 2_000, 6, true),
        );
        assert!(!host.mutated);
    }

    let online = source_connections(
        2,
        vec![
            online_player("云峥", Gender::Male, "青岚", "起点", 1_000, 2_000),
            target.clone(),
        ],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        partner: "青岚".into(),
        map: "起点".into(),
        x: 1_000,
        y: 2_000,
        move_direction: 6,
        move_running: true,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&online);
    invoke_player_host(&mut host, &mut variables, "BothFly", Vec::new());
    assert_eq!(
        (
            host.player.map.as_str(),
            host.player.x,
            host.player.y,
            host.player.move_direction,
            host.player.move_running,
        ),
        ("远方", 7_104, 8_208, 6, false),
    );
    assert_eq!(
        target,
        online_player("青岚", Gender::Female, "云峥", "远方", 7_104, 8_208),
        "the target snapshot must remain read-only",
    );
    assert!(host.mutated);
    assert!(host.effects.state_changed);
    assert!(host.effects.travel_changed);
    assert!(host.effects.system_messages.is_empty());
}

#[test]
fn random_transmit_preserves_source_counter_window_and_eligibility_order() {
    use xlqy3_shared::models::Gender;

    let mut safe = crate::world::MapInstance::new("缘分地图".into());
    safe.pk_mode = 1;
    let mut blocked = crate::world::MapInstance::new("禁地".into());
    blocked.pk_mode = 2;
    let maps = HashMap::from([("缘分地图".into(), safe), ("禁地".into(), blocked)]);
    let ordered = source_connections(
        12,
        vec![
            online_player("云峥", Gender::Male, "", "缘分地图", 10, 10),
            online_player("第一位", Gender::Female, "", "缘分地图", 20, 20),
            online_player("第二位", Gender::Female, "", "缘分地图", 30, 30),
            online_player("第三位", Gender::Female, "", "缘分地图", 40, 40),
            online_player("第四位", Gender::Female, "", "缘分地图", 50, 50),
            online_player("第五位", Gender::Female, "", "缘分地图", 60, 60),
            online_player("第六位", Gender::Female, "", "缘分地图", 70, 70),
            online_player("第七位", Gender::Female, "", "缘分地图", 80, 80),
            online_player("第八位", Gender::Female, "", "缘分地图", 90, 90),
            online_player("第九位", Gender::Female, "", "缘分地图", 100, 100),
            online_player("第十位", Gender::Female, "", "缘分地图", 110, 110),
            online_player("第十一位", Gender::Female, "", "缘分地图", 120, 120),
        ],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        map: "缘分地图".into(),
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&ordered);
    assert_eq!(
        host.source_random_transmit_destination(1).unwrap(),
        Some(("缘分地图".into(), 20, 20)),
    );
    assert_eq!(
        host.source_random_transmit_destination(10).unwrap(),
        Some(("缘分地图".into(), 20, 20)),
        "draw ten skips only the actor before inspecting the first candidate",
    );
    assert_eq!(
        host.source_random_transmit_destination(11).unwrap(),
        Some(("缘分地图".into(), 30, 30)),
    );
    assert_eq!(
        host.source_random_transmit_destination(12).unwrap(),
        Some(("缘分地图".into(), 40, 40)),
    );

    let filtered = source_connections(
        6,
        vec![
            online_player("云峥", Gender::Male, "", "缘分地图", 10, 10),
            online_player("同性", Gender::Male, "", "缘分地图", 20, 20),
            online_player("有情侣", Gender::Female, "某人", "缘分地图", 30, 30),
            online_player("无地图", Gender::Female, "", "不存在", 40, 40),
            online_player("禁地玩家", Gender::Female, "", "禁地", 50, 50),
            online_player("有缘人", Gender::Female, "", "缘分地图", 60, 70),
        ],
    );
    host.online_players = Some(&filtered);
    assert_eq!(
        host.source_random_transmit_destination(1).unwrap(),
        Some(("缘分地图".into(), 60, 70)),
    );
    let sparse_connections = source_connections(20, filtered.players.clone());
    host.online_players = Some(&sparse_connections);
    assert_eq!(
        host.source_random_transmit_destination(20).unwrap(),
        None,
        "pre-login connections raise the draw bound but never decrement Num",
    );
    host.online_players = Some(&filtered);

    let mut variables = HashMap::new();
    invoke_player_host(&mut host, &mut variables, "RandomTransmit", Vec::new());
    assert_eq!(
        (host.player.map.as_str(), host.player.x, host.player.y,),
        ("缘分地图", 60, 70),
    );
    assert!(host.effects.travel_changed);

    let none = source_connections(
        1,
        vec![online_player("云峥", Gender::Male, "", "缘分地图", 10, 10)],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        map: "缘分地图".into(),
        x: 1,
        y: 2,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&none);
    invoke_player_host(&mut host, &mut variables, "RandomTransmit", Vec::new());
    assert_eq!(host.effects.system_messages, ["没有找到和你有缘分的人"]);
    assert_eq!((host.player.x, host.player.y), (1, 2));
    assert!(!host.mutated);
}

#[test]
fn random_recall_preserves_source_window_and_stages_only_the_target_owner() {
    use xlqy3_shared::models::Gender;

    let mut actor_map = crate::world::MapInstance::new("召唤地".into());
    actor_map.pk_mode = 2;
    let mut safe = crate::world::MapInstance::new("缘分地图".into());
    safe.pk_mode = 1;
    let mut blocked = crate::world::MapInstance::new("禁地".into());
    blocked.pk_mode = 2;
    let maps = HashMap::from([
        ("召唤地".into(), actor_map),
        ("缘分地图".into(), safe),
        ("禁地".into(), blocked),
    ]);
    let ordered = source_connections(
        12,
        vec![
            online_player("云峥", Gender::Male, "", "召唤地", 800, 900),
            online_player("第一位", Gender::Female, "", "缘分地图", 20, 20),
            online_player("第二位", Gender::Female, "", "缘分地图", 30, 30),
            online_player("第三位", Gender::Female, "", "缘分地图", 40, 40),
            online_player("第四位", Gender::Female, "", "缘分地图", 50, 50),
            online_player("第五位", Gender::Female, "", "缘分地图", 60, 60),
            online_player("第六位", Gender::Female, "", "缘分地图", 70, 70),
            online_player("第七位", Gender::Female, "", "缘分地图", 80, 80),
            online_player("第八位", Gender::Female, "", "缘分地图", 90, 90),
            online_player("第九位", Gender::Female, "", "缘分地图", 100, 100),
            online_player("第十位", Gender::Female, "", "缘分地图", 110, 110),
            online_player("第十一位", Gender::Female, "", "缘分地图", 120, 120),
        ],
    );
    let mut actor = PlayerState {
        name: "云峥".into(),
        gender: Gender::Male,
        map: "召唤地".into(),
        x: 800,
        y: 900,
        move_direction: 6,
        move_running: true,
        ..PlayerState::default()
    };
    let actor_before = actor.clone();
    let mut host = PlayerTaskHost::new(&mut actor);
    host.maps = Some(&maps);
    host.online_players = Some(&ordered);
    assert_eq!(
        host.source_random_recall_target(1).unwrap().as_deref(),
        Some("第一位"),
    );
    assert_eq!(
        host.source_random_recall_target(10).unwrap().as_deref(),
        Some("第一位"),
        "draw ten skips only the actor before inspecting the first candidate",
    );
    assert_eq!(
        host.source_random_recall_target(11).unwrap().as_deref(),
        Some("第二位"),
    );
    assert_eq!(
        host.source_random_recall_target(12).unwrap().as_deref(),
        Some("第三位"),
    );

    let filtered = source_connections(
        6,
        vec![
            online_player("云峥", Gender::Male, "", "召唤地", 800, 900),
            online_player("同性", Gender::Male, "", "缘分地图", 20, 20),
            online_player("有情侣", Gender::Female, "某人", "缘分地图", 30, 30),
            online_player("无地图", Gender::Female, "", "不存在", 40, 40),
            online_player("禁地玩家", Gender::Female, "", "禁地", 50, 50),
            online_player("有缘人", Gender::Female, "", "缘分地图", 60, 70),
        ],
    );
    host.online_players = Some(&filtered);
    assert_eq!(
        host.source_random_recall_target(1).unwrap().as_deref(),
        Some("有缘人"),
    );
    let sparse_connections = source_connections(20, filtered.players.clone());
    host.online_players = Some(&sparse_connections);
    assert_eq!(
        host.source_random_recall_target(20).unwrap(),
        None,
        "pre-login connections raise the draw bound but never decrement Num",
    );
    host.online_players = Some(&filtered);

    let mut variables = HashMap::new();
    invoke_player_host(&mut host, &mut variables, "RandomRecall", Vec::new());
    assert_eq!(
        serde_json::to_value(&*host.player).unwrap(),
        serde_json::to_value(&actor_before).unwrap(),
        "RandomRecall must not mutate the initiating player",
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
    assert_eq!(
        host.world_actions,
        [TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "有缘人".into(),
            destination_map: "召唤地".into(),
            destination_x: 800,
            destination_y: 900,
            interaction_id: "RandomRecall".into(),
            unavailable_message: "没有找到和你有缘分的人".into(),
            policy: TaskRemoteRecallPolicy::RandomFate {
                actor_gender: Gender::Male,
            },
        })],
    );

    let none = source_connections(
        1,
        vec![online_player("云峥", Gender::Male, "", "召唤地", 800, 900)],
    );
    host.online_players = Some(&none);
    host.world_actions.clear();
    invoke_player_host(&mut host, &mut variables, "RandomRecall", Vec::new());
    assert_eq!(host.effects.system_messages, ["没有找到和你有缘分的人"]);
    assert!(host.world_actions.is_empty());
}

#[test]
fn selected_random_recall_surface_is_exactly_the_source_event_script() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable && instruction.host_name == "RandomRecall" {
                assert_eq!(instruction.op, "host_call");
                assert!(instruction.arguments.is_empty());
                calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.raw.trim(),
                ));
            }
        }
    }
    assert_eq!(calls, [(r"\Task\活动\庞龙活动2.txt", 11, "RandomRecall()")]);
}

#[test]
fn recall_player_uses_the_source_task_string_and_rejection_order() {
    fn execute(
        actor_pk: u8,
        target_pk: u8,
        target: Option<crate::world::SourceOnlinePlayerSnapshot>,
        target_name: &str,
    ) -> (
        PlayerState,
        PlayerState,
        bool,
        TaskMutationEffects,
        Vec<TaskWorldAction>,
    ) {
        let mut actor_map = crate::world::MapInstance::new("召唤地".into());
        actor_map.pk_mode = actor_pk;
        let mut target_map = crate::world::MapInstance::new("远程地图".into());
        target_map.pk_mode = target_pk;
        let maps = HashMap::from([
            ("召唤地".into(), actor_map),
            ("远程地图".into(), target_map),
        ]);
        let players = target.into_iter().collect::<Vec<_>>();
        let online = source_connections(players.len(), players);
        let mut actor = PlayerState {
            name: "召唤者".into(),
            map: "召唤地".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        actor.task_strings.insert("Name".into(), target_name.into());
        let before = actor.clone();
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        host.source_script_name = Some(r"\Task\特殊道具\通灵召唤符.txt".into());
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "RecallPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let world_actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, world_actions)
    }

    let target = online_player(
        "被召唤者",
        xlqy3_shared::models::Gender::Female,
        "",
        "远程地图",
        2_048,
        2_080,
    );
    let (_, _, mutated, effects, actions) = execute(2, 0, Some(target.clone()), "被召唤者");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) = execute(0, 0, None, "被召唤者");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要召唤的角色不在线"]);
    assert!(actions.is_empty());

    let mut blocked_and_vending = target.clone();
    blocked_and_vending.on_sale = true;
    blocked_and_vending.punished = true;
    let (_, _, _, effects, actions) =
        execute(0, 2, Some(blocked_and_vending.clone()), "被召唤者");
    assert_eq!(effects.system_messages, ["对方所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (_, _, _, effects, actions) = execute(0, 0, Some(blocked_and_vending), "被召唤者");
    assert_eq!(effects.system_messages, ["不能召唤正在摆摊的角色"]);
    assert!(actions.is_empty());

    let mut punished = target.clone();
    punished.punished = true;
    let (_, _, _, effects, actions) = execute(0, 0, Some(punished), "被召唤者");
    assert_eq!(effects.system_messages, ["不能召唤正在流放的角色"]);
    assert!(actions.is_empty());

    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(target), "被召唤者");
    assert_eq!(
        serde_json::to_value(&actor).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "a named remote recall mutates only its target owner"
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert_eq!(
        actions,
        [TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "被召唤者".into(),
            destination_map: "召唤地".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: r"\Task\特殊道具\通灵召唤符.txt".into(),
            unavailable_message: "你要召唤的角色不在线".into(),
            policy: TaskRemoteRecallPolicy::NamedPlayer,
        })]
    );

    let self_target = online_player(
        "召唤者",
        xlqy3_shared::models::Gender::Male,
        "",
        "召唤地",
        1_024,
        1_056,
    );
    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(self_target), "召唤者");
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
    assert!(actions.is_empty());
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        (
            before.map.as_str(),
            before.x,
            before.y,
            before.move_direction,
            false,
        ),
    );
}

#[test]
fn production_named_recall_item_prompts_then_consumes_and_stages_the_target_owner() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let item_script = ir
        .script("task/物品/通灵召唤符.txt")
        .expect("named-recall item script");
    let client_script = ir
        .script("talk/主角/通灵召唤符.txt")
        .expect("named-recall client input");
    let server_script = ir
        .script("task/特殊道具/通灵召唤符.txt")
        .expect("named-recall server task");
    assert_eq!(
        (
            item_script.virtual_path.as_str(),
            client_script.virtual_path.as_str(),
            server_script.virtual_path.as_str(),
        ),
        (
            r"\Task\物品\通灵召唤符.txt",
            r"\Talk\主角\通灵召唤符.txt",
            r"\Task\特殊道具\通灵召唤符.txt",
        ),
    );
    assert!(item_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "UseItem"
            && instruction.arguments[0].integer() == Some(0)
    }));
    assert!(item_script.instructions.iter().any(|instruction| {
        instruction.source_line == 3
            && instruction.host_name == "RunScript"
            && instruction.normalized_target == "talk\\主角\\通灵召唤符.txt"
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "InputValue"
            && instruction.arguments[0].string() == Some("输入玩家名称")
            && instruction.arguments[1].integer() == Some(16)
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 8 && instruction.host_name == "SetTaskStr"
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RunTask"
            && instruction.normalized_target == "task\\特殊道具\\通灵召唤符.txt"
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 7
            && instruction.host_name == "TakeItem"
            && instruction.arguments[0].string() == Some("通灵召唤符")
            && instruction.arguments[1].integer() == Some(1)
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RecallPlayer"
            && instruction.arguments[0].variable() == Some("Name")
    }));

    let definition = items.definition("通灵召唤符").expect("named-recall item");
    assert_eq!(
        (
            definition.behavior.script_file.as_deref(),
            definition.behavior.client_use_mode,
            definition.behavior.duration_seconds,
        ),
        (Some(r"\task\物品\通灵召唤符.txt"), Some(0), 1),
    );

    let mut actor_map = crate::world::MapInstance::new("召唤地".into());
    actor_map.pk_mode = 0;
    let mut target_map = crate::world::MapInstance::new("远程地图".into());
    target_map.pk_mode = 1;
    let maps = HashMap::from([
        ("召唤地".into(), actor_map),
        ("远程地图".into(), target_map),
    ]);
    let online = source_connections(
        2,
        vec![
            online_player(
                "召唤者",
                xlqy3_shared::models::Gender::Male,
                "",
                "召唤地",
                1_024,
                1_056,
            ),
            online_player(
                "被召唤者",
                xlqy3_shared::models::Gender::Female,
                "",
                "远程地图",
                2_048,
                2_080,
            ),
        ],
    );
    let selected_item = items
        .new_slot("通灵召唤符", 1)
        .expect("production named-recall item");
    let mut actor = PlayerState {
        name: "召唤者".into(),
        map: "召唤地".into(),
        x: 1_024,
        y: 1_056,
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(selected_item.clone());
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item,
        script_file: item_script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(item_script, &actor, &intent).expect("item VM");
    let prompt = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                online_players: Some(&online),
                maps: Some(&maps),
                ..TaskRuntime::default()
            },
        )
        .expect("named-recall input prompt");
    let (interaction_id, node_id) = match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Input,
            text,
            input_max_bytes: 16,
            ..
        }) if text == "输入玩家名称" => (interaction_id, node_id),
        other => panic!("unexpected named-recall prompt: {other:#?}"),
    };
    assert!(!prompt.complete);
    assert!(!prompt.mutated);
    assert_eq!(
        actor.inventory.bag[0].as_ref().map(|item| item.quantity),
        Some(1),
    );

    let advance = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::SubmitInput,
            "",
            "被召唤者",
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                online_players: Some(&online),
                maps: Some(&maps),
                ..TaskRuntime::default()
            },
        )
        .expect("named-recall server handoff");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert!(actor.inventory.bag[0].is_none());
    assert_eq!(
        actor.task_strings.get("Name").map(String::as_str),
        Some("被召唤者"),
    );
    assert_eq!(advance.world_actions.len(), 2);
    assert_actor_effect(&advance.world_actions[0], "效果/升级/001");
    assert_eq!(
        advance.world_actions[1],
        TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "被召唤者".into(),
            destination_map: "召唤地".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: "通灵召唤符".into(),
            unavailable_message: "你要召唤的角色不在线".into(),
            policy: TaskRemoteRecallPolicy::NamedPlayer,
        }),
    );
}

#[test]
fn recall_red_player_uses_source_honor_punishment_and_map_order() {
    fn execute(
        actor_pk: u8,
        target_pk: u8,
        target: Option<crate::world::SourceOnlinePlayerSnapshot>,
        target_name: &str,
    ) -> (
        PlayerState,
        PlayerState,
        bool,
        TaskMutationEffects,
        Vec<TaskWorldAction>,
    ) {
        let mut actor_map = crate::world::MapInstance::new("召唤地".into());
        actor_map.pk_mode = actor_pk;
        let mut target_map = crate::world::MapInstance::new("远程地图".into());
        target_map.pk_mode = target_pk;
        let maps = HashMap::from([
            ("召唤地".into(), actor_map),
            ("远程地图".into(), target_map),
        ]);
        let mut actor = PlayerState {
            name: "召唤者".into(),
            map: "召唤地".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        if let Some(target) = target.as_ref().filter(|target| target.name == actor.name) {
            actor.honor = target.honor;
            actor.on_sale = target.on_sale;
            actor.source_flags[crate::source_flags::PUNISH] =
                if target.punished { 3_600 } else { 0 };
        }
        actor.task_strings.insert("Name".into(), target_name.into());
        let before = actor.clone();
        let online = source_connections(target.iter().count(), target.into_iter().collect());
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.online_players = Some(&online);
        host.source_script_name = Some(r"\Task\特殊道具\红名召唤符.txt".into());
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "RecallRedPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let world_actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, world_actions)
    }

    let mut target = online_player(
        "红名目标",
        xlqy3_shared::models::Gender::Female,
        "",
        "远程地图",
        2_048,
        2_080,
    );
    target.honor = crate::social::RED_NAME_VALUE;
    target.on_sale = true;

    let (_, _, mutated, effects, actions) = execute(2, 0, Some(target.clone()), "红名目标");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) = execute(0, 0, None, "红名目标");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要召唤的角色不在线"]);
    assert!(actions.is_empty());

    let mut white_punished_and_blocked = target.clone();
    white_punished_and_blocked.honor = crate::social::RED_NAME_VALUE - 1;
    white_punished_and_blocked.punished = true;
    let (_, _, _, effects, actions) =
        execute(0, 2, Some(white_punished_and_blocked), "红名目标");
    assert_eq!(effects.system_messages, ["不能召唤白名的角色"]);
    assert!(actions.is_empty());

    let mut punished_and_blocked = target.clone();
    punished_and_blocked.punished = true;
    let (_, _, _, effects, actions) = execute(0, 2, Some(punished_and_blocked), "红名目标");
    assert_eq!(effects.system_messages, ["不能召唤正在流放的角色"]);
    assert!(actions.is_empty());

    let (_, _, _, effects, actions) = execute(0, 2, Some(target.clone()), "红名目标");
    assert_eq!(effects.system_messages, ["对方所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(target), "红名目标");
    assert_eq!(
        serde_json::to_value(&actor).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "a remote red-name recall mutates only its target owner",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert_eq!(
        actions,
        [TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "红名目标".into(),
            destination_map: "召唤地".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: r"\Task\特殊道具\红名召唤符.txt".into(),
            unavailable_message: "你要召唤的角色不在线".into(),
            policy: TaskRemoteRecallPolicy::NamedRedPlayer,
        })],
    );

    let mut white_self = online_player(
        "召唤者",
        xlqy3_shared::models::Gender::Male,
        "",
        "召唤地",
        1_024,
        1_056,
    );
    white_self.honor = crate::social::RED_NAME_VALUE - 1;
    let (_, _, mutated, effects, actions) = execute(0, 0, Some(white_self), "召唤者");
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["不能召唤白名的角色"]);
    assert!(actions.is_empty());

    let mut red_self = online_player(
        "召唤者",
        xlqy3_shared::models::Gender::Male,
        "",
        "召唤地",
        1_024,
        1_056,
    );
    red_self.honor = crate::social::RED_NAME_VALUE;
    red_self.on_sale = true;
    let (actor, before, mutated, effects, actions) = execute(0, 0, Some(red_self), "召唤者");
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
    assert!(actions.is_empty());
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        (
            before.map.as_str(),
            before.x,
            before.y,
            before.move_direction,
            false,
        ),
    );
}

#[test]
fn selected_red_recall_surface_preserves_the_patch_client_handoff() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let item_script = ir
        .script("task/物品/红名召唤符.txt")
        .expect("red-recall item script");
    let server_script = ir
        .script("task/特殊道具/红名召唤符.txt")
        .expect("red-recall server task");
    let client_script = ir
        .script("talk/主角/红名召唤符.txt")
        .expect("selected red-recall patch client");
    assert_eq!(
        client_script.source.sha256,
        "9cd20f13acb3fc9cfbe15b34240b2c54b6851a3c39d34dc8da497f78064b1f1c"
    );
    assert!(client_script.source.path.contains("talk2.big::"));

    let handoff = item_script
        .instructions
        .iter()
        .find(|instruction| instruction.source_line == 3)
        .expect("red-recall client handoff");
    assert_eq!(handoff.op, "script_handoff");
    assert_eq!(handoff.host_name, "RunScript");
    assert_eq!(handoff.normalized_target, r"talk\主角\红名召唤符.txt");
    assert_eq!(handoff.resolution, "resolved");
    assert_eq!(
        handoff.resolved_sources.as_slice(),
        ["仙侣奇缘2_gbk_backup/talk2.big::\\Talk\\主角\\红名召唤符.txt"]
    );
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "InputValue"
            && instruction.arguments[0].string() == Some("输入玩家名称")
            && instruction.arguments[1].integer() == Some(16)
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RunTask"
            && instruction.normalized_target == r"task\特殊道具\红名召唤符.txt"
            && instruction.resolution == "resolved"
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 7
            && instruction.host_name == "TakeItem"
            && instruction.arguments[0].string() == Some("红名召唤符")
            && instruction.arguments[1].integer() == Some(1)
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "RecallRedPlayer"
            && instruction.arguments[0].variable() == Some("Name")
    }));

    let calls = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "RecallRedPlayer")
                    .then_some((
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.trim(),
                    ))
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [(
            r"\Task\特殊道具\红名召唤符.txt",
            9,
            "RecallRedPlayer($Name)",
        )],
    );

    let definition = items.definition("红名召唤符").expect("red-recall item");
    assert_eq!(
        (
            definition.behavior.script_file.as_deref(),
            definition.behavior.client_use_mode,
            definition.behavior.duration_seconds,
        ),
        (Some(r"\task\物品\红名召唤符.txt"), Some(0), 1),
    );

    let mut actor = PlayerState::default();
    actor.inventory.bag[0] = Some(
        items
            .new_slot("红名召唤符", 1)
            .expect("production red-recall item"),
    );
    let selected_item = actor.inventory.bag[0].clone().unwrap();
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 0,
        selected_item,
        script_file: item_script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut session =
        TaskDialogueSession::new_item_script(item_script, &actor, &intent).expect("item VM");
    let prompt = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("selected red-recall client input");
    let (interaction_id, node_id) = match prompt.message {
        Some(S2cMsg::DialogueNode {
            interaction_id,
            node_id,
            kind: DialogueNodeKind::Input,
            text,
            input_max_bytes: 16,
            ..
        }) if text == "输入玩家名称" => (interaction_id, node_id),
        other => panic!("unexpected red-recall input prompt: {other:#?}"),
    };
    assert!(!prompt.complete);
    assert!(!prompt.mutated);
    assert_eq!(session.item_was_consumed(), Some(false));
    assert_eq!(actor.inventory.bag[0].as_ref().unwrap().quantity, 1);

    let advance = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::SubmitInput,
            "",
            "",
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("empty red-recall input follows the selected Return path");
    assert!(advance.complete);
    assert!(!advance.mutated);
    assert!(advance.world_actions.is_empty());
    assert_eq!(session.item_was_consumed(), Some(false));
    assert_eq!(
        actor.inventory.bag[0]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("红名召唤符", 1)),
    );
}

#[test]
fn source_candle_consumes_then_yields_ghost_dialogue_and_spawn() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let objectives =
        crate::task_objectives::TaskObjectiveCatalogue::load(&data).expect("objectives");
    let crafting = crate::crafting::CraftingCatalogue::load(&data, &items).expect("crafting");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("portals");
    let passability = crate::passability::PassabilityMap::new();
    let script = ir
        .script(r"\Task\物品\凤烛.txt")
        .expect("source candle script");
    assert!(!ir.script_requires_character_catalogue(&script.virtual_path));
    assert!(ir.script_requires_character_catalogue("missing/item-script.txt"));
    assert!(ir
        .server_scripts
        .iter()
        .any(TaskDialogueSession::script_requires_character_catalogue));
    let mut actor = PlayerState {
        name: "点烛人".into(),
        map: "杭州城".into(),
        x: 10_528,
        y: 8_567,
        ..PlayerState::default()
    };
    actor.task_vars.insert("柳家大院".into(), 3);
    actor.task_state.source_logs.insert("柳家大院".into(), 1);
    actor.task_state.records.insert(
        "柳家大院".into(),
        xlqy3_shared::models::TaskLifecycleRecord {
            id: "柳家大院".into(),
            title: "柳家大院".into(),
            status: xlqy3_shared::models::TaskLifecycleStatus::Active,
            step: 1,
            cycle: 1,
            ..xlqy3_shared::models::TaskLifecycleRecord::default()
        },
    );
    actor.task_state.objectives.insert(
        "柳家大院/鬼魂".into(),
        xlqy3_shared::models::TaskObjectiveRecord {
            id: "柳家大院/鬼魂".into(),
            task_id: "柳家大院".into(),
            cycle: 1,
            step: 1,
            kind: xlqy3_shared::models::TaskObjectiveKind::Kill,
            target: "鬼魂".into(),
            required: 1,
            ..xlqy3_shared::models::TaskObjectiveRecord::default()
        },
    );
    actor.task_state.source_kill_counts.insert("鬼魂".into(), 0);
    actor.inventory.bag[11] = Some(items.new_slot("凤烛", 1).expect("source candle"));
    let intent = crate::inventory::ItemScriptUse {
        container: ItemContainer::Bag,
        slot: 11,
        selected_item: actor.inventory.bag[11].clone().unwrap(),
        script_file: script.virtual_path.clone(),
        delay_ticks: 0,
    };
    let mut maps = HashMap::new();
    maps.insert(
        "杭州城".into(),
        crate::world::MapInstance::new("杭州城".into()),
    );
    let mut session =
        TaskDialogueSession::new_item_script(script, &actor, &intent).expect("candle VM");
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
            &source_connections(1, vec![]),
            &maps,
            &portals,
            &passability,
            &mut drops,
            &crate::flowers::SourceFlowerCatalogue::default(),
            &mut rewards,
        )
        .expect("source candle activation");

    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode { ref text, .. })
            if text == "点燃柳叔交给自己的蜡烛，只觉得突然一阵阴风吹起。不由得打了一个寒颤"
    ));
    assert!(advance.mutated);
    assert_eq!(session.item_was_consumed(), Some(true));
    assert!(actor.inventory.bag[11].is_none());
    assert!(advance.world_actions.iter().any(|action| matches!(
        action,
        TaskWorldAction::Spawn(intent)
            if intent.npc_name == "鬼魂"
                && matches!(
                    intent.location,
                    crate::death_scripts::SourceSpawnLocation::FixedMap {
                        ref map_id,
                        x: 10_840,
                        y: 8_383,
                    } if map_id == "杭州城"
                )
    )));
}

#[test]
fn recall_team_member_uses_source_leader_region_and_roster_order() {
    fn execute(
        actor_pk: u8,
        party: Option<crate::party::SourcePartySnapshot>,
    ) -> (
        PlayerState,
        PlayerState,
        bool,
        TaskMutationEffects,
        Vec<TaskWorldAction>,
    ) {
        let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
        let portals =
            crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
        let mut actor_map = crate::world::MapInstance::new("杭州城".into());
        actor_map.pk_mode = actor_pk;
        let mut blocked_member_map = crate::world::MapInstance::new("仙霞岭".into());
        blocked_member_map.pk_mode = 2;
        let maps = HashMap::from([
            ("杭州城".into(), actor_map),
            ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
            ("仙霞岭".into(), blocked_member_map),
            (
                "江陵府".into(),
                crate::world::MapInstance::new("江陵府".into()),
            ),
        ]);
        let mut first = online_player(
            "同区甲",
            xlqy3_shared::models::Gender::Female,
            "",
            "太湖",
            2_048,
            2_080,
        );
        first.on_sale = true;
        first.punished = true;
        let second = online_player(
            "同区乙",
            xlqy3_shared::models::Gender::Male,
            "",
            "仙霞岭",
            3_072,
            3_104,
        );
        let cross_region = online_player(
            "跨区成员",
            xlqy3_shared::models::Gender::Female,
            "",
            "江陵府",
            4_096,
            4_128,
        );
        // Deliberately differ from roster order: the source host traverses
        // `m_Member`, not the global online-player list.
        let mut online = source_connections(4, vec![second, cross_region, first]);
        online.parties = party.into_iter().collect();

        let mut actor = PlayerState {
            name: "队长".into(),
            map: "杭州城".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        let before = actor.clone();
        let mut host = PlayerTaskHost::new(&mut actor);
        host.maps = Some(&maps);
        host.portals = Some(&portals);
        host.online_players = Some(&online);
        host.source_script_name = Some(r"\Task\物品\组队召唤符.txt".into());
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "RecallTeamMember",
            Vec::new(),
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let world_actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, world_actions)
    }

    let (_, _, mutated, effects, actions) = execute(0, None);
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你没有组队"]);
    assert!(actions.is_empty());

    let roster = vec![
        "队长".into(),
        "同区甲".into(),
        "离线成员".into(),
        "跨区成员".into(),
        "同区乙".into(),
    ];
    let (_, _, mutated, effects, actions) = execute(
        0,
        Some(crate::party::SourcePartySnapshot {
            id: "party/source-team".into(),
            leader: "其他队长".into(),
            members: roster.clone(),
        }),
    );
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你不是队长"]);
    assert!(actions.is_empty());

    let leader_party = crate::party::SourcePartySnapshot {
        id: "party/source-team".into(),
        leader: "队长".into(),
        members: roster,
    };
    let (_, _, mutated, effects, actions) = execute(2, Some(leader_party.clone()));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你所在的地图不能召唤"]);
    assert!(actions.is_empty());

    let (actor, before, mutated, effects, actions) = execute(0, Some(leader_party));
    assert_eq!(
        serde_json::to_value(&actor).unwrap(),
        serde_json::to_value(&before).unwrap(),
        "team recall mutates only eligible member owners",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert_eq!(
        actions,
        [
            TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
                target_name: "同区甲".into(),
                destination_map: "杭州城".into(),
                destination_x: 1_024,
                destination_y: 1_056,
                interaction_id: r"\Task\物品\组队召唤符.txt".into(),
                unavailable_message: String::new(),
                policy: TaskRemoteRecallPolicy::TeamMember {
                    party_id: "party/source-team".into(),
                },
            }),
            TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
                target_name: "同区乙".into(),
                destination_map: "杭州城".into(),
                destination_x: 1_024,
                destination_y: 1_056,
                interaction_id: r"\Task\物品\组队召唤符.txt".into(),
                unavailable_message: String::new(),
                policy: TaskRemoteRecallPolicy::TeamMember {
                    party_id: "party/source-team".into(),
                },
            }),
        ],
        "offline, self, and cross-region roster entries are silent skips; \
         member PK, vending, and punishment do not filter",
    );
}

#[test]
fn selected_team_recall_item_consumes_and_stages_the_source_roster() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let script = ir
        .script("task/物品/组队召唤符.txt")
        .expect("team-recall item script");
    assert_eq!(script.virtual_path, r"\Task\物品\组队召唤符.txt");
    assert!(script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "AddEffect"
            && instruction.arguments[0].string() == Some(r"\Skill\效果\升级\001.txt")
    }));
    assert!(script.instructions.iter().any(|instruction| {
        instruction.source_line == 3
            && instruction.host_name == "RecallTeamMember"
            && instruction.arguments.is_empty()
    }));
    let calls = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "RecallTeamMember")
                    .then_some((
                        script.virtual_path.as_str(),
                        instruction.source_line,
                        instruction.raw.trim(),
                    ))
            })
        })
        .collect::<Vec<_>>();
    assert_eq!(
        calls,
        [(r"\Task\物品\组队召唤符.txt", 3, "RecallTeamMember()")],
    );

    let definition = items.definition("组队召唤符").expect("team-recall item");
    assert_eq!(
        (
            definition.behavior.script_file.as_deref(),
            definition.behavior.client_use_mode,
            definition.behavior.duration_seconds,
        ),
        (Some(r"\task\物品\组队召唤符.txt"), Some(1), 1),
    );

    let maps = HashMap::from([
        (
            "杭州城".into(),
            crate::world::MapInstance::new("杭州城".into()),
        ),
        ("太湖".into(), crate::world::MapInstance::new("太湖".into())),
    ]);
    let mut online = source_connections(
        2,
        vec![online_player(
            "队员",
            xlqy3_shared::models::Gender::Female,
            "",
            "太湖",
            2_048,
            2_080,
        )],
    );
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/production-team".into(),
        leader: "队长".into(),
        members: vec!["队长".into(), "队员".into()],
    });

    let selected_item = items
        .new_slot("组队召唤符", 2)
        .expect("production team-recall item");
    let mut actor = PlayerState {
        name: "队长".into(),
        map: "杭州城".into(),
        x: 1_024,
        y: 1_056,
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
    let mut session =
        TaskDialogueSession::new_item_script(script, &actor, &intent).expect("item VM");
    let advance = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                ir: Some(&ir),
                online_players: Some(&online),
                maps: Some(&maps),
                portals: Some(&portals),
                skills: Some(&skills),
                ..TaskRuntime::default()
            },
        )
        .expect("source team-recall item");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert_eq!(session.item_was_consumed(), Some(true));
    assert_eq!(
        actor.inventory.bag[0]
            .as_ref()
            .map(|item| (item.name.as_str(), item.quantity)),
        Some(("组队召唤符", 1)),
    );
    assert_eq!(advance.world_actions.len(), 2);
    assert_actor_effect(&advance.world_actions[0], "效果/升级/001");
    assert_eq!(
        advance.world_actions[1],
        TaskWorldAction::RemoteRecall(TaskRemoteRecallIntent {
            target_name: "队员".into(),
            destination_map: "杭州城".into(),
            destination_x: 1_024,
            destination_y: 1_056,
            interaction_id: "组队召唤符".into(),
            unavailable_message: String::new(),
            policy: TaskRemoteRecallPolicy::TeamMember {
                party_id: "party/production-team".into(),
            },
        }),
    );
}

#[test]
fn selected_actor_only_shared_teleport_surface_and_item_consumption_are_exact() {
    use xlqy3_shared::models::Gender;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut calls = Vec::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.source_vm_reachable
                && matches!(instruction.host_name.as_str(), "BothFly" | "RandomTransmit")
            {
                assert_eq!(instruction.op, "host_call");
                assert!(instruction.arguments.is_empty());
                calls.push((
                    script.virtual_path.as_str(),
                    instruction.source_line,
                    instruction.host_name.as_str(),
                    instruction.raw.trim(),
                ));
            }
        }
    }
    assert_eq!(
        calls,
        [
            (
                r"\Task\杭州城\一线牵.txt",
                18,
                "RandomTransmit",
                "RandomTransmit()",
            ),
            (
                r"\Task\活动\庞龙活动1.txt",
                9,
                "RandomTransmit",
                "RandomTransmit()",
            ),
            (r"\Task\物品\仙侣定情戒.txt", 3, "BothFly", "BothFly();",),
            (r"\Task\物品\比翼双飞卷轴.txt", 3, "BothFly", "BothFly();",),
            (r"\Task\物品\比翼双飞符.txt", 3, "BothFly", "BothFly();",),
            (r"\Task\物品\连理相依符.txt", 3, "BothFly", "BothFly();",),
        ],
    );

    let maps = HashMap::from([
        ("起点".into(), crate::world::MapInstance::new("起点".into())),
        ("远方".into(), crate::world::MapInstance::new("远方".into())),
    ]);
    let online = source_connections(
        2,
        vec![
            online_player("云峥", Gender::Male, "青岚", "起点", 1_000, 2_000),
            online_player("青岚", Gender::Female, "云峥", "远方", 7_104, 8_208),
        ],
    );
    for (item_name, consumed) in [
        ("仙侣定情戒", false),
        ("比翼双飞卷轴", false),
        ("比翼双飞符", true),
        ("连理相依符", true),
    ] {
        let script = ir
            .script(&format!("task/物品/{item_name}.txt"))
            .unwrap_or_else(|| panic!("source item script {item_name}"));
        let selected_item = items
            .new_slot(item_name, 1)
            .unwrap_or_else(|_| panic!("source item {item_name}"));
        let mut player = PlayerState {
            name: "云峥".into(),
            gender: Gender::Male,
            partner: "青岚".into(),
            map: "起点".into(),
            x: 1_000,
            y: 2_000,
            move_direction: 5,
            move_running: true,
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session = TaskDialogueSession::new_item_script(script, &player, &intent)
            .expect("partner item session");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    ir: Some(&ir),
                    online_players: Some(&online),
                    maps: Some(&maps),
                    skills: Some(&skills),
                    ..TaskRuntime::default()
                },
            )
            .expect("source partner teleport item");
        assert!(advance.complete);
        assert!(advance.effects.travel_changed);
        assert_eq!(session.item_was_consumed(), Some(consumed), "{item_name}");
        assert_eq!(player.inventory.bag[0].is_none(), consumed, "{item_name}");
        assert_eq!(
            (
                player.map.as_str(),
                player.x,
                player.y,
                player.move_direction,
                player.move_running,
            ),
            ("远方", 7_104, 8_208, 5, false),
            "{item_name}",
        );
    }
}

#[test]
fn script_promoted_artifact_keeps_the_scripted_quality_and_bits() {
    // Arrange: 提升神器 scripts call SetItemClass(4) on the craft item.
    // The 满buff policy is gone (decision 22): the source values stand.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let item = items
        .new_task_reward_slot("启缘钻戒", 3, 1, 1 << 20, true, 0)
        .expect("source ring");
    let mut player = PlayerState::default();
    player.inventory.craft[0] = Some(item);
    let (mut variables, mut strings) = (HashMap::new(), HashMap::new());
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

    // Act
    for (name, value) in [("SetItemClass", 4), ("SetItemQuality", 1)] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("integer", "", serde_json::json!(value))],
        );
    }
    drop(host);

    // Assert
    let item = player.inventory.craft[0].as_ref().unwrap();
    assert_eq!((item.item_class, item.quality), (4, 1));
    assert_eq!(item.appearance_flags, 1 << 20);
}

#[test]
fn source_combination_item_hosts_use_the_first_occupied_source_slot() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut item = items.new_slot("古铜甲", 1).expect("source equipment");
    item.enchant = 5;
    let mut player = PlayerState::default();
    player.inventory.craft[7] = Some(item);
    let mut variables = HashMap::new();
    let mut strings = HashMap::new();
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

    for (name, value) in [
        ("SetItemClass", 3),
        ("SetItemQuality", 4),
        ("SetItemMaster", 1),
        ("AddItemAppe", 16),
        ("SetItemWuXing", 1),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("integer", "", serde_json::json!(value))],
        );
    }
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "SetItemName",
        vec![argument(
            "string",
            "泣鬼封魔刀",
            serde_json::json!("泣鬼封魔刀"),
        )],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "TurnItemWuXing",
        Vec::new(),
    );
    for (name, target) in [
        ("GetCombItemNum", "count"),
        ("GetCombItemKind", "kind"),
        ("GetItemClass", "class"),
        ("GetItemQuality", "quality"),
        ("GetItemMaster", "master"),
        ("GetItemStar", "star"),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetItemAppe",
        vec![
            argument("variable", "appearance", serde_json::Value::Null),
            argument("integer", "", serde_json::json!(16)),
        ],
    );
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetItemName",
        vec![argument("variable", "item_name", serde_json::Value::Null)],
    );

    let item = source_comb_item(host.player).expect("combination item");
    assert_eq!(strings["item_name"], "泣鬼封魔刀");
    assert_eq!(variables["count"], 1);
    assert_eq!(variables["kind"], 6);
    assert_eq!(variables["class"], 3);
    assert_eq!(variables["quality"], 4);
    assert_eq!(variables["master"], 1);
    assert_eq!(variables["star"], 5);
    assert_eq!(variables["appearance"], 1);
    assert_ne!(item.appearance_flags & 16, 0);
    assert_eq!(item.wear_max, 319);
    assert_eq!(
        item.wu_xing,
        xlqy3_shared::wu_xing::WuXing::Fire,
        "source TurnWuXing maps 金 to 火"
    );
    assert!(host.mutated);
    assert!(host.effects.inventory_changed);

    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "SetItemName",
        vec![argument("string", "止血散", serde_json::json!("止血散"))],
    );
    let item = source_comb_item(host.player).expect("renamed combination item");
    assert_eq!(item.kind, 11);
    assert_eq!((item.item_class, item.quality), (0, 0));
    assert_eq!(item.appearance_flags, 0);
    assert_eq!(item.wu_xing, xlqy3_shared::wu_xing::WuXing::None);
    assert_eq!(item.wear_max, 0);
}

#[test]
fn empty_source_combination_queries_preserve_the_windows_defaults() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::from([("kind".into(), 77), ("master".into(), 88)]);
    let mut strings = HashMap::from([("name".into(), "旧值".into())]);
    let mut host = PlayerTaskHost::new(&mut player);
    for (name, target) in [
        ("GetCombItemKind", "kind"),
        ("GetItemMaster", "master"),
        ("GetItemClass", "class"),
        ("GetItemQuality", "quality"),
        ("GetItemStar", "star"),
    ] {
        invoke_player_host_with_strings(
            &mut host,
            &mut variables,
            &mut strings,
            name,
            vec![argument("variable", target, serde_json::Value::Null)],
        );
    }
    invoke_player_host_with_strings(
        &mut host,
        &mut variables,
        &mut strings,
        "GetItemName",
        vec![argument("variable", "name", serde_json::Value::Null)],
    );

    assert_eq!(variables["kind"], 77);
    assert_eq!(variables["master"], 88);
    assert_eq!(variables["class"], 0);
    assert_eq!(variables["quality"], 0);
    assert_eq!(variables["star"], 0);
    assert_eq!(strings["name"], "");
    assert!(!host.mutated);
}

#[test]
fn source_npc_queries_use_world_ranges_state_map_order_and_scanner() {
    use xlqy3_shared::models::EntityState;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(portals.resolve_source_map_name("杭州城"), Some("杭州城"));
    assert_eq!(portals.resolve_source_map_name(""), None);

    let mut hangzhou = crate::world::MapInstance::new("杭州城".into());
    hangzhou
        .npcs
        .push(task_test_npc("近处", 1_255, 1_127, EntityState::Stand));
    hangzhou
        .npcs
        .push(task_test_npc("横边界", 1_256, 1_000, EntityState::Stand));
    hangzhou
        .npcs
        .push(task_test_npc("纵边界", 1_000, 1_128, EntityState::Stand));
    hangzhou
        .npcs
        .push(task_test_npc("死者", 1_001, 1_001, EntityState::Dead));
    let mut taihu = crate::world::MapInstance::new("太湖".into());
    taihu
        .npcs
        .push(task_test_npc("火融兽", 8_000, 8_000, EntityState::Dead));
    let maps = HashMap::from([("杭州城".into(), hangzhou), ("太湖".into(), taihu)]);

    let mut player = PlayerState {
        name: "青岚".into(),
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        ..PlayerState::default()
    };
    let mut variables = HashMap::from([("cy".into(), 9)]);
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

    for (name, target, expected) in [
        ("近处", "near", 1),
        ("横边界", "x_boundary", 0),
        ("纵边界", "y_boundary", 0),
        ("死者", "dead_near", 0),
        ("近處", "case_sensitive", 0),
    ] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "GetNpcNum",
            vec![
                argument("string", name, serde_json::json!(name)),
                argument("variable", target, serde_json::Value::Null),
            ],
        );
        assert_eq!(variables[target], expected, "near query for {name}");
    }

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpc",
        vec![
            argument("string", "死者", serde_json::json!("死者")),
            argument("variable", "dead_on_map", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetMapNpc",
        vec![
            argument("string", "太湖", serde_json::json!("太湖")),
            argument("string", "火融兽", serde_json::json!("火融兽")),
            argument("variable", "remote_dead", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetMapNpc",
        vec![
            argument("string", "杭州城", serde_json::json!("杭州城")),
            argument("string", "近处", serde_json::json!("近处")),
            argument("variable", "exact_map", serde_json::Value::Null),
        ],
    );
    assert_eq!(variables["dead_on_map"], 1);
    assert_eq!(variables["remote_dead"], 1);
    assert_eq!(variables["exact_map"], 1);

    // The staged overlay retains source-immediate observations even though
    // public entity changes wait for the owning character commit.
    invoke_player_host(
        &mut host,
        &mut variables,
        "DeleteNpc",
        vec![argument("string", "近处", serde_json::json!("近处"))],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpcNum",
        vec![
            argument("string", "近处", serde_json::json!("近处")),
            argument("variable", "after_delete", serde_json::Value::Null),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddPosNpc",
        vec![
            argument("string", "近处", serde_json::json!("近处")),
            argument("integer", "1001", serde_json::json!(1001)),
            argument("integer", "1001", serde_json::json!(1001)),
        ],
    );
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpcNum",
        vec![
            argument("string", "近处", serde_json::json!("近处")),
            argument("variable", "after_spawn", serde_json::Value::Null),
        ],
    );
    assert_eq!(variables["after_delete"], 0);
    assert_eq!(variables["after_spawn"], 1);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetNpcNum",
        vec![
            argument("raw", "月老", serde_json::Value::Null),
            argument("variable", "cy", serde_json::Value::Null),
        ],
    );
    assert_eq!(variables["cy"], 9, "cursor exhaustion leaves $cy untouched");
    assert_eq!(variables[""], 0, "source writes the empty variable name");
    assert!(!host.mutated);
}

#[test]
fn check_npc_pos_uses_first_exact_display_name_and_strict_client_rectangle() {
    use xlqy3_shared::models::EntityState;

    let execute = |npcs: Vec<xlqy3_shared::models::NpcInstance>| {
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.npcs = npcs;
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            ..PlayerState::default()
        };
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut player);
        host.maps = Some(&maps);
        invoke_player_host(
            &mut host,
            &mut variables,
            "CheckNpcPos",
            vec![
                argument("string", "钟步庭", serde_json::json!("钟步庭")),
                argument("variable", "near", serde_json::Value::Null),
            ],
        );
        (
            variables["near"],
            host.mutated,
            std::mem::take(&mut host.effects),
            std::mem::take(&mut host.world_actions),
        )
    };

    let (value, mutated, effects, actions) = execute(vec![
        task_test_npc("钟步庭", 1_800, 1_000, EntityState::Stand),
        task_test_npc("钟步庭", 1_001, 1_001, EntityState::Stand),
    ]);
    assert_eq!(
        value, 0,
        "the x=800 first match fails and later duplicates are not searched",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert!(actions.is_empty());

    let (value, mutated, effects, actions) = execute(vec![task_test_npc(
        "钟步庭",
        1_799,
        1_599,
        EntityState::Dead,
    )]);
    assert_eq!(
        value, 1,
        "the client query ignores death state inside the strict rectangle",
    );
    assert!(!mutated);
    assert_eq!(effects, TaskMutationEffects::default());
    assert!(actions.is_empty());

    let (value, _, _, _) = execute(vec![task_test_npc(
        "钟步庭",
        1_799,
        1_600,
        EntityState::Stand,
    )]);
    assert_eq!(value, 0, "the y=600 edge is outside the source rectangle");

    let (value, _, _, _) = execute(vec![task_test_npc(
        "钟步修",
        1_001,
        1_001,
        EntityState::Stand,
    )]);
    assert_eq!(value, 0, "display-name comparison is exact");
}

#[test]
fn selected_check_npc_pos_query_drives_the_real_zhong_buting_script_gate() {
    use xlqy3_shared::models::EntityState;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let script = ir
        .script("talk/杭州城/钟步庭.txt")
        .expect("selected Zhong Buting script");
    let execute = |x: u16, y: u16, state: EntityState| {
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.npcs.push(task_test_npc("钟步庭", x, y, state));
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            ..PlayerState::default()
        };
        let checkpoint = serde_json::to_value(&player).unwrap();
        let mut session = TaskDialogueSession::new(script, "钟步庭".into(), &player)
            .expect("selected CheckNpcPos dialogue");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    ir: Some(&ir),
                    maps: Some(&maps),
                    ..TaskRuntime::default()
                },
            )
            .expect("execute selected CheckNpcPos gate");
        assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);
        assert!(!advance.mutated);
        assert_eq!(advance.effects, TaskMutationEffects::default());
        assert!(advance.world_actions.is_empty());
        advance
    };

    let far = execute(1_800, 1_000, EntityState::Stand);
    assert!(far.complete);
    assert!(matches!(
        far.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::End,
            ..
        })
    ));

    let near_dead = execute(1_799, 1_599, EntityState::Dead);
    assert!(!near_dead.complete);
    assert!(matches!(
        near_dead.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ref speaker,
            ref text,
            ..
        }) if speaker == "钟步庭" && text.starts_with("我是钟步庭")
    ));
}

#[test]
fn selected_check_npc_pos_surface_pins_client_source_and_four_calls() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let client_functions =
        std::fs::read_to_string(repository.join("originalxlqy2/GameClient/Src/Function.cpp"))
            .expect("selected Windows client task-host implementation");
    let start = client_functions
        .find("BOOL GmFuncCheckNpcPos()")
        .expect("source CheckNpcPos client host");
    let end = client_functions[start..]
        .find("//---------------------------------------------------------------------------")
        .map(|offset| start + offset)
        .expect("source CheckNpcPos client host boundary");
    let body = &client_functions[start..end];
    let ordered = [
        "GpScript->GetParamStr(Name, 39);",
        "GpScript->GetParamVar(Var);",
        "GpMap->m_NpcList.FindDispName(Name)",
        "abs(Npc->m_X - GpSpc->m_X) < 800",
        "abs(Npc->m_Y - GpSpc->m_Y) < 600",
        "GpScript->m_VarList.SetInteger(Var, 1);",
        "return TRUE;",
        "GpScript->m_VarList.SetInteger(Var, 0);",
    ]
    .map(|needle| body.find(needle).expect("source CheckNpcPos step"));
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "CheckNpcPos order diverged from the selected Windows client",
    );

    let object_lists =
        std::fs::read_to_string(repository.join("originalxlqy2/blade2/src/KmObjList.cpp"))
            .expect("selected Windows object-list implementation");
    let find_start = object_lists
        .find("KmObj* KmObjList::FindDispName(char* Name)")
        .expect("source display-name lookup");
    let find_end = object_lists[find_start..]
        .find("//*****************************************************************************")
        .map(|offset| find_start + offset)
        .expect("source display-name lookup boundary");
    let find_body = &object_lists[find_start..find_end];
    let find_order = [
        "KmObj* Obj = (KmObj*)GetHead();",
        "while (Obj)",
        "strcmp(Obj->m_DispName, Name) == 0",
        "break;",
        "Obj = (KmObj*)Obj->GetNext();",
        "return Obj;",
    ]
    .map(|needle| {
        find_body
            .find(needle)
            .expect("source first display-name lookup step")
    });
    assert!(
        find_order.windows(2).all(|pair| pair[0] < pair[1]),
        "FindDispName no longer returns the first source-list match",
    );

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut calls = ir
        .client_scripts
        .iter()
        .chain(&ir.server_scripts)
        .flat_map(|script| {
            script.instructions.iter().filter_map(|instruction| {
                (instruction.source_vm_reachable && instruction.host_name == "CheckNpcPos")
                    .then(|| {
                        (
                            script.virtual_path.as_str(),
                            instruction.source_line,
                            instruction.raw.trim(),
                            instruction.arguments[0].string(),
                            instruction.arguments[1].variable(),
                        )
                    })
            })
        })
        .collect::<Vec<_>>();
    calls.sort_unstable();
    assert_eq!(
        calls,
        [
            (
                r"\Talk\杭州城\工作二.txt",
                3,
                r#"CheckNpcPos("钟步庭",$aa)"#,
                Some("钟步庭"),
                Some("aa"),
            ),
            (
                r"\Talk\杭州城\钟步庭.txt",
                3,
                r#"CheckNpcPos("钟步庭",$aa)"#,
                Some("钟步庭"),
                Some("aa"),
            ),
            (
                r"\Talk\江陵府\工作二.txt",
                3,
                r#"CheckNpcPos("钟步修",$aa)"#,
                Some("钟步修"),
                Some("aa"),
            ),
            (
                r"\Talk\江陵府\钟步修.txt",
                3,
                r#"CheckNpcPos("钟步修",$aa)"#,
                Some("钟步修"),
                Some("aa"),
            ),
        ],
    );
}

#[test]
fn task_dialogue_adapter_fields_retain_selected_capped_cp936_results() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");

    let panglong_script = ir
        .script("talk/杭州城/庞龙.txt")
        .expect("selected 庞龙 client script");
    assert_eq!(
        panglong_script.source.sha256,
        "a0c323ef6ea6cfb7722b74eaa4a1aa14f2f075683a649c8c0774dc1a3b31b6ac"
    );
    assert!(panglong_script.source.path.contains("talk2.big::"));
    let panglong = panglong_script
        .instructions
        .iter()
        .find(|instruction| instruction.op == "dialogue" && instruction.source_line == 10)
        .expect("selected patched 庞龙 Talk");
    assert_eq!(
        panglong.text,
        panglong.arguments[2]
            .string()
            .expect("lossless generic 庞龙 text argument"),
        "the selected patch replaces the oversized base dialogue"
    );
    assert_eq!(encoding_rs::GBK.encode(&panglong.text).0.len(), 262);

    let libaozheng = ir
        .script("talk/武夷山秘道/李保正.txt")
        .expect("selected 李保正 client script")
        .instructions
        .iter()
        .find(|instruction| instruction.op == "dialogue" && instruction.source_line == 123)
        .expect("selected 李保正 cursor-drift Talk");
    assert_eq!(
        libaozheng.speaker,
        "我们的兄弟在这里浴血奋战,他们的家人都很担心，希望"
    );
    assert_eq!(libaozheng.text, ")");
}

fn fade_fixture(runtime: &str, host_name: &str, trailing_dialogue: bool) -> IrScript {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut fade = row("host_call", 2);
    fade.host_name = host_name.into();
    let mut instructions = vec![proc, fade];
    if trailing_dialogue {
        let mut dialogue = row("dialogue", 3);
        dialogue.id = format!("after-{host_name}");
        dialogue.speaker = "渐变测试".into();
        dialogue.text = "画面转换完成".into();
        instructions.push(dialogue);
    }
    instructions.push(row("end_proc", 4));
    let mut script = fixture_script(instructions);
    script.runtime = runtime.into();
    script
}

#[test]
fn task_screen_fade_suspends_client_vm_until_capability_and_exact_deadline() {
    let script = fade_fixture("client", "FadeOut", true);
    let mut player = PlayerState::default();
    let checkpoint = serde_json::to_value(&player).unwrap();
    let mut session = TaskDialogueSession::new(&script, "fade/test".into(), &player).unwrap();

    let before = Instant::now();
    let suspended = session.start(&mut player).expect("start full FadeOut");
    let after = Instant::now();
    let (interaction_id, fade_id, deadline) = {
        let pending = session
            .pending_screen_fade
            .as_ref()
            .expect("pending screen-fade capability");
        assert_eq!(pending.from_level, 32);
        assert_eq!(pending.target_level, 0);
        assert!(!pending.acknowledged);
        (
            pending.interaction_id.clone(),
            pending.fade_id.clone(),
            pending.deadline,
        )
    };
    assert!(deadline >= before + Duration::from_millis(1_240));
    assert!(deadline <= after + Duration::from_millis(1_240));
    assert!(matches!(
        suspended.message,
        Some(S2cMsg::ScreenFade {
            from_level: 32,
            target_level: 0,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
            ..
        })
    ));
    assert!(suspended.presentation_messages.is_empty());
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);

    let wrong = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            "forged-fade",
            &mut player,
            TaskRuntime::default(),
            deadline,
        )
        .expect_err("forged capability must be rejected");
    assert!(wrong
        .to_string()
        .contains("screen-fade completion capability mismatch"));

    let early = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            deadline - Duration::from_millis(1),
        )
        .expect("record early matching completion");
    assert!(matches!(early, ScreenFadeCompletion::Waiting));
    assert_eq!(session.screen_fade_deadline(), Some(deadline));

    let duplicate_early = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            deadline - Duration::from_millis(1),
        )
        .expect("repeat early completion is idempotent");
    assert!(matches!(duplicate_early, ScreenFadeCompletion::Waiting));

    let continued = session
        .resume_screen_fade_inner(&mut player, TaskRuntime::default(), deadline)
        .expect("resume at exact source continuation deadline");
    assert!(matches!(
        continued.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ref text,
            ..
        }) if text == "画面转换完成"
    ));
    assert!(session.pending_screen_fade.is_none());
    assert_eq!(session.connection_screen_fade().level_at(deadline), 0);

    let duplicate = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_id,
            &mut player,
            TaskRuntime::default(),
            deadline,
        )
        .expect("completed capability is idempotent");
    assert!(matches!(duplicate, ScreenFadeCompletion::Duplicate));
    assert_eq!(serde_json::to_value(&player).unwrap(), checkpoint);
}

#[test]
fn task_screen_fade_uses_partial_distance_endpoint_noops_and_server_noops() {
    let fade_out = fade_fixture("client", "FadeOut", true);
    let mut player = PlayerState::default();
    let mut partial =
        TaskDialogueSession::new(&fade_out, "fade/partial".into(), &player).unwrap();
    partial.apply_connection_screen_fade(&SourceScreenFadeState::from_level(12).unwrap());
    let before = Instant::now();
    let advance = partial.start(&mut player).expect("start partial FadeOut");
    let after = Instant::now();
    let pending = partial.pending_screen_fade.as_ref().unwrap();
    assert_eq!((pending.from_level, pending.target_level), (12, 0));
    assert!(pending.deadline >= before + Duration::from_millis(440));
    assert!(pending.deadline <= after + Duration::from_millis(440));
    assert!(matches!(advance.message, Some(S2cMsg::ScreenFade { .. })));

    let fade_in = fade_fixture("client", "FadeIn", true);
    let mut endpoint =
        TaskDialogueSession::new(&fade_in, "fade/endpoint".into(), &player).unwrap();
    let advance = endpoint
        .start(&mut player)
        .expect("FadeIn at level 32 is a same-run no-op");
    assert!(endpoint.pending_screen_fade.is_none());
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ..
        })
    ));

    let server_fade = fade_fixture("server", "FadeOut", true);
    let mut server =
        TaskDialogueSession::new(&server_fade, "fade/server".into(), &player).unwrap();
    let advance = server
        .start(&mut player)
        .expect("selected server fade is an immediate compatibility no-op");
    assert!(server.pending_screen_fade.is_none());
    assert!(matches!(
        advance.message,
        Some(S2cMsg::DialogueNode {
            kind: DialogueNodeKind::Line,
            ..
        })
    ));
}

#[test]
fn task_screen_fade_holds_dark_dialogue_then_runs_explicit_fade_in() {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut fade_out = row("host_call", 2);
    fade_out.host_name = "FadeOut".into();
    let mut dialogue = row("dialogue", 3);
    dialogue.id = "dark-dialogue".into();
    dialogue.speaker = "记忆".into();
    dialogue.text = "黑暗中的对白".into();
    let mut fade_in = row("host_call", 4);
    fade_in.host_name = "FadeIn".into();
    let script = fixture_script(vec![proc, fade_out, dialogue, fade_in, row("end_proc", 5)]);
    let mut player = PlayerState::default();
    let mut session =
        TaskDialogueSession::new(&script, "fade/dialogue".into(), &player).unwrap();

    let first = session.start(&mut player).expect("start paired FadeOut");
    let (interaction_id, fade_out_id) = match first.message {
        Some(S2cMsg::ScreenFade {
            interaction_id,
            fade_id,
            ..
        }) => (interaction_id, fade_id),
        other => panic!("unexpected paired FadeOut: {other:#?}"),
    };
    session.pending_screen_fade.as_mut().unwrap().deadline = Instant::now();
    let faded = session
        .acknowledge_screen_fade_inner(
            &interaction_id,
            &fade_out_id,
            &mut player,
            TaskRuntime::default(),
            Instant::now(),
        )
        .expect("finish paired FadeOut");
    let ScreenFadeCompletion::Advanced(dark_dialogue) = faded else {
        panic!("paired FadeOut did not reach dialogue");
    };
    let node_id = match dark_dialogue.message {
        Some(S2cMsg::DialogueNode {
            node_id,
            kind: DialogueNodeKind::Line,
            ..
        }) => node_id,
        other => panic!("unexpected dark dialogue: {other:#?}"),
    };
    assert_eq!(
        session
            .connection_screen_fade()
            .level_at(Instant::now() + Duration::from_secs(60)),
        0,
        "a running client dialogue must pause automatic recovery"
    );

    let fade_in = session
        .respond_inner(
            &interaction_id,
            &node_id,
            DialogueResponseKind::Continue,
            "",
            "",
            &mut player,
            TaskRuntime::default(),
        )
        .expect("continue dark dialogue into FadeIn");
    assert!(matches!(
        fade_in.message,
        Some(S2cMsg::ScreenFade {
            from_level: 0,
            target_level: 32,
            step_ms: 40,
            first_step_immediate: true,
            requires_completion: true,
            ..
        })
    ));
    assert!(fade_in.presentation_messages.is_empty());
}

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

/// `Sleep(1)`, then `SendCommand(command, parameter)`, then a line.
fn sleeping_command(command: &str, parameter: &str, player: &PlayerState) -> TaskDialogueSession {
    let mut proc = row("proc", 1);
    proc.name = "Main".into();
    let mut sleep = row("host_call", 2);
    sleep.host_name = "Sleep".into();
    let mut count = argument("integer", "", serde_json::json!(1));
    count.raw = "1".into();
    sleep.arguments = vec![count];
    let mut send = row("host_call", 3);
    send.host_name = "SendCommand".into();
    send.arguments = vec![
        argument("string", command, serde_json::json!(command)),
        argument("string", parameter, serde_json::json!(parameter)),
    ];
    let mut dialogue = row("dialogue", 4);
    dialogue.id = "after-command".into();
    dialogue.speaker = "计时人".into();
    dialogue.text = "继续".into();
    let script = fixture_script(vec![proc, sleep, send, dialogue, row("end_proc", 5)]);
    TaskDialogueSession::new(&script, "sleep/command".into(), player).unwrap()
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

#[tokio::test]
async fn a_script_that_failed_too_often_ends_and_its_player_is_told() {
    // Arrange
    let mut player = PlayerState::default();
    let mut session = sleeping_command("没有的命令", "", &player);
    session.start(&mut player).unwrap();
    let world = crate::world::share(crate::world::World::new(
        Default::default(),
        Default::default(),
        crate::passability::PassabilityMap::new(),
        Default::default(),
    ));
    world.lease().await.task_dialogues.insert("甲".into(), session);

    // Act
    let mut told = Vec::new();
    for _ in 0..5 {
        told = crate::world::task_dialogues::timer_failed(&world, "甲").await;
    }

    // Assert
    assert!(world.lease().await.task_dialogues.get("甲").is_none());
    assert!(told.iter().any(|message| matches!(
        message,
        S2cMsg::DialogueNode { kind: DialogueNodeKind::End, .. }
    )));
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
            TaskWorldAction::WorldMessage { text }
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
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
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
        (r"\Task\主线任务\玲珑宝盒的奖励.txt", 26, "玲珑宝盒", false),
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
    assert_eq!(actual.len(), 14);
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

#[test]
fn source_add_live_exp_matches_every_display_name_and_scans_quoted_decimal_text() {
    let mut player = PlayerState {
        skills: vec![
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/制药".into(),
                name: "制药".into(),
                level: 4,
                exp: 75,
                cooldown_ticks: 9,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/制药".into(),
                name: "制药".into(),
                level: 2,
                exp: i32::MAX - 500,
                cooldown_ticks: 3,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/挖矿".into(),
                name: "采矿".into(),
                level: 8,
                exp: 900,
                cooldown_ticks: 5,
            },
        ]
        .into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut quoted_value = argument("string", "1000", serde_json::json!("1000"));
    quoted_value.raw = "\"1000\"".into();
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddLiveExp",
        vec![
            argument("string", "制药", serde_json::json!("制药")),
            quoted_value,
        ],
    );

    assert_eq!(host.player.skills[0].exp, 1_075);
    assert_eq!(
        host.player.skills[1].exp,
        (i32::MAX - 500).wrapping_add(1_000)
    );
    assert_eq!(host.player.skills[2].exp, 900);
    assert_eq!(host.player.skills[0].cooldown_ticks, 9);
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(!host.effects.attributes_changed);
    assert!(!host.effects.state_changed);
}

#[test]
fn source_add_skill_installs_level_zero_without_spending_or_wrong_profession_failure() {
    use xlqy3_shared::models::Profession;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills =
        crate::skills::SkillCatalogue::load_required(&data).expect("selected player skills");
    let mut player = PlayerState {
        profession: Profession::Scholar,
        fight_pts: 9,
        live_pts: 7,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let add_skill = vec![argument(
        "string",
        "\\Skill\\儒家\\火系\\014.txt",
        serde_json::json!("\\Skill\\儒家\\火系\\014.txt"),
    )];
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(&mut host, &mut variables, "AddSkill", add_skill.clone());

    assert_eq!(
        host.player.skills,
        [xlqy3_shared::models::SkillEntry {
            skill_id: "儒家/火系/014".into(),
            name: "三昧真火".into(),
            level: 0,
            exp: 0,
            cooldown_ticks: 0,
        }]
    );
    assert_eq!((host.player.fight_pts, host.player.live_pts), (9, 7));
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(host.effects.attributes_changed);
    assert_eq!(host.effects.system_messages, ["你学会了『三昧真火』技能"]);

    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host(&mut host, &mut variables, "AddSkill", add_skill.clone());
    assert!(!host.mutated, "duplicate AddSpcSkill is a source no-op");
    assert!(!host.effects.skills_changed);
    drop(host);

    let mut wrong_profession = PlayerState {
        profession: Profession::Buddhist,
        fight_pts: 9,
        ..PlayerState::default()
    };
    let mut host = PlayerTaskHost::new(&mut wrong_profession);
    host.skills = Some(&skills);
    invoke_player_host(&mut host, &mut variables, "AddSkill", add_skill);
    assert!(host.player.skills.is_empty());
    assert_eq!(host.player.fight_pts, 9);
    assert!(!host.mutated);
    assert!(!host.effects.skills_changed);
}

#[test]
fn source_live_point_reset_keeps_free_rank_and_preserves_skill_cooldown() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        live_pts: 3,
        skills: vec![
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/挖矿".into(),
                name: "采矿".into(),
                level: 7,
                exp: 345,
                cooldown_ticks: 11,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "儒家/火系/001".into(),
                name: "灵台幻火".into(),
                level: 5,
                exp: 0,
                cooldown_ticks: 13,
            },
        ]
        .into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(
        &mut host,
        &mut variables,
        "ResetLivePoint",
        vec![argument("string", "采矿", serde_json::json!("采矿"))],
    );

    // CHAR-03: the free rank 5 stays and is not refunded (7 - 5 = 2).
    assert_eq!(host.player.live_pts, 5);
    assert_eq!(
        (
            host.player.skills[0].level,
            host.player.skills[0].exp,
            host.player.skills[0].cooldown_ticks,
        ),
        (5, 0, 11)
    );
    assert_eq!(host.player.skills[1].level, 5);
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(host.effects.state_changed);
    assert!(host.effects.attributes_changed);

    host.mutated = false;
    host.effects = TaskMutationEffects::default();
    invoke_player_host(&mut host, &mut variables, "ResetLivePoint", Vec::new());
    assert!(host.mutated);
    assert!(!host.effects.skills_changed);
    assert!(host.effects.state_changed);
    assert!(host.effects.attributes_changed);
}

#[test]
fn source_primary_point_reset_uses_deployed_profession_bases_and_refunds_one_stat() {
    use xlqy3_shared::models::{AscClass, Profession};

    for (profession, expected) in [
        (Profession::Buddhist, (30, 20, 30, 10)),
        (Profession::Scholar, (10, 10, 10, 30)),
        (Profession::Taoist, (10, 15, 20, 20)),
    ] {
        let mut player = PlayerState {
            profession,
            level: 30,
            asc_class: AscClass::Second,
            base_pts: -99,
            strength: 91,
            celerity: 92,
            body: 93,
            soul: 94,
            ..PlayerState::default()
        };
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut player);

        // Missing GetParamInt input retains its source default zero and
        // therefore performs the complete reset.
        invoke_player_host(&mut host, &mut variables, "ResetPoint", Vec::new());

        assert_eq!(
            (
                host.player.strength,
                host.player.celerity,
                host.player.body,
                host.player.soul,
            ),
            expected,
        );
        assert_eq!(host.player.base_pts, 30 * (5 + 2));
        assert!(host.mutated);
        assert!(host.effects.attributes_changed);
        assert!(host.effects.state_changed);
    }

    let base = source_profession_base_stats(Profession::Buddhist);
    for (kind, start, expected_points) in [
        (1, (37, base.1, base.2, base.3), 17),
        (2, (base.0, 17, base.2, base.3), 7),
        (3, (base.0, base.1, 35, base.3), 15),
        (4, (base.0, base.1, base.2, 14), 14),
    ] {
        let mut player = PlayerState {
            profession: Profession::Buddhist,
            base_pts: 10,
            strength: start.0,
            celerity: start.1,
            body: start.2,
            soul: start.3,
            ..PlayerState::default()
        };
        let mut variables = HashMap::new();
        let mut host = PlayerTaskHost::new(&mut player);
        invoke_player_host(
            &mut host,
            &mut variables,
            "ResetPoint",
            vec![argument(
                "integer",
                &kind.to_string(),
                serde_json::json!(kind),
            )],
        );
        assert_eq!(host.player.base_pts, expected_points);
        assert_eq!(
            (
                host.player.strength,
                host.player.celerity,
                host.player.body,
                host.player.soul,
            ),
            base,
        );
    }

    let mut wrapping = PlayerState {
        profession: Profession::Buddhist,
        base_pts: i32::MAX,
        strength: 31,
        celerity: 20,
        body: 30,
        soul: 10,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut wrapping);
    invoke_player_host(
        &mut host,
        &mut variables,
        "ResetPoint",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(host.player.base_pts, i32::MIN);
    assert_eq!(host.player.strength, 30);
}

#[test]
fn selected_server_primary_point_reset_surface_and_source_values_are_exact() {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let inc_path = repository.join("Usr/GameServer/GameServer.inc");
    if !inc_path.is_file() {
        return;
    }
    let selected = std::fs::read_to_string(&inc_path)
        .expect("selected GameServer.inc")
        .replace('\r', "");
    for section in [
        "[释家]\n力量=30\n敏捷=20\n体质=30\n精神=10",
        "[儒家]\n力量=10\n敏捷=10\n体质=10\n精神=30",
        "[道家]\n力量=10\n敏捷=15\n体质=20\n精神=20",
    ] {
        assert!(
            selected.contains(section),
            "missing source section {section}"
        );
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut kinds = HashMap::<i64, usize>::new();
    let mut scripts = HashMap::<String, usize>::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "ResetPoint" {
                continue;
            }
            assert!(instruction.arguments.len() <= 1);
            *kinds
                .entry(source_scanned_integer_or(instruction, 0, 0))
                .or_default() += 1;
            *scripts.entry(script.id.clone()).or_default() += 1;
        }
    }

    assert_eq!(
        kinds,
        HashMap::from([(0, 25), (1, 1), (2, 1), (3, 1), (4, 1)])
    );
    assert_eq!(
        scripts,
        HashMap::from([
            ("task\\杭州城\\洗潜能点.txt".into(), 5),
            ("task\\洗点\\潜能\\10级洗点.txt".into(), 1),
            ("task\\洗点\\潜能\\20级洗点.txt".into(), 1),
            ("task\\洗点\\潜能\\体质.txt".into(), 1),
            ("task\\洗点\\潜能\\全部.txt".into(), 1),
            ("task\\洗点\\潜能\\力量.txt".into(), 1),
            ("task\\洗点\\潜能\\敏捷.txt".into(), 1),
            ("task\\洗点\\潜能\\精神.txt".into(), 1),
            ("task\\活动\\转职儒家.txt".into(), 1),
            ("task\\活动\\转职道家.txt".into(), 1),
            ("task\\活动\\转职释家.txt".into(), 1),
            ("task\\物品\\三次飞升丹.txt".into(), 2),
            ("task\\物品\\二次飞升丹.txt".into(), 2),
            ("task\\物品\\四世开源卷轴.txt".into(), 1),
            ("task\\物品\\属性洗点卷轴.txt".into(), 1),
            ("task\\特殊道具\\一次飞升丹.txt".into(), 2),
            ("task\\飞升\\三飞之天人五衰.txt".into(), 1),
            ("task\\飞升\\渡仙之法奖励.txt".into(), 1),
            ("task\\飞升\\渡魔之法奖励.txt".into(), 1),
            ("task\\飞升\\百炼真魔.txt".into(), 1),
            ("task\\飞升\\羽化飞升.txt".into(), 1),
            ("task\\飞升\\魔运五转.txt".into(), 1),
        ])
    );
}

#[test]
fn source_profession_change_rejects_same_and_preserves_only_life_skills() {
    use xlqy3_shared::models::{AscClass, Profession, SkillEntry};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let learned = vec![
        SkillEntry {
            skill_id: "儒家/火系/014".into(),
            name: "三昧真火".into(),
            level: 6,
            exp: 80,
            cooldown_ticks: 2,
        },
        SkillEntry {
            skill_id: "生活/挖矿".into(),
            name: "采矿".into(),
            level: 7,
            exp: 345,
            cooldown_ticks: 4,
        },
        SkillEntry {
            skill_id: "生活/捕捉".into(),
            name: "捕捉宠物".into(),
            level: 2,
            exp: 20,
            cooldown_ticks: 6,
        },
    ];

    let mut same = PlayerState {
        profession: Profession::Buddhist,
        skills: learned.clone().into(),
        ..PlayerState::default()
    };
    let same_before = same.clone();
    let mut variables = HashMap::new();
    let mut same_host = PlayerTaskHost::new(&mut same);
    same_host.skills = Some(&skills);
    invoke_player_host(
        &mut same_host,
        &mut variables,
        "SetProfession",
        vec![argument("integer", "0", serde_json::json!(0))],
    );
    assert_eq!(
        serde_json::to_value(&*same_host.player).unwrap(),
        serde_json::to_value(&same_before).unwrap(),
    );
    assert_eq!(
        same_host.effects.system_messages,
        ["要改变的职业不能和当前职业相同"]
    );
    assert!(!same_host.mutated);
    assert!(!same_host.effects.skills_changed);
    assert!(!same_host.effects.attributes_changed);
    assert!(!same_host.effects.state_changed);

    let mut changed = PlayerState {
        profession: Profession::Buddhist,
        level: 30,
        asc_class: AscClass::Second,
        fight_pts: 999,
        base_pts: 999,
        strength: 91,
        celerity: 92,
        body: 93,
        soul: 94,
        skills: learned.into(),
        ..PlayerState::default()
    };
    changed.effects.values[3] = 17;
    changed.effects.timers[4] = 23;
    changed
        .effects
        .active_skills
        .insert("retained-active-skill".into(), 41);
    changed.effects.item_use_cooldown = 7;
    changed.effects.food_total = [10, 20, 30];
    changed.effects.food_per_second = [1, 2, 3];
    let retained_runtime = changed.effects.clone();

    let mut changed_host = PlayerTaskHost::new(&mut changed);
    changed_host.skills = Some(&skills);
    invoke_player_host(
        &mut changed_host,
        &mut variables,
        "SetProfession",
        vec![argument("integer", "1", serde_json::json!(1))],
    );

    assert_eq!(changed_host.player.profession, Profession::Scholar);
    assert_eq!(
        (
            changed_host.player.strength,
            changed_host.player.celerity,
            changed_host.player.body,
            changed_host.player.soul,
            changed_host.player.base_pts,
            changed_host.player.fight_pts,
        ),
        (10, 10, 10, 30, 210, 40),
    );
    assert_eq!(
        changed_host
            .player
            .skills
            .iter()
            .take(2)
            .map(|skill| (
                skill.name.as_str(),
                skill.level,
                skill.exp,
                skill.cooldown_ticks,
            ))
            .collect::<Vec<_>>(),
        [("采矿", 7, 345, 4), ("捕捉宠物", 2, 20, 6)],
    );
    // Owner decision 2026-12-17: every 儒家 skill at rank 1, no 释家 one.
    for template in skills.by_id.values().filter(|t| t.max_level > 0) {
        let held = changed_host
            .player
            .skills
            .iter()
            .find(|skill| skill.skill_id == template.id)
            .map(|skill| skill.level);
        match template.profession.as_str() {
            "儒家" => assert_eq!(held, Some(1), "{}", template.id),
            "释家" | "道家" => assert_eq!(held, None, "{}", template.id),
            _ => {}
        }
    }
    assert!(changed_host
        .player
        .effects
        .values
        .iter()
        .all(|value| *value == 0));
    assert!(changed_host
        .player
        .effects
        .timers
        .iter()
        .all(|value| *value == 0));
    assert_eq!(
        changed_host.player.effects.active_skills,
        retained_runtime.active_skills
    );
    assert_eq!(changed_host.player.effects.item_use_cooldown, 7);
    assert_eq!(changed_host.player.effects.food_total, [10, 20, 30]);
    assert_eq!(changed_host.player.effects.food_per_second, [1, 2, 3]);
    assert!(changed_host.mutated);
    assert!(changed_host.effects.skills_changed);
    assert!(changed_host.effects.attributes_changed);
    assert!(changed_host.effects.state_changed);

    let mut unknown = PlayerState {
        profession: Profession::Buddhist,
        skills: vec![SkillEntry {
            skill_id: String::new(),
            name: "迁移后未知技能".into(),
            level: 3,
            exp: 4,
            cooldown_ticks: 5,
        }]
        .into(),
        ..PlayerState::default()
    };
    let unknown_before = unknown.clone();
    let mut unknown_host = PlayerTaskHost::new(&mut unknown);
    unknown_host.skills = Some(&skills);
    let mut instruction = row("host_call", 9);
    instruction.host_name = "SetProfession".into();
    instruction.arguments = vec![argument("integer", "2", serde_json::json!(2))];
    let error = unknown_host
        .invoke_maps(&instruction, &mut variables, &mut HashMap::new())
        .expect_err("unknown legacy skill must fail closed");
    assert!(error
        .to_string()
        .contains("cannot resolve source path for skill '迁移后未知技能'"));
    assert_eq!(
        serde_json::to_value(&*unknown_host.player).unwrap(),
        serde_json::to_value(&unknown_before).unwrap(),
    );
    assert!(!unknown_host.mutated);
    assert_eq!(unknown_host.effects, TaskMutationEffects::default());
}

#[test]
fn source_update_state_rebuilds_and_publishes_without_arguments() {
    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    invoke_player_host(&mut host, &mut variables, "UpdateState", Vec::new());
    assert!(host.mutated);
    assert!(host.effects.attributes_changed);
    assert!(host.effects.state_changed);
    assert!(!host.effects.skills_changed);
    assert!(!host.effects.inventory_changed);
}

#[test]
fn selected_server_profession_and_state_refresh_surface_is_exact() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let source = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows profession implementation");
    let function_start = source
        .find("void __fastcall TMainForm::SetSpcProfession")
        .expect("source profession function");
    let function_end = source[function_start..]
        .find("void __fastcall TMainForm::DeleteSpcSkill")
        .map(|offset| function_start + offset)
        .expect("source profession function boundary");
    let profession_body = &source[function_start..function_end];
    let ordered = [
        "if (Spc->m_Profession == Profession)",
        "Spc->m_Profession = Profession;",
        "DeleteSpcSkill(Spc);",
        "SendSpcSkill(Spc);",
        "ResetSpcFightPoint(Spc, 0);",
        "ResetSpcPoint(Spc, 0);",
    ]
    .map(|needle| {
        profession_body
            .find(needle)
            .expect("source profession mutation")
    });
    assert!(
        ordered.windows(2).all(|pair| pair[0] < pair[1]),
        "profession mutation order diverged from TMainForm::SetSpcProfession"
    );
    assert!(source.contains("!AnsiStrPos(Skill->m_Name, \"生活\")"));

    let ir =
        TaskIrCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("task IR");
    let mut profession_calls = HashMap::<(String, i64), usize>::new();
    let mut state_calls = HashMap::<String, usize>::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "SetProfession" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    let value = source_scanned_integer_or(instruction, 0, 0);
                    assert!(matches!(value, 0..=2));
                    *profession_calls
                        .entry((script.id.clone(), value))
                        .or_default() += 1;
                }
                "UpdateState" => {
                    assert!(instruction.arguments.is_empty());
                    *state_calls.entry(script.id.clone()).or_default() += 1;
                }
                _ => {}
            }
        }
    }

    assert_eq!(
        profession_calls,
        HashMap::from([
            ((r"task\活动\转职儒家.txt".into(), 1), 1),
            ((r"task\活动\转职道家.txt".into(), 2), 1),
            ((r"task\活动\转职释家.txt".into(), 0), 1),
            ((r"task\特殊道具\转职丹.txt".into(), 0), 1),
            ((r"task\特殊道具\转职丹.txt".into(), 1), 1),
            ((r"task\特殊道具\转职丹.txt".into(), 2), 1),
        ]),
    );
    assert_eq!(
        state_calls,
        HashMap::from([
            (r"task\活动\转职儒家.txt".into(), 1),
            (r"task\活动\转职道家.txt".into(), 1),
            (r"task\活动\转职释家.txt".into(), 1),
            (r"task\物品\嗜血丹.txt".into(), 1),
            (r"task\物品\宠物复活卷轴.txt".into(), 1),
            (r"task\物品\强命丹.txt".into(), 1),
            (r"task\物品\聚力丹.txt".into(), 1),
            (r"task\物品\钢体丹.txt".into(), 1),
            (r"task\特殊道具\转职丹.txt".into(), 3),
        ]),
    );
    assert_eq!(profession_calls.values().sum::<usize>(), 6);
    assert_eq!(state_calls.values().sum::<usize>(), 11);
}

#[test]
fn source_ascension_hosts_preserve_path_rejection_order_and_special_blocks() {
    use xlqy3_shared::models::{AscClass, AscPath};

    let mut path_player = PlayerState {
        asc_path: AscPath::None,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut path_host = PlayerTaskHost::new(&mut path_player);
    invoke_player_host(
        &mut path_host,
        &mut variables,
        "ClassType",
        vec![argument("integer", "2", serde_json::json!(2))],
    );
    assert_eq!(path_host.player.asc_path, AscPath::Demon);
    assert!(path_host.mutated);
    assert!(path_host.effects.state_changed);
    assert!(!path_host.effects.attributes_changed);

    let mut first = PlayerState {
        level: 60,
        exp: 9_999,
        asc_class: AscClass::Mortal,
        asc_path: AscPath::Immortal,
        base_pts: 17,
        fight_pts: 8,
        strength: 41,
        task_vars: std::collections::HashMap::from([("保留变量".into(), 3)]).into(),
        task_log: vec!["保留记录".into()].into(),
        ..PlayerState::default()
    };
    let mut first_host = PlayerTaskHost::new(&mut first);
    invoke_player_host(
        &mut first_host,
        &mut variables,
        "ClassUpgrade",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(
        (
            first_host.player.asc_class,
            first_host.player.asc_path,
            first_host.player.level,
            first_host.player.exp,
        ),
        (AscClass::First, AscPath::Immortal, 1, 0),
    );
    assert_eq!(
        (
            first_host.player.base_pts,
            first_host.player.fight_pts,
            first_host.player.strength,
        ),
        (17, 8, 41),
    );
    assert_eq!(first_host.player.task_vars["保留变量"], 3);
    assert_eq!(first_host.player.task_log, ["保留记录"]);
    assert!(first_host.mutated);
    assert!(first_host.effects.state_changed);
    assert!(!first_host.effects.attributes_changed);

    let mut fourth = PlayerState {
        level: 90,
        exp: 1_234,
        asc_class: AscClass::Third,
        base_pts: 50,
        fight_pts: 20,
        task_vars: std::collections::HashMap::from([("清除变量".into(), 1)]).into(),
        task_strings: std::collections::HashMap::from([("清除文字".into(), "值".into())])
            .into(),
        task_log: vec!["保留历史".into()].into(),
        ..PlayerState::default()
    };
    fourth
        .task_state
        .source_values
        .insert("Day".into(), [("保留活动".into(), 2)].into());
    let mut fourth_host = PlayerTaskHost::new(&mut fourth);
    invoke_player_host(
        &mut fourth_host,
        &mut variables,
        "ClassUpgrade",
        vec![argument("integer", "999", serde_json::json!(999))],
    );
    assert_eq!(
        (
            fourth_host.player.asc_class,
            fourth_host.player.level,
            fourth_host.player.exp,
            fourth_host.player.base_pts,
            fourth_host.player.fight_pts,
        ),
        (AscClass::Fourth, 90, 0, 140, 25),
    );
    assert!(fourth_host.player.task_vars.is_empty());
    assert!(fourth_host.player.task_strings.is_empty());
    assert_eq!(fourth_host.player.task_log, ["保留历史"]);
    assert_eq!(
        fourth_host.player.task_state.source_values["Day"]["保留活动"],
        2,
    );
    assert!(fourth_host.mutated);
    assert!(fourth_host.effects.state_changed);
    assert!(fourth_host.effects.attributes_changed);

    let mut under_level = PlayerState {
        level: 109,
        asc_class: AscClass::Fifth,
        ..PlayerState::default()
    };
    let before = under_level.clone();
    let mut under_level_host = PlayerTaskHost::new(&mut under_level);
    invoke_player_host(
        &mut under_level_host,
        &mut variables,
        "ClassUpgrade",
        Vec::new(),
    );
    assert_eq!(
        serde_json::to_value(&*under_level_host.player).unwrap(),
        serde_json::to_value(&before).unwrap(),
    );
    assert_eq!(
        under_level_host.effects.system_messages,
        [crate::ascension::UNDER_LEVEL_MESSAGE],
    );
    assert!(!under_level_host.mutated);
    assert!(!under_level_host.effects.state_changed);

    let mut max_class = PlayerState {
        level: 110,
        asc_class: AscClass::Fifth,
        ..PlayerState::default()
    };
    let mut max_host = PlayerTaskHost::new(&mut max_class);
    invoke_player_host(&mut max_host, &mut variables, "ClassUpgrade", Vec::new());
    assert_eq!(
        max_host.effects.system_messages,
        [crate::ascension::MAX_CLASS_MESSAGE],
    );
    assert!(!max_host.mutated);
    assert!(!max_host.effects.state_changed);
}

#[test]
fn selected_server_ascension_surface_is_fully_typed() {
    if !selected_windows_sources_available() {
        return;
    }

    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let source = std::fs::read_to_string(
        repository.join("originalxlqy2/GameServerMySQL/Src/GameMain.cpp"),
    )
    .expect("selected Windows ascension implementation");
    let under_level = source
        .find("Spc->m_Level < 60 + Spc->m_Class * 10")
        .expect("source level gate");
    let max_class = source
        .find("Spc->m_Class >= 5")
        .expect("source max-class gate");
    assert!(
        under_level < max_class,
        "Windows checks level before class five"
    );
    for mutation in [
        "Spc->m_Level = 1;",
        "Spc->m_Exp = 0;",
        "Spc->m_Class++;",
        "Spc->m_TaskVar.EraseSection(\"任务变量\");",
        "Spc->m_TaskVar.EraseSection(\"杀怪记录\");",
    ] {
        assert!(
            source.contains(mutation),
            "missing source mutation {mutation}"
        );
    }

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut path_calls = HashMap::<(String, i64), usize>::new();
    let mut upgrade_scripts = HashMap::<String, usize>::new();
    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "ClassType" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    let value = source_scanned_integer_or(instruction, 0, 0);
                    assert!(matches!(value, 1 | 2));
                    *path_calls.entry((script.id.clone(), value)).or_default() += 1;
                }
                "ClassUpgrade" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    assert_eq!(source_scanned_integer_or(instruction, 0, 0), 1);
                    *upgrade_scripts.entry(script.id.clone()).or_default() += 1;
                }
                _ => {}
            }
        }
    }

    assert_eq!(
        path_calls,
        HashMap::from([
            ((r"task\特殊道具\一次飞升丹.txt".into(), 1), 1),
            ((r"task\特殊道具\一次飞升丹.txt".into(), 2), 1),
            ((r"task\飞升\渡仙之法奖励.txt".into(), 1), 1),
            ((r"task\飞升\渡魔之法奖励.txt".into(), 2), 1),
        ]),
    );
    assert_eq!(
        upgrade_scripts,
        HashMap::from([
            (r"task\物品\三次飞升丹.txt".into(), 2),
            (r"task\物品\二次飞升丹.txt".into(), 2),
            (r"task\物品\四次飞升丹.txt".into(), 1),
            (r"task\特殊道具\一次飞升丹.txt".into(), 2),
            (r"task\飞升\三飞之天人五衰.txt".into(), 1),
            (r"task\飞升\仙道降龙.txt".into(), 1),
            (r"task\飞升\四飞飞仙.txt".into(), 1),
            (r"task\飞升\四飞飞魔.txt".into(), 1),
            (r"task\飞升\渡仙之法奖励.txt".into(), 1),
            (r"task\飞升\渡魔之法奖励.txt".into(), 1),
            (r"task\飞升\百炼真魔.txt".into(), 1),
            (r"task\飞升\羽化飞升.txt".into(), 1),
            (r"task\飞升\鬼海魔劫.txt".into(), 1),
            (r"task\飞升\魔运五转.txt".into(), 1),
        ]),
    );
    assert_eq!(path_calls.values().sum::<usize>(), 4);
    assert_eq!(upgrade_scripts.values().sum::<usize>(), 17);
}

#[test]
fn source_fight_point_reset_filters_kind_and_clears_only_effect_arrays() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let learned = vec![
        xlqy3_shared::models::SkillEntry {
            skill_id: "儒家/火系/001".into(),
            name: "灵台幻火".into(),
            level: 3,
            exp: 0,
            cooldown_ticks: 2,
        },
        xlqy3_shared::models::SkillEntry {
            skill_id: "儒家/电系/001".into(),
            name: "内观一念".into(),
            level: 4,
            exp: 0,
            cooldown_ticks: 4,
        },
        xlqy3_shared::models::SkillEntry {
            skill_id: "道家/剑术/007".into(),
            name: "仙风诀".into(),
            level: 5,
            exp: 0,
            cooldown_ticks: 6,
        },
        xlqy3_shared::models::SkillEntry {
            skill_id: "生活/挖矿".into(),
            name: "采矿".into(),
            level: 6,
            exp: 700,
            cooldown_ticks: 8,
        },
    ];
    let mut player = PlayerState {
        level: 30,
        asc_class: xlqy3_shared::models::AscClass::Second,
        fight_pts: 5,
        skills: learned.clone().into(),
        ..PlayerState::default()
    };
    player.effects.values[3] = 17;
    player.effects.timers[4] = 23;
    player
        .effects
        .active_skills
        .insert("儒家/电系/001".into(), 41);
    player.effects.item_use_cooldown = 7;
    player.effects.food_total = [10, 20, 30];
    player.effects.food_per_second = [1, 2, 3];
    let retained_runtime = player.effects.clone();

    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(
        &mut host,
        &mut variables,
        "ResetFightPoint",
        vec![argument("integer", "2", serde_json::json!(2))],
    );

    // Remake divergence (2026-11-20): only the ranks above the free
    // rank 1 are refunded (source: all 4, leaving rank 0).
    assert_eq!(host.player.fight_pts, 8);
    assert_eq!(
        host.player
            .skills
            .iter()
            .map(|skill| skill.level)
            .collect::<Vec<_>>(),
        [3, 1, 5, 6]
    );
    assert!(host.player.effects.values.iter().all(|value| *value == 0));
    assert!(host.player.effects.timers.iter().all(|value| *value == 0));
    assert_eq!(
        host.player.effects.active_skills,
        retained_runtime.active_skills
    );
    assert_eq!(host.player.effects.item_use_cooldown, 7);
    assert_eq!(host.player.effects.food_total, [10, 20, 30]);
    assert_eq!(host.player.effects.food_per_second, [1, 2, 3]);
    assert_eq!(
        host.player
            .skills
            .iter()
            .map(|skill| skill.cooldown_ticks)
            .collect::<Vec<_>>(),
        [2, 4, 6, 8]
    );
    assert!(host.mutated);
    assert!(host.effects.skills_changed);
    assert!(host.effects.attributes_changed);
    assert!(host.effects.state_changed);

    let mut all = PlayerState {
        level: 30,
        asc_class: xlqy3_shared::models::AscClass::Second,
        fight_pts: 999,
        skills: learned.into(),
        ..PlayerState::default()
    };
    let mut all_host = PlayerTaskHost::new(&mut all);
    all_host.skills = Some(&skills);
    invoke_player_host(&mut all_host, &mut variables, "ResetFightPoint", Vec::new());
    assert_eq!(all_host.player.fight_pts, 40);
    assert_eq!(
        all_host
            .player
            .skills
            .iter()
            .map(|skill| skill.level)
            .collect::<Vec<_>>(),
        [1, 1, 1, 6],
        "kind zero resets every non-life/catch skill to the free rank 1"
    );
    assert_eq!(all_host.player.skills[3].exp, 700);
}

/// A 儒家 holding every 火系 skill at `rank`, plus the 火系 reset kind.
fn fire_school_character(
    skills: &crate::skills::SkillCatalogue,
    rank: u8,
) -> (PlayerState, i32) {
    let mut fire = skills
        .by_id
        .values()
        .filter(|t| t.id.starts_with("儒家/火系/") && t.max_level > 0)
        .collect::<Vec<_>>();
    fire.sort_by(|a, b| a.id.cmp(&b.id));
    let kind = fire[0].kind;
    assert!(fire.iter().all(|t| t.kind == kind), "one 火系 kind");
    let player = PlayerState {
        level: 30,
        profession: xlqy3_shared::models::Profession::Scholar,
        fight_pts: 2,
        skills: fire
            .iter()
            .map(|t| xlqy3_shared::models::SkillEntry {
                skill_id: t.id.clone(),
                name: t.name.clone(),
                level: rank,
                exp: 0,
                cooldown_ticks: 0,
            })
            .collect(),
        ..PlayerState::default()
    };
    (player, kind)
}

#[test]
fn per_school_reset_of_rank_one_skills_refunds_nothing_and_keeps_rank_one() {
    // Arrange
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let (mut player, kind) = fire_school_character(&skills, 1);

    // Act
    source_reset_fight_points(&mut player, Some(&skills), kind).unwrap();

    // Assert: the free rank 1 is never refundable.
    assert_eq!(player.fight_pts, 2);
    assert!(player.skills.iter().all(|skill| skill.level == 1));
}

#[test]
fn per_school_reset_refunds_only_the_ranks_above_one() {
    // Arrange: one 火系 skill trained to rank 5, the rest at rank 1.
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let (mut player, kind) = fire_school_character(&skills, 1);
    player.skills[0].level = 5;

    // Act
    source_reset_fight_points(&mut player, Some(&skills), kind).unwrap();

    // Assert
    assert_eq!(player.fight_pts, 2 + 4);
    assert!(player.skills.iter().all(|skill| skill.level == 1));
}

#[test]
fn selected_server_live_exp_and_point_reset_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut add_values = HashMap::<(String, i64), usize>::new();
    let mut fight_kinds = HashMap::<i64, usize>::new();
    let mut live_names = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "AddLiveExp" => {
                    assert_eq!(instruction.arguments.len(), 2);
                    let name = instruction.arguments[0]
                        .string()
                        .expect("AddLiveExp source skill name")
                        .to_string();
                    let value = source_scanned_integer_or(instruction, 1, 0);
                    *add_values.entry((name, value)).or_default() += 1;
                }
                "ResetFightPoint" => {
                    assert!(instruction.arguments.len() <= 1);
                    *fight_kinds
                        .entry(source_scanned_integer_or(instruction, 0, 0))
                        .or_default() += 1;
                }
                "ResetLivePoint" => {
                    assert!(instruction.arguments.len() <= 1);
                    live_names
                        .push(source_scanned_string_argument(instruction, 0, true).unwrap());
                }
                _ => {}
            }
        }
    }

    assert_eq!(add_values.values().sum::<usize>(), 39);
    assert_eq!(
        add_values
            .iter()
            .filter(|((_, value), count)| *value == 100 && **count == 1)
            .count(),
        13
    );
    assert_eq!(
        add_values
            .iter()
            .filter(|((_, value), count)| *value == 1_000 && **count == 2)
            .count(),
        13
    );
    assert_eq!(
        fight_kinds,
        HashMap::from([(0, 23), (1, 3), (2, 3), (3, 3)])
    );
    live_names.sort();
    assert_eq!(live_names.len(), 19);
    assert_eq!(live_names.iter().filter(|name| name.is_empty()).count(), 5);
    assert_eq!(
        live_names
            .iter()
            .filter(|name| name.as_str() == "全部")
            .count(),
        1
    );
    live_names.retain(|name| !name.is_empty() && name != "全部");
    assert_eq!(
        live_names,
        [
            "制药",
            "制造鞋",
            "剥取",
            "捕捉宠物",
            "摘取",
            "炼丹",
            "烹饪",
            "造帽子",
            "造护腕",
            "造武器",
            "造衣物",
            "酿酒",
            "采矿",
        ]
        .map(str::to_string)
    );
}

#[test]
fn source_live_point_query_includes_spent_kind_four_levels_only() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        live_pts: 3,
        skills: vec![
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/挖矿".into(),
                name: "采矿".into(),
                level: 7,
                exp: 345,
                cooldown_ticks: 4,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "生活/捕捉".into(),
                name: "捕捉宠物".into(),
                level: 2,
                exp: 20,
                cooldown_ticks: 6,
            },
            xlqy3_shared::models::SkillEntry {
                skill_id: "儒家/电系/001".into(),
                name: "内观一念".into(),
                level: 5,
                exp: 0,
                cooldown_ticks: 8,
            },
        ]
        .into(),
        ..PlayerState::default()
    };
    let before = player.clone();
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.skills = Some(&skills);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GetLivePoint",
        vec![argument("variable", "P", serde_json::Value::Null)],
    );

    // CHAR-02: 3 unspent + (7 - 5) + (2 - 1) paid; the free ranks (5 for
    // 采矿, 1 for 捕捉) are not spent points.
    assert_eq!(variables["P"], 6);
    assert_eq!(
        serde_json::to_value(&*host.player).expect("queried player"),
        serde_json::to_value(&before).expect("query checkpoint")
    );
    assert!(!host.mutated);
    assert_eq!(host.effects, TaskMutationEffects::default());
}

#[test]
fn selected_server_live_point_query_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut scripts = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable || instruction.host_name != "GetLivePoint" {
                continue;
            }
            assert_eq!(instruction.arguments.len(), 1);
            assert_eq!(instruction.arguments[0].variable(), Some("P"));
            scripts.push(script.id.clone());
        }
    }

    scripts.sort();
    assert_eq!(scripts.len(), 13);
    assert!(scripts
        .iter()
        .all(|script| script.starts_with("task\\补偿\\")));
    assert_eq!(
        scripts,
        [
            "task\\补偿\\制药.txt",
            "task\\补偿\\制造鞋.txt",
            "task\\补偿\\剥取.txt",
            "task\\补偿\\捕捉宠物.txt",
            "task\\补偿\\摘取.txt",
            "task\\补偿\\炼丹.txt",
            "task\\补偿\\烹饪.txt",
            "task\\补偿\\造帽子.txt",
            "task\\补偿\\造护腕.txt",
            "task\\补偿\\造武器.txt",
            "task\\补偿\\造衣服.txt",
            "task\\补偿\\酿酒.txt",
            "task\\补偿\\采矿.txt",
        ]
        .map(str::to_string)
    );
}

#[test]
fn source_treasure_points_are_durable_unclamped_wrapping_and_emit_exact_feedback() {
    let mut player = PlayerState {
        treasure_points: 995,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GetPoint",
        vec![argument("variable", "Point", serde_json::Value::Null)],
    );
    assert_eq!(variables["Point"], 995);
    assert!(!host.mutated);

    for (delta, expected, text) in [
        (10, 1_005, "获得积分：10，目前积分：1005"),
        (-1_500, -495, "消耗积分：1500，目前积分：-495"),
        (0, -495, "目前积分：-495"),
    ] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "AddPoint",
            vec![argument(
                "integer",
                &delta.to_string(),
                serde_json::json!(delta),
            )],
        );
        assert_eq!(host.player.treasure_points, expected);
        assert_eq!(
            host.effects.system_messages.last().map(String::as_str),
            Some(text)
        );
    }

    host.player.treasure_points = i32::MAX;
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddPoint",
        vec![argument("integer", "1", serde_json::json!(1))],
    );
    assert_eq!(host.player.treasure_points, i32::MIN);
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("获得积分：1，目前积分：-2147483648")
    );
    assert!(host.mutated);
    assert_eq!(host.effects.system_messages.len(), 4);
    assert!(!host.effects.state_changed);
    assert!(host.world_actions.is_empty());

    let saved = serde_json::to_vec(&*host.player).expect("serialize treasure points");
    let restored: PlayerState =
        serde_json::from_slice(&saved).expect("restore treasure points from character save");
    assert_eq!(restored.treasure_points, i32::MIN);
}

#[test]
fn selected_server_treasure_point_surface_is_fully_typed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut get_targets = HashMap::<String, usize>::new();
    let mut deltas = HashMap::<i64, usize>::new();
    let mut scripts = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if !instruction.source_vm_reachable {
                continue;
            }
            match instruction.host_name.as_str() {
                "GetPoint" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    let target = instruction.arguments[0]
                        .variable()
                        .expect("GetPoint result variable");
                    *get_targets.entry(target.to_string()).or_default() += 1;
                    scripts.push(script.id.clone());
                }
                "AddPoint" => {
                    assert_eq!(instruction.arguments.len(), 1);
                    *deltas
                        .entry(source_scanned_integer_or(instruction, 0, i64::MIN))
                        .or_default() += 1;
                }
                _ => {}
            }
        }
    }

    scripts.sort();
    assert_eq!(get_targets, HashMap::from([("tmp".into(), 8)]));
    assert_eq!(
        deltas,
        HashMap::from([(-5_000, 2), (-1_000, 4), (-100, 1), (-10, 1), (0, 1)])
    );
    assert_eq!(get_targets.values().sum::<usize>(), 8);
    assert_eq!(deltas.values().sum::<usize>(), 9);
    assert_eq!(
        scripts,
        [
            "task\\活动\\1000积分随机奖励.txt",
            "task\\活动\\100积分随机奖励.txt",
            "task\\活动\\10积分随机奖励.txt",
            "task\\活动\\5000积分奖励.txt",
            "task\\活动\\5000积分奖励1.txt",
            "task\\活动\\积分元神奖励.txt",
            "task\\活动\\积分声望奖励.txt",
            "task\\活动\\积分经验奖励.txt",
        ]
        .map(str::to_string)
    );
}

#[test]
fn source_online_reward_grants_complete_intervals_and_reports_exact_time() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let items = crate::items::ItemCatalogue::load(&data).expect("source items");
    let mut player = PlayerState {
        online_time_secs: 9_125,
        award_time_secs: 1_000,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.items = Some(&items);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GiveAwardItem",
        vec![
            argument("integer", "3600", serde_json::json!(3_600)),
            argument("string", "仙侣结", serde_json::json!("仙侣结")),
            argument("integer", "1", serde_json::json!(1)),
            // The shipped source has this extra argument. The Windows
            // function reads only the first three.
            argument("integer", "999", serde_json::json!(999)),
        ],
    );
    assert_eq!(host.player.award_time_secs, 8_200);
    let reward = host
        .player
        .inventory
        .bag
        .iter()
        .flatten()
        .find(|item| item.name == "仙侣结")
        .expect("online reward");
    assert_eq!(reward.quantity, 2);
    assert!(reward.bound);
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("自从上次领奖后，你共在线2小时15分钟")
    );
    assert!(host.effects.inventory_changed);
    assert!(host.mutated);

    invoke_player_host(
        &mut host,
        &mut variables,
        "GiveAwardItem",
        vec![
            argument("integer", "3600", serde_json::json!(3_600)),
            argument("string", "仙侣结", serde_json::json!("仙侣结")),
            argument("integer", "1", serde_json::json!(1)),
        ],
    );
    assert_eq!(host.player.award_time_secs, 8_200);
    assert_eq!(
        host.player
            .inventory
            .bag
            .iter()
            .flatten()
            .filter(|item| item.name == "仙侣结")
            .map(|item| item.quantity)
            .sum::<u16>(),
        2
    );
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("自从上次领奖后，你共在线0小时15分钟")
    );

    invoke_player_host(&mut host, &mut variables, "OnlineTime", vec![]);
    assert_eq!(
        host.effects.system_messages.last().map(String::as_str),
        Some("你的总在线时间为：2小时32分钟")
    );
    assert!(host.world_actions.is_empty());
}

#[test]
fn selected_server_give_item_to_all_surface_is_exact_and_catalogue_backed() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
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
    assert_eq!(selected.len(), 17);
    assert_eq!(
        selected
            .iter()
            .filter(|(_, instruction)| instruction.source_vm_reachable)
            .count(),
        14,
    );
    assert_eq!(
        selected
            .iter()
            .filter(|(_, instruction)| !instruction.source_vm_reachable)
            .map(|(script, instruction)| (
                script.id.as_str(),
                instruction.source_line,
                instruction.raw.as_str(),
            ))
            .collect::<Vec<_>>(),
        [
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                385,
                "GiveItemToAll(\"春节贺礼\",1,1)",
            ),
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                460,
                "GiveItemToAll(\"元宵贺礼\",1,1)",
            ),
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                762,
                "GiveItemToAll(\"狂欢礼包\",1,1)",
            ),
        ],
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
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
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
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                661,
                r#"LoadNpc("试炼幻境")"#,
                false,
                "试炼幻境".into(),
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
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                479,
                r#"FreeNpc("花雨洞二层")"#,
                false,
                "花雨洞二层".into(),
            ),
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                501,
                r#"FreeNpc("花雨洞二层")"#,
                false,
                "花雨洞二层".into(),
            ),
            (
                r"task\活动\删除\自动运行\自动运行脚本.txt",
                649,
                r#"FreeNpc("试炼幻境")"#,
                false,
                "试炼幻境".into(),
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
    let ir = TaskIrCatalogue::load_from_json(&data).expect("task IR");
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
                "BuyItemForMap(\"喜糖\",30,1);",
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

#[test]
fn goto_player_uses_the_process_list_and_preserves_source_rejection_order() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");

    let execute = |task_name: Option<&str>,
                   target: Option<crate::world::SourceOnlinePlayerSnapshot>,
                   target_map: Option<u8>| {
        let mut actor_map = crate::world::MapInstance::new("起点".into());
        // GotoPlayer has no actor-map PK gate.
        actor_map.pk_mode = 4;
        let mut maps = HashMap::from([("起点".into(), actor_map)]);
        if let Some(pk_mode) = target_map {
            let mut map = crate::world::MapInstance::new("杭州城".into());
            map.pk_mode = pk_mode;
            maps.insert("杭州城".into(), map);
        }
        let mut online = source_connections(1, Vec::new());
        online.player_list.players.extend(target);
        let mut actor = PlayerState {
            name: "传送者".into(),
            map: "起点".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            dead: true,
            on_sale: true,
            ..PlayerState::default()
        };
        actor.source_flags[crate::source_flags::PUNISH] = 3_600;
        if let Some(task_name) = task_name {
            actor.task_strings.insert("Name".into(), task_name.into());
        }
        let before = actor.clone();
        let mut host = PlayerTaskHost::with_runtime(
            &mut actor,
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
        host.online_players = Some(&online);
        host.passability = Some(&passability);
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "GotoPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        let mutated = host.mutated;
        let effects = std::mem::take(&mut host.effects);
        let actions = std::mem::take(&mut host.world_actions);
        drop(host);
        (actor, before, mutated, effects, actions)
    };

    let mut target = online_player(
        "被传送到的人",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        6_496,
        8_432,
    );
    // None of these target states is a GotoPlayer gate.
    target.dead = true;
    target.on_sale = true;
    target.punished = true;
    let (actor, before, mutated, effects, actions) =
        execute(Some("被传送到的人"), Some(target.clone()), Some(1));
    assert!(mutated);
    assert!(effects.state_changed);
    assert!(effects.travel_changed);
    assert!(effects.system_messages.is_empty());
    assert_eq!(actions, [TaskWorldAction::TaskTravelBarrier]);
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        ("杭州城", 6_496, 8_432, before.move_direction, false),
    );

    let (_, _, mutated, effects, actions) = execute(None, Some(target.clone()), Some(1));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) = execute(Some("被传送到的人"), None, Some(1));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let mut wrong_case = target.clone();
    wrong_case.name = "Target".into();
    let (_, _, mutated, effects, actions) = execute(Some("target"), Some(wrong_case), Some(1));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let mut mapless = target.clone();
    mapless.map = "未加载地图".into();
    let (_, _, mutated, effects, actions) = execute(Some("被传送到的人"), Some(mapless), None);
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["你要传送的角色不在线"]);
    assert!(actions.is_empty());

    let (_, _, mutated, effects, actions) =
        execute(Some("被传送到的人"), Some(target), Some(2));
    assert!(!mutated);
    assert_eq!(effects.system_messages, ["对方所在的地图不能传送"]);
    assert!(actions.is_empty());
}

#[test]
fn goto_player_validates_the_target_anchor_with_the_moving_actors_mount() {
    use xlqy3_shared::models::ItemSlot;

    const LOW_ANCHOR: (u16, u16) = (5_216, 16);
    const SOURCE_BIRTH_POINTS: [(u16, u16); 4] = [
        (18_184, 5_944),
        (10_015, 11_534),
        (17_218, 11_741),
        (8_142, 7_777),
    ];
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(
        passability.collision_at("杭州城", LOW_ANCHOR.0, LOW_ANCHOR.1),
        crate::passability::CollisionClass::LowObstacle,
    );
    let map = crate::world::MapInstance::new("杭州城".into());
    let maps = HashMap::from([("杭州城".into(), map)]);
    let target = online_player(
        "坐骑目标",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        LOW_ANCHOR.0,
        LOW_ANCHOR.1,
    );
    let mut online = source_connections(0, Vec::new());
    online.player_list.players.push(target);

    let execute = |mounted: bool| {
        let mut actor = PlayerState {
            name: "移动者".into(),
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            move_direction: 3,
            task_strings: std::collections::HashMap::from([("Name".into(), "坐骑目标".into())])
                .into(),
            ..PlayerState::default()
        };
        if mounted {
            actor.inventory.equip[8] = Some(ItemSlot::default());
            actor.mount_id = 1;
            actor.mount_active = true;
        }
        let mut host = PlayerTaskHost::with_runtime(
            &mut actor,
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
        host.online_players = Some(&online);
        host.passability = Some(&passability);
        invoke_player_host(
            &mut host,
            &mut HashMap::new(),
            "GotoPlayer",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        (host.player.clone(), std::mem::take(&mut host.effects))
    };

    let (foot, foot_effects) = execute(false);
    assert!(SOURCE_BIRTH_POINTS.contains(&(foot.x, foot.y)));
    assert_eq!(foot.return_map, "杭州城");
    assert_eq!((foot.return_x, foot.return_y), (foot.x, foot.y));
    assert_eq!(
        foot_effects.presentations,
        [TaskPresentationEvent::SystemMessage("地图位置非法".into())],
    );

    let (mounted, mounted_effects) = execute(true);
    assert_eq!((mounted.x, mounted.y), LOW_ANCHOR);
    assert!(mounted_effects.presentations.is_empty());
    assert_eq!(mounted.move_direction, 3);
}

#[test]
fn production_goto_player_item_prompts_consumes_effects_then_relocates() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let item_script = ir
        .script("task/物品/通灵传送符.txt")
        .expect("goto-player item script");
    let client_script = ir
        .script("talk/主角/通灵传送符.txt")
        .expect("goto-player client input");
    let server_script = ir
        .script("task/特殊道具/通灵传送符.txt")
        .expect("goto-player server task");
    assert!(item_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "UseItem"
            && instruction.arguments[0].integer() == Some(0)
    }));
    assert!(client_script.instructions.iter().any(|instruction| {
        instruction.source_line == 2
            && instruction.host_name == "InputValue"
            && instruction.arguments[0].string() == Some("输入玩家名称")
            && instruction.arguments[1].integer() == Some(16)
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 7
            && instruction.host_name == "TakeItem"
            && instruction.arguments[0].string() == Some("通灵传送符")
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 8
            && instruction.host_name == "AddEffect"
            && instruction.arguments[0].string() == Some(r"\Skill\效果\升级\001.txt")
    }));
    assert!(server_script.instructions.iter().any(|instruction| {
        instruction.source_line == 9
            && instruction.host_name == "GotoPlayer"
            && instruction.arguments[0].variable() == Some("Name")
    }));

    let mut actor_map = crate::world::MapInstance::new("起点".into());
    actor_map.pk_mode = 4;
    let mut target_map = crate::world::MapInstance::new("杭州城".into());
    target_map.pk_mode = 1;
    let maps = HashMap::from([("起点".into(), actor_map), ("杭州城".into(), target_map)]);
    let mut online = source_connections(1, Vec::new());
    online.player_list.players.push(online_player(
        "传送目标",
        xlqy3_shared::models::Gender::Female,
        "",
        "杭州城",
        6_496,
        8_432,
    ));
    let selected_item = items
        .new_slot("通灵传送符", 1)
        .expect("production goto-player item");

    let run = |input: &str| {
        let mut actor = PlayerState {
            name: "传送者".into(),
            map: "起点".into(),
            x: 1_024,
            y: 1_056,
            move_direction: 6,
            move_running: true,
            ..PlayerState::default()
        };
        actor.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item: selected_item.clone(),
            script_file: item_script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session = TaskDialogueSession::new_item_script(item_script, &actor, &intent)
            .expect("item VM");
        let runtime = || TaskRuntime {
            items: Some(&items),
            skills: Some(&skills),
            ir: Some(&ir),
            portals: Some(&portals),
            passability: Some(&passability),
            online_players: Some(&online),
            maps: Some(&maps),
            ..TaskRuntime::default()
        };
        let prompt = session
            .start_inner(&mut actor, runtime())
            .expect("goto-player input prompt");
        let (interaction_id, node_id) = match prompt.message {
            Some(S2cMsg::DialogueNode {
                interaction_id,
                node_id,
                kind: DialogueNodeKind::Input,
                text,
                input_max_bytes: 16,
                ..
            }) if text == "输入玩家名称" => (interaction_id, node_id),
            other => panic!("unexpected goto-player prompt: {other:#?}"),
        };
        assert!(!prompt.complete);
        assert_eq!(
            actor.inventory.bag[0].as_ref().map(|item| item.quantity),
            Some(1),
        );
        let advance = session
            .respond_inner(
                &interaction_id,
                &node_id,
                DialogueResponseKind::SubmitInput,
                "",
                input,
                &mut actor,
                runtime(),
            )
            .expect("goto-player server handoff");
        (actor, advance)
    };

    let (empty_actor, empty) = run("");
    assert!(empty.complete);
    assert!(!empty.mutated);
    assert_eq!(
        empty_actor.inventory.bag[0]
            .as_ref()
            .map(|item| item.quantity),
        Some(1),
    );
    assert!(empty.world_actions.is_empty());

    let (actor, advance) = run("传送目标");
    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(advance.effects.inventory_changed);
    assert!(advance.effects.travel_changed);
    assert!(actor.inventory.bag[0].is_none());
    assert_eq!(
        actor.task_strings.get("Name").map(String::as_str),
        Some("传送目标"),
    );
    assert_eq!(
        (
            actor.map.as_str(),
            actor.x,
            actor.y,
            actor.move_direction,
            actor.move_running,
        ),
        ("杭州城", 6_496, 8_432, 6, false),
    );
    let [TaskPresentationEvent::ActorEffect(private)] =
        advance.effects.presentations.as_slice()
    else {
        panic!("expected old-location actor effect");
    };
    let [TaskWorldAction::ActorEffect(public), TaskWorldAction::TaskTravelBarrier] =
        advance.world_actions.as_slice()
    else {
        panic!("expected effect before the task travel barrier");
    };
    assert_eq!(private, public);
    assert_eq!(
        (
            private.skill_id.as_str(),
            private.map_id.as_str(),
            private.x,
            private.y,
            private.direction,
        ),
        ("效果/升级/001", "起点", 1_024, 1_056, 6),
    );
}

#[test]
fn dormant_paid_goto_player_server_script_rechecks_gold_npc_and_never_refunds() {
    use xlqy3_shared::models::EntityState;

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let script = ir
        .script("task/活动/通灵传送.txt")
        .expect("dormant paid GotoPlayer server script");
    assert_eq!(script.runtime, "server");

    let execute = |gold: u64, near_npc: bool, target_present: bool| {
        let mut actor_map = crate::world::MapInstance::new("起点".into());
        if near_npc {
            actor_map
                .npcs
                .push(task_test_npc("茅山道士", 1_120, 1_104, EntityState::Stand));
        }
        let target_map = crate::world::MapInstance::new("杭州城".into());
        let maps = HashMap::from([("起点".into(), actor_map), ("杭州城".into(), target_map)]);
        let mut online = source_connections(0, Vec::new());
        if target_present {
            online.player_list.players.push(online_player(
                "付费目标",
                xlqy3_shared::models::Gender::Female,
                "",
                "杭州城",
                6_496,
                8_432,
            ));
        }
        let mut actor = PlayerState {
            name: "付费传送者".into(),
            map: "起点".into(),
            x: 1_024,
            y: 1_056,
            gold,
            task_strings: std::collections::HashMap::from([("Name".into(), "付费目标".into())])
                .into(),
            ..PlayerState::default()
        };
        let mut session =
            TaskDialogueSession::new(script, "fixture/paid-goto-player".into(), &actor)
                .expect("paid GotoPlayer VM");
        let advance = session
            .start_inner(
                &mut actor,
                TaskRuntime {
                    skills: Some(&skills),
                    ir: Some(&ir),
                    portals: Some(&portals),
                    passability: Some(&passability),
                    online_players: Some(&online),
                    maps: Some(&maps),
                    ..TaskRuntime::default()
                },
            )
            .expect("paid GotoPlayer script execution");
        (actor, advance)
    };

    let (poor, poor_advance) = execute(9_999, true, true);
    assert_eq!(poor.gold, 9_999);
    assert_eq!(poor.map, "起点");
    assert_eq!(
        poor_advance.effects.system_messages,
        ["您身上的金钱不足1万"],
    );
    assert!(poor_advance.world_actions.is_empty());

    let (far, far_advance) = execute(10_000, false, true);
    assert_eq!(far.gold, 10_000);
    assert_eq!(far.map, "起点");
    assert_eq!(
        far_advance.effects.system_messages,
        ["您没有在相应的NPC附近"],
    );
    assert!(far_advance.world_actions.is_empty());

    let (missing, missing_advance) = execute(10_000, true, false);
    assert_eq!(missing.gold, 0, "target failure happens after the charge");
    assert_eq!(missing.map, "起点");
    assert_eq!(
        missing_advance.effects.system_messages,
        ["你要传送的角色不在线"],
    );
    assert!(missing_advance.effects.gold_changed);
    assert!(matches!(
        missing_advance.world_actions.as_slice(),
        [TaskWorldAction::ActorEffect(effect)]
            if effect.skill_id == "效果/升级/001"
                && effect.map_id == "起点"
                && (effect.x, effect.y) == (1_024, 1_056)
    ));

    let (success, success_advance) = execute(10_000, true, true);
    assert_eq!(
        (success.gold, success.map.as_str(), success.x, success.y),
        (0, "杭州城", 6_496, 8_432),
    );
    assert!(success_advance.effects.gold_changed);
    assert!(success_advance.effects.travel_changed);
    assert!(matches!(
        success_advance.world_actions.as_slice(),
        [
            TaskWorldAction::ActorEffect(effect),
            TaskWorldAction::TaskTravelBarrier,
        ] if effect.skill_id == "效果/升级/001"
            && effect.map_id == "起点"
            && (effect.x, effect.y) == (1_024, 1_056)
    ));
}

#[test]
fn goto_npc_selects_the_first_unowned_source_map_row_without_state_or_pk_gates() {
    use xlqy3_shared::models::{EntityKind, EntityState};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    let mut owned = task_test_npc("月老", 5_216, 16, EntityState::Stand);
    owned.owner_name = "其他玩家".into();
    owned.entity_kind = EntityKind::Summon;
    let source = task_test_npc("月老", 6_496, 8_432, EntityState::Dead);
    let later = task_test_npc("月老", 6_304, 8_496, EntityState::Stand);
    let mut map = crate::world::MapInstance::new("杭州城".into());
    map.pk_mode = 4;
    map.npcs = vec![owned, source, later];
    let maps = HashMap::from([("杭州城".into(), map)]);
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        move_direction: 6,
        task_strings: std::collections::HashMap::from([("Name".into(), "月老".into())]).into(),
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
    invoke_player_host(
        &mut host,
        &mut variables,
        "GotoNpc",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );

    assert_eq!(
        (host.player.map.as_str(), host.player.x, host.player.y),
        ("杭州城", 6_496, 8_432),
    );
    assert_eq!(host.player.move_direction, 6);
    assert!(host.mutated);
    assert!(host.effects.travel_changed);
    assert!(host.effects.system_messages.is_empty());
}

#[test]
fn goto_npc_miss_ignores_an_owned_only_match_and_does_not_relocate() {
    use xlqy3_shared::models::{EntityKind, EntityState};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let mut owned = task_test_npc("月老", 6_496, 8_432, EntityState::Stand);
    owned.owner_name = "玩家".into();
    owned.entity_kind = EntityKind::Pet;
    let mut map = crate::world::MapInstance::new("杭州城".into());
    map.npcs.push(owned);
    let maps = HashMap::from([("杭州城".into(), map)]);
    let mut player = PlayerState {
        map: "杭州城".into(),
        x: 1_000,
        y: 1_000,
        task_strings: std::collections::HashMap::from([("Name".into(), "月老".into())]).into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    host.maps = Some(&maps);
    host.passability = Some(&passability);
    invoke_player_host(
        &mut host,
        &mut variables,
        "GotoNpc",
        vec![argument("variable", "Name", serde_json::Value::Null)],
    );

    assert_eq!((host.player.x, host.player.y), (1_000, 1_000));
    assert!(!host.mutated);
    assert!(!host.effects.travel_changed);
    assert_eq!(
        host.effects.presentations,
        [TaskPresentationEvent::SystemMessage(
            "你要寻找的NPC不存在".into(),
        )],
    );
}

#[test]
fn goto_npc_applies_mount_aware_collision_and_exact_hangzhou_fallback() {
    use xlqy3_shared::models::{EntityState, ItemSlot};

    const LOW_ANCHOR: (u16, u16) = (5_216, 16);
    const WALL_ANCHOR: (u16, u16) = (26_272, 176);
    const SOURCE_BIRTH_POINTS: [(u16, u16); 4] = [
        (18_184, 5_944),
        (10_015, 11_534),
        (17_218, 11_741),
        (8_142, 7_777),
    ];

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let passability = crate::passability::PassabilityMap::load(&data);
    let portals = crate::teleport::SourcePortalCatalogue::load(&data).expect("source portals");
    assert_eq!(
        passability.collision_at("杭州城", LOW_ANCHOR.0, LOW_ANCHOR.1),
        crate::passability::CollisionClass::LowObstacle,
    );
    assert_eq!(
        passability.collision_at("杭州城", WALL_ANCHOR.0, WALL_ANCHOR.1),
        crate::passability::CollisionClass::MapObstacle,
    );

    let execute = |anchor: (u16, u16), mounted: bool| {
        let mut map = crate::world::MapInstance::new("杭州城".into());
        map.npcs.push(task_test_npc(
            "测试NPC",
            anchor.0,
            anchor.1,
            EntityState::Stand,
        ));
        let maps = HashMap::from([("杭州城".into(), map)]);
        let mut player = PlayerState {
            map: "杭州城".into(),
            x: 1_000,
            y: 1_000,
            move_direction: 3,
            task_strings: std::collections::HashMap::from([("Name".into(), "测试NPC".into())])
                .into(),
            ..PlayerState::default()
        };
        if mounted {
            player.inventory.equip[8] = Some(ItemSlot::default());
            player.mount_id = 1;
            player.mount_active = true;
        }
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
        invoke_player_host(
            &mut host,
            &mut variables,
            "GotoNpc",
            vec![argument("variable", "Name", serde_json::Value::Null)],
        );
        (host.player.clone(), std::mem::take(&mut host.effects))
    };

    let (foot, foot_effects) = execute(LOW_ANCHOR, false);
    assert_eq!(foot.map, "杭州城");
    assert!(SOURCE_BIRTH_POINTS.contains(&(foot.x, foot.y)));
    assert_eq!((foot.return_x, foot.return_y), (foot.x, foot.y));
    assert_eq!(foot.return_map, "杭州城");
    assert_eq!(foot.move_direction, 3);
    assert_eq!(
        foot_effects.presentations,
        [TaskPresentationEvent::SystemMessage("地图位置非法".into(),)],
    );
    assert!(foot_effects.travel_changed);

    let (mounted_low, mounted_low_effects) = execute(LOW_ANCHOR, true);
    assert_eq!((mounted_low.x, mounted_low.y), LOW_ANCHOR);
    assert!(mounted_low_effects.presentations.is_empty());

    let (mounted_wall, mounted_wall_effects) = execute(WALL_ANCHOR, true);
    assert!(SOURCE_BIRTH_POINTS.contains(&(mounted_wall.x, mounted_wall.y)));
    assert_eq!(
        mounted_wall_effects.presentations,
        [TaskPresentationEvent::SystemMessage("地图位置非法".into(),)],
    );
}

#[test]
fn add_effect_stages_one_identical_private_and_map_actor_presentation() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        name: "施法者".into(),
        map: "杭州城".into(),
        x: 6_496,
        y: 8_432,
        move_direction: 6,
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::with_runtime(
        &mut player,
        None,
        None,
        None,
        Some(&skills),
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
        "AddEffect",
        vec![argument(
            "string",
            r"\Skill\效果\升级\001.txt",
            serde_json::json!(r"\Skill\效果\升级\001.txt"),
        )],
    );

    let [TaskPresentationEvent::ActorEffect(private)] = host.effects.presentations.as_slice()
    else {
        panic!("expected one private actor effect presentation");
    };
    let [TaskWorldAction::ActorEffect(public)] = host.world_actions.as_slice() else {
        panic!("expected one deferred map actor effect publication");
    };
    assert_eq!(private, public);
    assert_eq!(private.skill_id, "效果/升级/001");
    assert_eq!(private.actor_name, "施法者");
    assert_eq!(private.map_id, "杭州城");
    assert_eq!((private.x, private.y, private.direction), (6_496, 8_432, 6));
    assert!(private.cast_id.parse::<u64>().is_ok());
    assert!(matches!(
        private.message(),
        S2cMsg::SkillPresentation {
            kind: xlqy3_shared::models::SkillPresentationKind::ActorEffect,
            ref cast_id,
            ref geometry_seed,
            ref actor_id,
            ref target_id,
            ref skill_id,
            level: 1,
            actor_x: 6_496,
            actor_y: 8_432,
            target_x: 6_496,
            target_y: 8_432,
            direction: 6,
            ref map_id,
            ..
        } if cast_id == &private.cast_id
            && geometry_seed == &private.cast_id
            && actor_id == &crate::world::player_entity_id("施法者")
            && target_id.is_empty()
            && skill_id == "效果/升级/001"
            && map_id == "杭州城"
    ));

    host.effects = TaskMutationEffects::default();
    host.world_actions.clear();
    for path in [r"\Skill\效果\天气\001.txt", r"\Skill\效果\不存在\001.txt"] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "AddEffect",
            vec![argument("string", path, serde_json::json!(path))],
        );
    }
    assert!(host.effects.presentations.is_empty());
    assert!(host.world_actions.is_empty());
}

#[test]
fn selected_map_presentation_hosts_stage_only_typed_canonical_events() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let mut player = PlayerState {
        name: "婚礼主持".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut host = PlayerTaskHost::with_skills(&mut player, &skills);

    invoke_player_host(
        &mut host,
        &mut variables,
        "AddEffectToMap",
        vec![argument(
            "string",
            r"\Skill\效果\结婚\005.txt",
            serde_json::json!(r"\Skill\效果\结婚\005.txt"),
        )],
    );
    for weather in ["001", "010"] {
        invoke_player_host(
            &mut host,
            &mut variables,
            "SendCommandToMap",
            vec![
                argument("string", "天气效果", serde_json::json!("天气效果")),
                argument(
                    "string",
                    &format!(r"\Skill\效果\天气\{weather}.txt"),
                    serde_json::json!(format!(r"\Skill\效果\天气\{weather}.txt")),
                ),
            ],
        );
    }

    assert!(host.effects.presentations.is_empty());
    let [TaskWorldAction::MapPresentation(wedding), TaskWorldAction::MapPresentation(first), TaskWorldAction::MapPresentation(tenth)] =
        host.world_actions.as_slice()
    else {
        panic!("expected three ordered typed map presentations");
    };
    assert_eq!(
        (
            wedding.kind,
            wedding.definition_id.as_str(),
            wedding.map_id.as_str(),
        ),
        (
            xlqy3_shared::models::MapPresentationKind::SelfAttachedEffect,
            "效果/结婚/005",
            "杭州城",
        )
    );
    assert_eq!(
        (first.kind, first.definition_id.as_str()),
        (
            xlqy3_shared::models::MapPresentationKind::WeatherLayer,
            "效果/天气/001",
        )
    );
    assert_eq!(
        (tenth.kind, tenth.definition_id.as_str()),
        (
            xlqy3_shared::models::MapPresentationKind::WeatherLayer,
            "效果/天气/010",
        )
    );
    assert_ne!(wedding.event_id, first.event_id);
    assert_ne!(first.event_id, tenth.event_id);
    assert!(matches!(
        wedding.message(),
        S2cMsg::MapPresentation {
            kind: xlqy3_shared::models::MapPresentationKind::SelfAttachedEffect,
            ref definition_id,
            ref map_id,
            ..
        } if definition_id == "效果/结婚/005" && map_id == "杭州城"
    ));

    host.world_actions.clear();
    host.player.map.clear();
    invoke_player_host(
        &mut host,
        &mut variables,
        "AddEffectToMap",
        vec![argument(
            "string",
            r"\Skill\效果\结婚\005.txt",
            serde_json::json!(r"\Skill\效果\结婚\005.txt"),
        )],
    );
    assert!(
        host.world_actions.is_empty(),
        "a source actor without a map produces no presentation"
    );
}

#[test]
fn selected_send_msg_to_map_calls_preserve_the_one_argument_silent_defect() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let mut player = PlayerState {
        name: "红宝石验证者".into(),
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    let mut variables = HashMap::new();
    let mut string_variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut calls = Vec::new();

    for script in &ir.server_scripts {
        for instruction in &script.instructions {
            if instruction.host_name != "SendMsgToMap" {
                continue;
            }
            let amount = 100 * (calls.len() + 1);
            let expected = format!("恭喜『%s』获得幸运红宝石经验奖励{amount}");
            assert_eq!(script.virtual_path, r"\Task\活动\删除\宝石奖励.txt");
            assert_eq!(
                instruction.source_line,
                21 + u32::try_from(calls.len()).expect("selected call count fits u32") * 5
            );
            assert_eq!(instruction.arguments.len(), 1);
            assert_eq!(instruction.arguments[0].string(), Some(expected.as_str()));
            assert_eq!(instruction.raw, format!("SendMsgToMap(\"{expected}\")"));

            let (map_query, message_format) =
                source_send_msg_to_map_parameters(&instruction.raw);
            assert_eq!(map_query, expected.as_bytes()[..19]);
            assert_eq!(message_format, b")");
            assert_eq!(
                host.invoke_maps(instruction, &mut variables, &mut string_variables)
                    .expect("selected malformed SendMsgToMap"),
                HostControl::Continue
            );
            assert!(!host.mutated);
            assert_eq!(host.effects, TaskMutationEffects::default());
            assert!(host.world_actions.is_empty());
            calls.push(amount);
        }
    }

    assert_eq!(
        calls,
        (1usize..=10).map(|value| value * 100).collect::<Vec<_>>()
    );
}

#[test]
fn selected_send_command_calls_preserve_the_exact_private_client_effects() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let expected = [
        (
            r"task\杭州城\删夺取蜂王浆.txt",
            r"\Task\杭州城\删夺取蜂王浆.txt",
            7,
            r#"SendCommand("删除任务","夺取蜂王浆") "#,
            "删除任务",
            "夺取蜂王浆",
            Some("夺取蜂王浆"),
        ),
        (
            r"task\杭州城\删寻找乐谱.txt",
            r"\Task\杭州城\删寻找乐谱.txt",
            7,
            r#"SendCommand("删除任务","寻找乐谱")"#,
            "删除任务",
            "寻找乐谱",
            Some("寻找乐谱"),
        ),
        (
            r"task\杭州城\删寻找虎骨.txt",
            r"\Task\杭州城\删寻找虎骨.txt",
            7,
            r#"SendCommand("删除任务","寻找虎骨")"#,
            "删除任务",
            "寻找虎骨",
            Some("寻找虎骨"),
        ),
        (
            r"task\杭州城\删少林叛僧.txt",
            r"\Task\杭州城\删少林叛僧.txt",
            7,
            r#"SendCommand("删除任务","【八仙】贪婪的叛僧") "#,
            "删除任务",
            "【八仙】贪婪的叛僧",
            None,
        ),
        (
            r"task\杭州城\删手足情深.txt",
            r"\Task\杭州城\删手足情深.txt",
            7,
            r#"SendCommand("删除任务","【八仙】手足情深") "#,
            "删除任务",
            "【八仙】手足情深",
            None,
        ),
        (
            r"task\杭州城\删断水流.txt",
            r"\Task\杭州城\删断水流.txt",
            7,
            r#"SendCommand("删除任务","【八仙】手足情深") "#,
            "删除任务",
            "【八仙】手足情深",
            None,
        ),
        (
            r"task\活动\删除\收取百问券.txt",
            r"\Task\活动\删除\收取百问券.txt",
            31,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\活动\删除\猜灯谜.txt",
            r"\Task\活动\删除\猜灯谜.txt",
            12,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\活动\收取开心券.txt",
            r"\Task\活动\收取开心券.txt",
            2,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\物品\开心卷.txt",
            r"\Task\物品\开心卷.txt",
            2,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
        (
            r"task\物品\百问卷.txt",
            r"\Task\物品\百问卷.txt",
            2,
            r#"SendCommand("知识问答","")"#,
            "知识问答",
            "",
            None,
        ),
    ];
    let selected = ir
        .server_scripts
        .iter()
        .flat_map(|script| {
            script
                .instructions
                .iter()
                .filter(|instruction| instruction.host_name == "SendCommand")
                .map(move |instruction| (script, instruction))
        })
        .collect::<Vec<_>>();
    assert_eq!(selected.len(), expected.len());

    let mut player = PlayerState::default();
    let mut variables = HashMap::new();
    let mut string_variables = HashMap::new();
    let mut host = PlayerTaskHost::new(&mut player);
    let mut event_ids = HashSet::new();
    for ((script, instruction), expected) in selected.into_iter().zip(expected) {
        let (script_id, virtual_path, line, raw, command, parameter, deletion) = expected;
        assert_eq!(script.id, script_id);
        assert_eq!(script.virtual_path, virtual_path);
        assert_eq!(instruction.source_line, line);
        assert_eq!(instruction.raw, raw);
        assert_eq!(
            instruction
                .arguments
                .iter()
                .map(|argument| argument.string().expect("selected string argument"))
                .collect::<Vec<_>>(),
            [command, parameter]
        );

        let (scanned_command, scanned_parameter) =
            source_send_command_parameters(&instruction.raw);
        assert_eq!(scanned_command, command.as_bytes());
        assert_eq!(
            scanned_parameter,
            parameter.as_bytes()[..parameter.len().min(19)]
        );
        if parameter.as_bytes().len() > 19 {
            assert_eq!(scanned_parameter.len(), 19);
            assert!(
                std::str::from_utf8(&scanned_parameter).is_err(),
                "legacy long parameter must end mid-character"
            );
        }

        assert_eq!(
            host.invoke_maps(instruction, &mut variables, &mut string_variables)
                .expect("selected SendCommand"),
            HostControl::Continue
        );
        assert!(!host.mutated);
        assert!(host.world_actions.is_empty());
        match deletion {
            Some(task_id) => {
                let [TaskPresentationEvent::VisibleTaskLogDeletion(event)] =
                    host.effects.presentations.as_slice()
                else {
                    panic!("expected one typed visible-task deletion");
                };
                assert_eq!(event.task_id, task_id);
                assert!(event.event_id.starts_with("task-log-delete/"));
                assert!(event_ids.insert(event.event_id.clone()));
                assert!(matches!(
                    event.message(),
                    S2cMsg::VisibleTaskLogDeleted {
                        ref event_id,
                        task_id: ref message_task_id,
                    } if event_id == &event.event_id && message_task_id == task_id
                ));
            }
            None => assert!(host.effects.presentations.is_empty()),
        }
        host.effects = TaskMutationEffects::default();
    }
    assert_eq!(event_ids.len(), 3);
}

#[test]
fn production_delete_task_scripts_preserve_short_long_and_wrong_name_behavior() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    for (script_name, checked_task, mutated_task, expected_deletion) in [
        (
            "删夺取蜂王浆",
            "夺取蜂王浆",
            "夺取蜂王浆",
            Some("夺取蜂王浆"),
        ),
        ("删寻找乐谱", "寻找乐谱", "寻找乐谱", Some("寻找乐谱")),
        ("删寻找虎骨", "寻找虎骨", "寻找虎骨", Some("寻找虎骨")),
        (
            "删少林叛僧",
            "【八仙】贪婪的叛僧",
            "【八仙】贪婪的叛僧",
            None,
        ),
        ("删手足情深", "【八仙】手足情深", "【八仙】手足情深", None),
        ("删断水流", "【八仙】断水流", "【八仙】手足情深", None),
    ] {
        let script = ir
            .script(&format!("task/杭州城/{script_name}.txt"))
            .unwrap_or_else(|| panic!("production script {script_name}"));
        let mut player = PlayerState::default();
        player.task_state.source_logs.insert(checked_task.into(), 2);
        if checked_task != mutated_task {
            player.task_state.source_logs.insert(mutated_task.into(), 5);
        }
        let mut session =
            TaskDialogueSession::new(script, format!("test/{script_name}"), &player)
                .expect("production delete-task VM");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect("production delete-task execution");

        assert!(advance.complete, "{script_name}");
        assert!(advance.mutated, "{script_name}");
        assert_eq!(
            player.task_state.source_logs.get(mutated_task),
            Some(&0),
            "{script_name}"
        );
        if checked_task != mutated_task {
            assert_eq!(
                player.task_state.source_logs.get(checked_task),
                Some(&2),
                "删断水流 must retain the separately checked task"
            );
        }
        match expected_deletion {
            Some(task_id) => assert!(matches!(
                advance.effects.presentations.as_slice(),
                [TaskPresentationEvent::VisibleTaskLogDeletion(event)]
                    if event.task_id == task_id
            )),
            None => assert!(
                advance.effects.presentations.is_empty(),
                "{script_name} truncated parameter must hide nothing"
            ),
        }
        assert!(advance.world_actions.is_empty(), "{script_name}");
    }
}

#[test]
fn production_lucky_ruby_reward_completes_without_inventing_a_map_message() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let script = ir
        .script("task/活动/删除/宝石奖励.txt")
        .expect("production lucky-ruby reward script");
    let mut player = PlayerState {
        name: "红宝石验证者".into(),
        level: 1,
        map: "杭州城".into(),
        ..PlayerState::default()
    };
    player.inventory.bag[0] = Some(
        items
            .new_slot("幸运红宝石", 1)
            .expect("production lucky ruby"),
    );
    let mut session = TaskDialogueSession::new(script, "item/lucky-ruby".into(), &player)
        .expect("lucky-ruby VM");
    let advance = session
        .start_inner(
            &mut player,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                ..TaskRuntime::default()
            },
        )
        .expect("production lucky-ruby execution");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(player.inventory.bag[0].is_none());
    assert_eq!(player.task_vars.get("红宝石奖励"), Some(&1));
    assert!((100..=1_000).contains(&player.exp));
    assert_eq!(player.exp % 100, 0);
    assert!(
        advance.world_actions.is_empty(),
        "the selected one-argument Windows call never reaches a map"
    );
}

#[test]
fn production_weather_items_preserve_layer_order_and_consumption() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);

    for (item_name, expected_ids) in [
        ("桃舞飘香", &["效果/天气/001", "效果/天气/002"][..]),
        (
            "星光灿烂",
            &["效果/天气/003", "效果/天气/004", "效果/天气/005"][..],
        ),
        (
            "雪纷飞",
            &[
                "效果/天气/006",
                "效果/天气/007",
                "效果/天气/008",
                "效果/天气/009",
            ][..],
        ),
        ("荧光点点", &["效果/天气/010"][..]),
    ] {
        let script = ir
            .script(&format!("task/物品/{item_name}.txt"))
            .unwrap_or_else(|| panic!("production weather item script {item_name}"));
        let selected_item = items
            .new_slot(item_name, 1)
            .unwrap_or_else(|_| panic!("production weather item {item_name}"));
        let mut player = PlayerState {
            name: "天气道具验证者".into(),
            map: "杭州城".into(),
            ..PlayerState::default()
        };
        player.inventory.bag[0] = Some(selected_item.clone());
        let intent = crate::inventory::ItemScriptUse {
            container: ItemContainer::Bag,
            slot: 0,
            selected_item,
            script_file: script.virtual_path.clone(),
            delay_ticks: 0,
        };
        let mut session = TaskDialogueSession::new_item_script(script, &player, &intent)
            .expect("weather item VM");
        let advance = session
            .start_inner(
                &mut player,
                TaskRuntime {
                    items: Some(&items),
                    skills: Some(&skills),
                    ir: Some(&ir),
                    ..TaskRuntime::default()
                },
            )
            .expect("production weather item execution");

        assert!(advance.complete, "{item_name}");
        assert!(advance.mutated, "{item_name}");
        assert_eq!(session.item_was_consumed(), Some(true), "{item_name}");
        assert!(player.inventory.bag[0].is_none(), "{item_name}");
        assert_eq!(
            advance
                .world_actions
                .iter()
                .filter_map(|action| match action {
                    TaskWorldAction::MapPresentation(presentation) => {
                        Some(presentation.definition_id.as_str())
                    }
                    _ => None,
                })
                .collect::<Vec<_>>(),
            expected_ids,
            "{item_name}",
        );
    }
}

#[test]
fn production_wedding_reaches_the_exact_actor_map_and_weather_suffix() {
    use xlqy3_shared::models::{Gender, MapPresentationKind};

    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
    let ir = TaskIrCatalogue::load(&data).expect("task IR");
    let items = crate::items::ItemCatalogue::load(&data).expect("items");
    let skills = crate::skills::SkillCatalogue::load(&data);
    let script = ir
        .script("task/结婚/结婚.txt")
        .expect("production wedding script");

    let mut actor_token = items.new_slot("同心锁", 1).expect("actor wedding token");
    actor_token.source_instance_id = 8_001;
    let mut teammate_token = items.new_slot("同心结", 1).expect("teammate wedding token");
    teammate_token.source_instance_id = 8_002;
    let mut actor = PlayerState {
        name: "玄川".into(),
        gender: Gender::Male,
        map: "杭州城".into(),
        partner: "青岚".into(),
        favor: 30_000,
        ..PlayerState::default()
    };
    actor.inventory.bag[0] = Some(actor_token);

    let mut teammate = online_player("青岚", Gender::Female, "玄川", "杭州城", 900, 700);
    teammate.favor = 30_000;
    teammate.teammate_query.carry_items = vec![crate::world::SourceCarryItemSnapshot {
        source_instance_id: teammate_token.source_instance_id,
        name: teammate_token.name.clone(),
        quantity: teammate_token.quantity,
        expires_at_day: teammate_token.expires_at_day,
        bound: teammate_token.bound,
        audit: crate::world::SourceItemAuditSnapshot::from_item(&teammate_token),
    }];
    let mut online = source_connections(2, vec![teammate]);
    online.parties.push(crate::party::SourcePartySnapshot {
        id: "party/production-wedding".into(),
        leader: actor.name.clone(),
        members: vec![actor.name.clone(), "青岚".into()],
    });

    let mut session = TaskDialogueSession::new(script, "npc/production-wedding".into(), &actor)
        .expect("wedding VM");
    let advance = session
        .start_inner(
            &mut actor,
            TaskRuntime {
                items: Some(&items),
                skills: Some(&skills),
                ir: Some(&ir),
                online_players: Some(&online),
                ..TaskRuntime::default()
            },
        )
        .expect("production wedding execution");

    assert!(advance.complete);
    assert!(advance.mutated);
    assert!(actor.married);
    assert_eq!(actor.partner, "青岚");
    assert!(actor
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "君子"));
    assert!(!actor
        .inventory
        .bag
        .iter()
        .flatten()
        .any(|item| item.name == "同心锁"));
    assert_eq!(actor.task_state.source_logs.get("结婚戒指"), Some(&2));

    let actor_effect_ids = advance
        .world_actions
        .iter()
        .filter_map(|action| match action {
            TaskWorldAction::ActorEffect(effect) => Some(effect.skill_id.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        actor_effect_ids,
        ["效果/任务/001", "效果/烟花/015", "效果/结婚/007"],
        "missing source fireworks 016 and 017 remain silent no-draw calls",
    );
    assert_eq!(
        advance
            .effects
            .presentations
            .iter()
            .filter_map(|presentation| match presentation {
                TaskPresentationEvent::ActorEffect(effect) => Some(effect.skill_id.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>(),
        actor_effect_ids,
        "the actor receives no separate private copy of map presentation events",
    );
    assert_eq!(
        advance
            .world_actions
            .iter()
            .filter_map(|action| match action {
                TaskWorldAction::MapPresentation(presentation) => {
                    Some((presentation.kind, presentation.definition_id.as_str()))
                }
                _ => None,
            })
            .collect::<Vec<_>>(),
        [
            (MapPresentationKind::SelfAttachedEffect, "效果/结婚/005"),
            (MapPresentationKind::WeatherLayer, "效果/天气/001"),
            (MapPresentationKind::WeatherLayer, "效果/天气/002"),
        ],
    );
}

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

// ── C++ KsScript / KsVarList parity (review 2026-11-14 section 五) ──────

fn parity_main_proc() -> IrInstruction {
    let mut procedure = row("proc", 1);
    procedure.name = "Main".into();
    procedure
}

fn parity_message(line: u32, text: &str) -> IrInstruction {
    let mut message = row("host_call", line);
    message.host_name = "SendMsgToSpc".into();
    message.arguments = vec![argument("string", text, serde_json::json!(text))];
    message
}

fn parity_if(line: u32, variable: &str, operator: &str, value: i64) -> IrInstruction {
    let mut condition = row("if", line);
    condition.left = operand("variable", variable, 0);
    condition.right = operand("integer", "", value);
    condition.operator.normalized = operator.into();
    condition
}

fn parity_let(line: u32, variable: &str, value: i64) -> IrInstruction {
    let mut assignment = row("let", line);
    assignment.target = operand("variable", variable, 0);
    assignment.value = operand("integer", "", value);
    assignment
}

fn parity_run_task(line: u32, target_id: &str, resolution: &str) -> IrInstruction {
    let mut handoff = row("script_handoff", line);
    handoff.host_name = "RunTask".into();
    handoff.target_runtime = "server".into();
    handoff.resolution = resolution.into();
    handoff.normalized_target = target_id.into();
    let path = format!("\\{target_id}");
    handoff.target = IrOperand {
        kind: "path".into(),
        name: path.clone(),
        raw: path,
        value: 0,
    };
    handoff
}

fn parity_server_script(id: &str, instructions: Vec<IrInstruction>) -> IrScript {
    let mut script = fixture_script(instructions);
    script.runtime = "server".into();
    script.id = id.into();
    script.virtual_path = format!("\\{id}");
    script
}

fn parity_catalogue(server_scripts: Vec<IrScript>) -> TaskIrCatalogue {
    TaskIrCatalogue {
        schema_version: 1,
        contract: TaskIrContract {
            format: "xlqy3-task-ir".into(),
            authority: "server".into(),
            client_execution: "forbidden".into(),
            browser_boundary: String::new(),
            lua_boundary: String::new(),
            unsupported_policy: String::new(),
        },
        summary: TaskIrSummary {
            client_script_count: 0,
            server_script_count: server_scripts.len(),
            definition_count: 0,
            instruction_count: 0,
            source_vm_reachable_instruction_count: 0,
            dialogue_count: 0,
            choice_prompt_count: 0,
            choice_option_count: 0,
            unsupported_instruction_count: 0,
        },
        client_scripts: Vec::new(),
        server_scripts,
        task_definitions: Vec::new(),
        reset_capabilities: HashMap::new(),
        query_rows: Vec::new(),
        task_hierarchies: HashMap::new(),
    }
}

fn parity_production_ir() -> &'static TaskIrCatalogue {
    static IR: OnceLock<TaskIrCatalogue> = OnceLock::new();
    IR.get_or_init(|| {
        TaskIrCatalogue::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data"))
            .expect("selected task IR")
    })
}

fn parity_start(
    script: &IrScript,
    player: &mut PlayerState,
    ir: &TaskIrCatalogue,
    rewards: &mut crate::death_scripts::SourceDeathScriptCatalogue,
) -> Result<DialogueAdvance> {
    let mut session =
        TaskDialogueSession::new_detached_script(script, "parity".into(), player)?;
    session.start_inner(
        player,
        TaskRuntime {
            ir: Some(ir),
            rewards: Some(rewards),
            ..TaskRuntime::default()
        },
    )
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
