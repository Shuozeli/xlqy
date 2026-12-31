//! Single-player desktop: solo players pass source team-size entry gates.
//!
//! The original scripts gate several dungeons, entry items and activities on
//! `GetTeamNum` (GameFunc.cpp:1653, the roster count, zero outside a team):
//! `宝洞\传送.txt` demands six members for 花雨洞二层, the 七星符/五行诀/试炼诀/
//! 七宝神仙图 entry items demand a self-only team of one, and the 风雷/飞絮
//! activity demands two. The desktop build has exactly one player, so those
//! requirements are unreachable.
//!
//! Instead of rewriting script data, the interpreter recognises the gate
//! *shape* at the `If` that consumes a `GetTeamNum` result:
//!
//! * a **rejection gate** — the `If` is true for the solo count and its body is
//!   only a refusal (messages, dialogue, `UseItem(0)`) ending in `Return` — is
//!   evaluated as false, so the solo player continues past it;
//! * a **positive gate** — the `If` is false for the solo count, some legal
//!   team size (1..=[`MAX_PARTY_SIZE`]) makes it true, and the code right after
//!   its `EndIf` is only such a refusal — is evaluated as true, so the solo
//!   player takes the success branch.
//!
//! Everything else is evaluated exactly as the source does. In particular
//! kill-reward branching (`If($rs >= 2)` team bonus vs. personal reward) keeps
//! the solo reward, and real parties see their real roster count.
//!
//! Scripts that need an actual second character (couple/marriage, master and
//! apprentice, shared flower names, teammate items/logs/variables) are left
//! untouched: they read or write a teammate through the host, so passing the
//! count check alone would only reach a half-applied pairing. Such scripts are
//! recognised by any of [`PAIR_DEPENDENT_HOSTS`] and keep their source gate.
//!
//! The override applies only when the host reports that the actor has no
//! teammate in the authoritative party roster (`TaskIrHost::
//! actor_without_teammates`). Unknown shapes fall back to the source result.

use super::{compare, matching_end_if, IrInstruction, IrOperand, IrScript, TaskIrCatalogue};
use crate::party::MAX_PARTY_SIZE;
use std::collections::HashSet;

/// Host calls that read or mutate a specific teammate, or bind two characters
/// together. A script containing any of them really needs a second player.
pub(super) const PAIR_DEPENDENT_HOSTS: &[&str] = &[
    "GetTeamSex",
    "GetTeamLevel",
    "GetTeamClassLevel",
    "GetTeamProfession",
    "GetTeamPartner",
    "GetTeamFavor",
    "GetTeamFame",
    "GetTeamFriendFavor",
    "GetTeamItem",
    "GetTeamTaskLog",
    "GetTeamTaskVar",
    "GetTeamKillNum",
    "TakeTeamItem",
    "GiveTeamItem",
    "GiveTeamTaskItem",
    "SetTeamVar",
    "SetTeamLog",
    "AddTeamLog",
    "DeleTeamTaskLog",
    "SetTeamFlower",
    "MakePartner",
    "FreePartner",
    "MakeMarry",
    "FreeMarry",
    "BecomeMaster",
    "ReleaseMaster",
    "KickMaster",
    "KickPrentice",
    "AddPartnerFavor",
    "SetPartnerBody",
    super::couple_consent::ASK,
];

/// Host calls a refusal branch may contain besides dialogue and `Return`.
const REFUSAL_MESSAGE_HOSTS: &[&str] = &["SendMsgToSpc", super::two_person_quests::TELL];

/// Whether solo team gates may be bypassed anywhere in `script`.
pub(super) fn script_allows_solo_team_gates(script: &IrScript) -> bool {
    !script.solo_team_gate_blocked
        && script.instructions.iter().any(is_get_team_num)
        && !needs_concrete_teammate(script)
}

