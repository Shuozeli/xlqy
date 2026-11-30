//! Free guild creation (user decision 2026-11-17, an intentional divergence
//! recorded in the 2026-11-14 C++ parity review; rules: docs/gameplay-overview.md §7).
//!
//! The original guild founders, 智者 and 聚义碑 in 杭州城, only talk to players
//! at level 30 who carry a 奉天令牌 and then check fame 30 and gold 10000
//! before `RunTask("\Task\杭州城\创建帮派.txt")`, which repeats those gates
//! and charges `TakeGold(10000)` and `TakeItem("奉天令牌",1)`. Anyone may now
//! found a guild: every `If (x < n)` gate block and its query (`GetLevel`,
//! `GetItem`, `GetGold`, `GetFame`) is removed together with the two charges.
//! `CheckGroupName`, `CreateGroup`, `AddFirework(8)`, the 门派 affiliation
//! check and the name prompt stay as authored. 智者's requirement line and
//! 聚义碑's "置奉天令" line no longer describe a requirement, so the first is
//! reworded and the second removed. Each script is pinned by sha256 so a
//! changed source fails startup instead of being rewritten blindly.

use super::{matching_end_if, IrScript, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Result};

const CREATE_SCRIPT: &str = r"task\杭州城\创建帮派.txt";
const CREATE_SHA256: &str = "1a890764163ad7a4edef5e5bb0d27d0cecac30febc04f33f7ca722f0222383a4";
const SAGE_SCRIPT: &str = r"talk\杭州城\智者.txt";
const SAGE_SHA256: &str = "b45e7a0b7e6eb3585bd1e99434a469146e4a95a916ec918a524e4b3a09ccfcda";
const STELE_SCRIPT: &str = r"talk\杭州城\聚义碑.txt";
const STELE_SHA256: &str = "8d51ed1c657c890c45aa2866ff8e91130531f0f48123ab285d184f89d7c3f449";

const GATE_QUERIES: [&str; 4] = ["GetLevel", "GetItem", "GetGold", "GetFame"];
const CHARGES: [&str; 2] = ["TakeGold", "TakeItem"];
const SAGE_REQUIREMENT: &str = "成立帮派目前比较简单，只要<color=255,128,0>30声望</color>和<color=255,128,0>10000金钱</color>即可。";
pub(super) const SAGE_FREE_TEXT: &str = "成立帮派目前非常简单，只要起一个响亮的帮派名称即可。";
const STELE_TOKEN_LINE: &str = "若要开启帝王天命之数，则需置奉天令于聚义碑中.";

impl TaskIrCatalogue {
    pub(super) fn install_free_guild_creation(&mut self) -> Result<()> {
        let create = pinned(&mut self.server_scripts, CREATE_SCRIPT, CREATE_SHA256)?;
        remove_gates(create)?;
        ensure_hosts(create, &["CheckGroupName", "CreateGroup", "AddFirework"])?;

        let sage = pinned(&mut self.client_scripts, SAGE_SCRIPT, SAGE_SHA256)?;
        remove_gates(sage)?;
        reword_dialogue(sage, SAGE_REQUIREMENT, Some(SAGE_FREE_TEXT))?;
        ensure_hosts(
            sage,
            &[
                "GetMenpai",
                "InputValue",
                "GetInput",
                "CompString",
                "SetGroupName",
            ],
        )?;

        let stele = pinned(&mut self.client_scripts, STELE_SCRIPT, STELE_SHA256)?;
        remove_gates(stele)?;
        reword_dialogue(stele, STELE_TOKEN_LINE, None)?;
        ensure_hosts(
            stele,
            &[
                "GetMenpai",
                "InputValue",
                "GetInput",
                "CompString",
                "SetGroupName",
            ],
        )
    }
}

fn pinned<'a>(scripts: &'a mut [IrScript], id: &str, sha256: &str) -> Result<&'a mut IrScript> {
    let script = scripts
        .iter_mut()
        .find(|script| script.id == id)
        .ok_or_else(|| anyhow!("missing {id}"))?;
    ensure!(
        script.source.sha256 == sha256,
        "{id} source script changed; review free guild creation"
    );
    ensure!(
        script.label_indices.is_empty()
            && script.procedure_indices.len() == 1
            && script.procedure_indices.get("Main") == Some(&0),
        "{id} is no longer a single Main procedure"
    );
    Ok(script)
}

/// Drop every `If (x < n)` block, the gate queries and the charges.
fn remove_gates(script: &mut IrScript) -> Result<()> {
    let instructions = &script.instructions;
    let mut keep = vec![true; instructions.len()];
    let mut index = 0;
    while index < instructions.len() {
        let instruction = &instructions[index];
        if instruction.op == "if" && instruction.operator.normalized == "<" {
            let end = matching_end_if(instructions, index)
                .ok_or_else(|| anyhow!("{} gate If has no EndIf", script.id))?;
            keep[index..=end].fill(false);
            index = end + 1;
            continue;
        }
        if instruction.op == "host_call"
            && (GATE_QUERIES.contains(&instruction.host_name.as_str())
                || CHARGES.contains(&instruction.host_name.as_str()))
        {
            keep[index] = false;
        }
        index += 1;
    }
    let mut kept = keep.iter();
    script
        .instructions
        .retain(|_| *kept.next().expect("one flag per instruction"));
    refresh_counts(script);
    Ok(())
}

fn reword_dialogue(script: &mut IrScript, text: &str, replacement: Option<&str>) -> Result<()> {
    let index = script
        .instructions
        .iter()
        .position(|instruction| instruction.op == "dialogue" && instruction.text == text)
        .ok_or_else(|| anyhow!("{} has no dialogue {text}", script.id))?;
    match replacement {
        Some(replacement) => {
            let line = &mut script.instructions[index];
            line.text = replacement.into();
            line.raw = line.raw.replace(text, replacement);
            let argument = line
                .arguments
                .iter_mut()
                .find(|argument| argument.string() == Some(text))
                .ok_or_else(|| anyhow!("{} dialogue has no text argument", script.id))?;
            argument.raw = format!("\"{replacement}\"");
            argument.value = replacement.into();
        }
        None => {
            script.instructions.remove(index);
        }
    }
    refresh_counts(script);
    Ok(())
}

/// The remaining host calls are exactly the expected structural ones.
fn ensure_hosts(script: &IrScript, expected: &[&str]) -> Result<()> {
    let hosts: Vec<_> = script
        .instructions
        .iter()
        .filter(|instruction| instruction.op == "host_call")
        .map(|instruction| instruction.host_name.as_str())
        .collect();
    ensure!(
        hosts == expected,
        "{} free guild creation left hosts {hosts:?}",
        script.id
    );
    Ok(())
}

fn refresh_counts(script: &mut IrScript) {
    let mut counts = std::collections::HashMap::new();
    for instruction in &script.instructions {
        *counts.entry(instruction.op.clone()).or_insert(0) += 1;
    }
    script.operation_counts = counts;
}
