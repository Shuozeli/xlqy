#![cfg(test)]

use super::*;
use chrono::TimeZone;
use std::collections::HashSet;


mod guild_and_global_items;
mod panels_and_dialogue_pages;
mod dialogue_vm_and_rollback;
mod team_queries_and_items;
mod team_rewards_and_marriage;
mod remote_vars_and_teammates;
mod travel_recall_and_teleport;
mod item_scripts_and_comb_items;
mod screen_fade_and_sleep;
mod world_runtime_and_npcs;
mod honor_enhance_and_resets;
mod ascension_and_points;
mod traps_calendar_and_return_map;
mod player_lookup_and_goto;
mod weather_fireworks_and_parity;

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
        pet_species: String::new(),
        transmog_skin: String::new(),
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