fn needs_concrete_teammate(script: &IrScript) -> bool {
    script.instructions.iter().any(|instruction| {
        instruction.op == "host_call"
            && PAIR_DEPENDENT_HOSTS.contains(&instruction.host_name.as_str())
    })
}

/// Block solo gates in scripts whose `RunTask`/`RunTalk` handoffs (followed
/// transitively) reach a script that needs a concrete teammate, or a target
/// the catalogue cannot resolve: passing the gate would only start a pairing
/// the next script cannot finish.
pub(super) fn mark_handoff_pair_dependencies(catalogue: &mut TaskIrCatalogue) {
    let blocked: HashSet<String> = catalogue
        .client_scripts
        .iter()
        .chain(catalogue.server_scripts.iter())
        .filter(|script| script.instructions.iter().any(is_get_team_num))
        .filter(|script| handoffs_need_teammate(catalogue, script))
        .map(|script| script.id.clone())
        .collect();
    for script in catalogue
        .client_scripts
        .iter_mut()
        .chain(catalogue.server_scripts.iter_mut())
    {
        script.solo_team_gate_blocked = blocked.contains(&script.id);
    }
}

fn handoffs_need_teammate(catalogue: &TaskIrCatalogue, root: &IrScript) -> bool {
    let mut visited = HashSet::from([root.id.clone()]);
    let mut pending = vec![root];
    while let Some(script) = pending.pop() {
        if script.source_vm_parse_status == "source-vm-truncated" {
            return true;
        }
        for handoff in script
            .instructions
            .iter()
            .filter(|instruction| instruction.op == "script_handoff")
        {
            if handoff.resolution != "resolved" {
                return true;
            }
            let Some(target) = catalogue.script(&handoff.normalized_target) else {
                return true;
            };
            if needs_concrete_teammate(target) {
                return true;
            }
            if visited.insert(target.id.clone()) {
                pending.push(target);
            }
        }
    }
    false
}

pub(super) fn is_get_team_num(instruction: &IrInstruction) -> bool {
    instruction.op == "host_call" && instruction.host_name == "GetTeamNum"
}

/// How one `If` over a solo `GetTeamNum` result is resolved.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SoloTeamGate {
    /// Refusal body skipped: the solo player passes.
    RejectionBypassed,
    /// Success body entered: the solo player passes.
    PositiveGranted,
}

/// Resolve the `If` at `if_index` whose operands are `left`/`right` and whose
/// source result is `actual`, given that `team_variable` holds the solo
/// player's `GetTeamNum` result. Returns `None` when the source result stands.
pub(super) fn resolve(
    instructions: &[IrInstruction],
    if_index: usize,
    team_variable: &str,
    actual: bool,
) -> Option<SoloTeamGate> {
    let instruction = instructions.get(if_index)?;
    let operator = instruction.operator.normalized.as_str();
    let test = |count: i64| -> Option<bool> {
        let (left, right) = oriented(&instruction.left, &instruction.right, team_variable, count)?;
        compare(left, right, operator).ok()
    };
    // The comparison must be against an integer literal.
    test(0)?;
    let end_if = matching_end_if(instructions, if_index)?;
    if actual {
        is_refusal_body(&instructions[if_index + 1..end_if])
            .then_some(SoloTeamGate::RejectionBypassed)
    } else {
        let satisfiable = (1..=MAX_PARTY_SIZE as i64).any(|count| test(count) == Some(true));
        (satisfiable && is_refusal_continuation(&instructions[end_if + 1..]))
            .then_some(SoloTeamGate::PositiveGranted)
    }
}

/// Substitute `count` for the team variable; the other side must be literal.
fn oriented(
    left: &IrOperand,
    right: &IrOperand,
    team_variable: &str,
    count: i64,
) -> Option<(i64, i64)> {
    let is_team = |operand: &IrOperand| operand.kind == "variable" && operand.name == team_variable;
    match (is_team(left), is_team(right)) {
        (true, false) if right.kind == "integer" => Some((count, right.value)),
        (false, true) if left.kind == "integer" => Some((left.value, count)),
        _ => None,
    }
}

fn is_refusal_step(instruction: &IrInstruction) -> bool {
    match instruction.op.as_str() {
        "comment" | "dialogue" => true,
        "host_call" => {
            REFUSAL_MESSAGE_HOSTS.contains(&instruction.host_name.as_str())
                || (instruction.host_name == "UseItem"
                    && instruction.arguments.len() == 1
                    && instruction.arguments[0].kind == "integer"
                    && instruction.arguments[0].integer() == Some(0))
        }
        _ => false,
    }
}

/// An `If` body that only refuses and returns.
fn is_refusal_body(body: &[IrInstruction]) -> bool {
    body.iter().any(|instruction| instruction.op == "return")
        && body
            .iter()
            .all(|instruction| instruction.op == "return" || is_refusal_step(instruction))
}

/// The straight-line code after a positive gate's `EndIf`: at least one
/// refusal message, then `Return`, `EndProc` or the enclosing `EndIf`.
fn is_refusal_continuation(rest: &[IrInstruction]) -> bool {
    let mut messages = 0usize;
    for instruction in rest {
        match instruction.op.as_str() {
            "return" | "end_proc" | "end_if" => return messages > 0,
            "comment" => {}
            _ if is_refusal_step(instruction) => messages += 1,
            _ => return false,
        }
    }
    false
}

/// Static audit of every `If` that consumes a `GetTeamNum` result in a script
/// which allows solo gates, resolved for the solo count of zero. Used by the
/// catalogue ratchet test so the bypassed set stays explicit.
#[cfg(test)]
pub(super) fn audit(script: &IrScript) -> Vec<(u32, SoloTeamGate)> {
    if !script_allows_solo_team_gates(script) {
        return Vec::new();
    }
    let team_variables: Vec<&str> = script
        .instructions
        .iter()
        .filter(|instruction| is_get_team_num(instruction))
        .filter_map(|instruction| instruction.arguments.first()?.variable())
        .collect();
    let mut sites = Vec::new();
    for (index, instruction) in script.instructions.iter().enumerate() {
        if instruction.op != "if" {
            continue;
        }
        for variable in &team_variables {
            let Some((left, right)) = oriented(&instruction.left, &instruction.right, variable, 0)
            else {
                continue;
            };
            let Ok(actual) = compare(left, right, &instruction.operator.normalized) else {
                continue;
            };
            if let Some(gate) = resolve(&script.instructions, index, variable, actual) {
                sites.push((instruction.source_line, gate));
                break;
            }
        }
    }
    sites
}

#[cfg(test)]
mod tests {
    use super::super::{
        HostControl, PlayerTaskHost, SourceVarList, TaskIrCatalogue, TaskIrHost, TaskVm, VmYield,
    };
    use super::*;
    use anyhow::Result;
    use std::path::Path;
    use std::sync::OnceLock;
    use xlqy3_shared::models::PlayerState;

    fn catalogue() -> &'static TaskIrCatalogue {
        static CATALOGUE: OnceLock<TaskIrCatalogue> = OnceLock::new();
        CATALOGUE.get_or_init(|| {
            let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../data");
            TaskIrCatalogue::load(&data).expect("selected task IR")
        })
    }

    fn script(id: &str) -> &'static IrScript {
        catalogue()
            .script(id)
            .unwrap_or_else(|| panic!("selected script {id}"))
    }

    /// Records every host call and answers the queries the gate scripts use
    /// before their gates, so only the team-size decision varies.
    struct GateHost {
        team_count: i64,
        without_teammates: bool,
        class_level: i64,
        body_file: i64,
        calls: Vec<String>,
    }

    impl GateHost {
        fn solo() -> Self {
            Self {
                team_count: 0,
                without_teammates: true,
                class_level: 0,
                body_file: 99,
                calls: Vec::new(),
            }
        }

        fn team(count: i64) -> Self {
            Self {
                team_count: count,
                without_teammates: false,
                ..Self::solo()
            }
        }

        fn called(&self, raw_prefix: &str) -> bool {
            self.calls.iter().any(|call| call.starts_with(raw_prefix))
        }
    }

    impl TaskIrHost for GateHost {
        fn invoke(
            &mut self,
            instruction: &IrInstruction,
            variables: &mut SourceVarList,
        ) -> Result<HostControl> {
            self.calls.push(instruction.raw.trim().to_string());
            let mut set = |index: usize, value: i64| {
                if let Some(name) = instruction
                    .arguments
                    .get(index)
                    .and_then(|argument| argument.variable())
                {
                    variables.insert(name.to_string(), value);
                }
            };
            match instruction.host_name.as_str() {
                "GetTeamNum" => set(0, self.team_count),
                "CheckTime" => set(2, 1),
                "GetItem" => set(2, 99),
                "GetClassLevel" => set(0, self.class_level),
                "GetNpcNum" => set(1, 1),
                "GetLevel" => set(0, 60),
                "Random" => set(0, 1),
                "GetBodyChange" => {
                    set(0, 1);
                    set(1, self.body_file);
                }
                _ => {}
            }
            Ok(HostControl::Continue)
        }

        fn actor_without_teammates(&self) -> bool {
            self.without_teammates
        }
    }

    #[derive(Debug, Default)]
    struct Run {
        dialogue: Vec<String>,
        handoffs: Vec<String>,
        reached_choice: bool,
    }

    fn run(script: &IrScript, host: &mut GateHost, preset: &[(&str, i64)]) -> Run {
        let mut vm = TaskVm::new(script).expect("load selected script");
        for (name, value) in preset {
            vm.variable_list_mut().insert((*name).to_string(), *value);
        }
        let mut outcome = Run::default();
        loop {
            match vm.run_until_yield(host).expect("run selected script") {
                VmYield::Complete => return outcome,
                VmYield::Dialogue(dialogue) => outcome.dialogue.push(dialogue.text),
                VmYield::Handoff(handoff) => outcome.handoffs.push(handoff.normalized_target),
                VmYield::Choice(_) => {
                    outcome.reached_choice = true;
                    return outcome;
                }
                other => panic!("unexpected yield {other:?}"),
            }
        }
    }

    #[test]
    fn solo_player_enters_six_member_treasure_cave_portal() {
        // Arrange
        let portal = script(r"task\宝洞\传送.txt");
        let mut host = GateHost::solo();

        // Act
        run(portal, &mut host, &[]);

        // Assert
        assert!(!host.called("SendMsgToSpc"), "{:?}", host.calls);
        assert!(host.called(r#"TakeItem("七宝神仙图",1)"#));
        assert!(host.called(r"LoadMap(") && host.called("Stand("));
    }

    #[test]
    fn solo_player_uses_self_team_dungeon_entry_items() {
        for (id, class_level, map) in [
            (r"task\物品\七星符.txt", 0, "七星洞二层"),
            (r"task\物品\五行诀.txt", 4, "五行山山洞三"),
            (r"task\物品\试炼诀.txt", 0, "试炼幻境"),
            (r"task\物品\七宝神仙图.txt", 0, "花雨洞二层"),
        ] {
            // Arrange
            let item = script(id);
            let mut host = GateHost {
                class_level,
                ..GateHost::solo()
            };

            // Act
            run(item, &mut host, &[]);

            // Assert
            assert!(!host.called("SendMsgToSpc"), "{id}: {:?}", host.calls);
            assert!(host.called("UseItem(1)"), "{id}: {:?}", host.calls);
            assert!(
                host.calls
                    .iter()
                    .any(|call| call.starts_with("LoadMap(") && call.contains(map)),
                "{id}: {:?}",
                host.calls
            );
        }
    }

    #[test]
    fn solo_player_starts_two_member_feng_lei_activity() {
        // Arrange
        let request = script(r"task\活动\风雷的请求.txt");
        let mut host = GateHost::solo();

        // Act
        run(request, &mut host, &[]);

        // Assert
        assert!(
            !host.called(r#"SendMsgToSpc("请两人组队来")"#),
            "{:?}",
            host.calls
        );
        assert!(host.called(r#"TakeItem("仙侣结",5)"#));
        assert!(host.called("SetBody(1,099)"));
    }

    #[test]
    fn solo_player_passes_client_dialogue_rejection_gate() {
        // Arrange: not yet transformed, so 风雷 explains the activity first.
        let feng_lei = script(r"talk\杭州城\风雷.txt");
        let mut host = GateHost {
            body_file: 0,
            ..GateHost::solo()
        };

        // Act
        let outcome = run(feng_lei, &mut host, &[]);

        // Assert
        assert!(
            outcome
                .dialogue
                .iter()
                .all(|text| !text.contains("你需要2人组队来帮忙")),
            "{:?}",
            outcome.dialogue
        );
        assert!(outcome.reached_choice, "{:?}", outcome.dialogue);
    }

    #[test]
    fn solo_player_takes_positive_gate_success_branch() {
        // Arrange: transformed into 飞絮's pet, the solo player finds her.
        let fei_xu = script(r"talk\武夷山秘道\飞絮.txt");
        let mut host = GateHost::solo();

        // Act
        let outcome = run(fei_xu, &mut host, &[]);

        // Assert
        assert!(
            outcome
                .dialogue
                .first()
                .is_some_and(|text| text.contains("我终于找到你们了")),
            "{:?}",
            outcome.dialogue
        );
        assert!(outcome
            .dialogue
            .iter()
            .all(|text| !text.contains("怎么就你一个呢")));
        assert_eq!(outcome.handoffs.len(), 1, "{:?}", outcome.handoffs);
        let reward = script(r"task\活动\飞絮的奖励.txt");
        let mut reward_host = GateHost::solo();
        run(reward, &mut reward_host, &[]);
        assert!(!reward_host.called(r#"SendMsgToSpc("请两人组队来")"#));
    }

    #[test]
    fn solo_kill_reward_branch_keeps_personal_reward() {
        // Arrange
        let reward = script(r"task\活动\五毒虫.txt");
        let mut host = GateHost::solo();

        // Act
        run(reward, &mut host, &[("五毒虫", 1)]);

        // Assert
        assert!(host.called(r#"SendMsgToWorld("恭喜『%s』打败五毒虫，获得3万经验,50元神。")"#));
        assert!(!host.called("AddExpToTeam("), "{:?}", host.calls);
    }

    #[test]
    fn pair_dependent_scripts_keep_their_team_gate() {
        // Arrange
        let apprentice = script(r"task\师徒\拜师.txt");
        let mut host = GateHost::solo();

        // Act
        run(apprentice, &mut host, &[]);

        // Assert
        assert!(!script_allows_solo_team_gates(apprentice));
        assert!(host.called(r#"SendMsgToSpc("必须师徒2人组队")"#));
        assert!(!host.called("BecomeMaster("));
    }

    #[test]
    fn handoffs_into_pairing_or_missing_scripts_keep_the_client_gate() {
        // Arrange: 白素贞 hands off to 千年之恋奖励 (teammate items) and
        // 祈缘仙子 to the removed 真情平安夜 friend exchange.
        let bai_su_zhen = script(r"talk\杭州城\白素贞.txt");
        let qi_yuan = script(r"talk\杭州城\祈缘仙子.txt");
        let feng_lei = script(r"talk\杭州城\风雷.txt");

        // Act
        let allowed = [bai_su_zhen, qi_yuan, feng_lei].map(script_allows_solo_team_gates);

        // Assert
        assert!(bai_su_zhen.solo_team_gate_blocked && qi_yuan.solo_team_gate_blocked);
        assert_eq!(allowed, [false, false, true]);
    }

    #[test]
    fn real_team_keeps_its_source_roster_count() {
        // Arrange
        let portal = script(r"task\宝洞\传送.txt");
        let mut pair = GateHost::team(2);
        let mut full = GateHost::team(6);

        // Act
        run(portal, &mut pair, &[]);
        run(portal, &mut full, &[]);

        // Assert
        assert!(pair.called(r#"SendMsgToSpc("您的组队人数不够。")"#));
        assert!(!pair.called("LoadMap("));
        assert!(!full.called("SendMsgToSpc"));
        assert!(full.called("LoadMap("));
    }

    fn party(members: &[&str]) -> crate::party::SourcePartySnapshot {
        crate::party::SourcePartySnapshot {
            id: format!("party/{}", members[0]),
            leader: members[0].into(),
            members: members.iter().map(|member| (*member).to_string()).collect(),
        }
    }

    #[test]
    fn player_host_reports_teammates_from_authoritative_roster() {
        // Arrange
        let mut actor = PlayerState {
            name: "单机".into(),
            ..PlayerState::default()
        };
        let alone = crate::world::SourceConnectionSnapshot::default();
        let self_only = crate::world::SourceConnectionSnapshot {
            parties: vec![party(&["单机"])],
            ..Default::default()
        };
        let teamed = crate::world::SourceConnectionSnapshot {
            parties: vec![party(&["队长", "单机"])],
            ..Default::default()
        };
        let other_party = crate::world::SourceConnectionSnapshot {
            parties: vec![party(&["队长", "队员"])],
            ..Default::default()
        };

        // Act
        let mut host = PlayerTaskHost::new(&mut actor);
        let without_roster = host.actor_without_teammates();
        let answers: Vec<bool> = [&alone, &self_only, &teamed, &other_party]
            .into_iter()
            .map(|online| {
                host.online_players = Some(online);
                host.actor_without_teammates()
            })
            .collect();

        // Assert
        assert!(!without_roster, "no roster must fail closed");
        assert_eq!(answers, [true, true, false, true]);
    }

    fn gate_script(instructions: serde_json::Value) -> IrScript {
        serde_json::from_value(serde_json::json!({
            "id": "task\\单机\\组队门槛.txt",
            "runtime": "server",
            "virtual_path": "\\Task\\单机\\组队门槛.txt",
            "entry_procedure": "Main",
            "source_vm_parse_status": "source-vm-parseable",
            "source_vm_first_invalid_line": null,
            "procedure_indices": {"Main": 0},
            "instructions": instructions,
        }))
        .expect("gate fixture script")
    }

    fn six_member_gate() -> IrScript {
        let var = |name: &str| serde_json::json!({"kind": "variable", "name": name, "raw": format!("${name}")});
        let message = |line: u32, text: &str| {
            serde_json::json!({
                "op": "host_call", "source_line": line, "raw": format!("SendMsgToSpc(\"{text}\")"),
                "host_name": "SendMsgToSpc",
                "arguments": [{"kind": "string", "raw": format!("\"{text}\""), "value": text}],
            })
        };
        gate_script(serde_json::json!([
            {"op": "proc", "source_line": 1, "raw": "ProcMain", "name": "Main"},
            {"op": "host_call", "source_line": 2, "raw": "GetTeamNum($rs)", "host_name": "GetTeamNum",
             "arguments": [var("rs")]},
            {"op": "if", "source_line": 3, "raw": "If($rs != 6)", "left": var("rs"),
             "operator": {"raw": "!=", "normalized": "!="},
             "right": {"kind": "integer", "value": 6, "raw": "6"}},
            message(4, "您的组队人数不够。"),
            {"op": "return", "source_line": 5, "raw": "Return"},
            {"op": "end_if", "source_line": 6, "raw": "EndIf"},
            message(7, "进入副本"),
            {"op": "end_proc", "source_line": 8, "raw": "EndProc"},
        ]))
    }

    fn run_player(
        script: &IrScript,
        online: &crate::world::SourceConnectionSnapshot,
    ) -> Vec<String> {
        let mut actor = PlayerState {
            name: "单机".into(),
            map: "杭州城".into(),
            ..PlayerState::default()
        };
        let mut host = PlayerTaskHost::new(&mut actor);
        host.online_players = Some(online);
        let mut vm = TaskVm::new(script).expect("gate fixture VM");
        assert_eq!(
            vm.run_until_yield(&mut host).expect("run gate"),
            VmYield::Complete
        );
        let messages = host.effects.system_messages.clone();
        assert_eq!(
            vm.variables().get("rs").copied(),
            Some(source_count(online))
        );
        messages
    }

    fn source_count(online: &crate::world::SourceConnectionSnapshot) -> i64 {
        online
            .parties
            .iter()
            .find(|party| party.members.iter().any(|member| member == "单机"))
            .map_or(0, |party| party.members.len() as i64)
    }

    #[test]
    fn player_host_solo_actor_passes_while_real_team_keeps_source_count() {
        // Arrange
        let gate = six_member_gate();
        let solo = crate::world::SourceConnectionSnapshot::default();
        let pair = crate::world::SourceConnectionSnapshot {
            parties: vec![party(&["队长", "单机"])],
            ..Default::default()
        };

        // Act
        let solo_messages = run_player(&gate, &solo);
        let pair_messages = run_player(&gate, &pair);

        // Assert: the solo variable keeps the source count of zero; only the
        // gate decision changes. A real two-member team still reads 2.
        assert_eq!(solo_messages, ["进入副本"]);
        assert_eq!(pair_messages, ["您的组队人数不够。"]);
    }

    #[test]
    fn selected_catalogue_solo_team_gates_are_exactly_the_audited_sites() {
        // Arrange
        let catalogue = catalogue();

        // Act
        let mut sites: Vec<(String, u32, SoloTeamGate)> = catalogue
            .client_scripts
            .iter()
            .chain(catalogue.server_scripts.iter())
            .flat_map(|script| {
                audit(script)
                    .into_iter()
                    .map(|(line, gate)| (script.id.clone(), line, gate))
            })
            .collect();
        sites.sort_by(|left, right| (&left.0, left.1).cmp(&(&right.0, right.1)));

        // Assert
        use SoloTeamGate::{PositiveGranted as Positive, RejectionBypassed as Rejection};
        let expected: Vec<(String, u32, SoloTeamGate)> = [
            (r"talk\太湖\阴阳书生.txt", 8, Rejection),
            (r"talk\杭州城\阴阳书生.txt", 8, Rejection),
            (r"talk\杭州城\风雷.txt", 8, Rejection),
            (r"talk\武夷山秘道\飞絮.txt", 5, Positive),
            (r"task\主线任务\杜十娘奖励.txt", 9, Rejection),
            (r"task\主线任务\杜十娘奖励1.txt", 8, Rejection),
            (r"task\主线任务\阴阳书生奖励.txt", 9, Rejection),
            (r"task\宝洞\传送.txt", 11, Rejection),
            (r"task\活动\风雷的请求.txt", 10, Rejection),
            (r"task\活动\飞絮的奖励.txt", 10, Rejection),
            (r"task\物品\七宝神仙图.txt", 4, Rejection),
            (r"task\物品\七星符.txt", 3, Rejection),
            (r"task\物品\五行诀.txt", 3, Rejection),
            (r"task\物品\试炼诀.txt", 3, Rejection),
        ]
        .into_iter()
        .map(|(id, line, gate)| (id.to_string(), line, gate))
        .collect();
        let mut expected = expected;
        expected.sort_by(|left, right| (&left.0, left.1).cmp(&(&right.0, right.1)));
        assert_eq!(sites, expected);
    }
}
