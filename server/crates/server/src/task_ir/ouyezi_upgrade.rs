//! 欧冶子 Proc B 升级装备 → 我要升级装备 opens the one-step upgrade preview
//! (user decision 2026-11-16, docs/equipment-system-design.md).
//!
//! The original `talk\杭州城\欧冶子.txt` answers 我要升级装备 with a 60/70/80
//! tier menu and a class table that hand off to
//! `\Task\活动\{60,70,80}级{class}.txt`. That whole `If($S == 2)` body is
//! replaced by one synthesized `OpenEquipmentUpgrade()` host call followed by
//! the block's original `Return`; the server then sends the plan for the
//! craft-slot item (`crate::equipment_lines`). 强化装备 (Proc A) and the
//! 升级宝石 explanation are untouched. The original tier scripts stay in the IR
//! but are no longer reachable from 欧冶子.

use super::{matching_end_if, IrArgument, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Result};

pub(super) const OPEN_HOST: &str = "OpenEquipmentUpgrade";
const OUYEZI_SCRIPT: &str = r"talk\杭州城\欧冶子.txt";
const OUYEZI_SHA256: &str = "d2593bcffe57afdf6b23e89051fdb50955b939da69989d8de2657390d87d8ec7";

impl TaskIrCatalogue {
    pub(super) fn install_ouyezi_upgrade_window(&mut self) -> Result<()> {
        let script = self
            .client_scripts
            .iter_mut()
            .find(|script| script.id == OUYEZI_SCRIPT)
            .ok_or_else(|| anyhow!("missing {OUYEZI_SCRIPT}"))?;
        ensure!(
            script.source.sha256 == OUYEZI_SHA256,
            "欧冶子 source script changed; review the equipment upgrade window"
        );
        let instructions = &script.instructions;
        let title = instructions
            .iter()
            .position(|instruction| {
                instruction.host_name == "ChoiceTitle"
                    && instruction.arguments.first().and_then(IrArgument::string)
                        == Some(xlqy3_shared::tr!("装备升级"))
            })
            .ok_or_else(|| anyhow!("欧冶子 has no 装备升级 menu"))?;
        let guard = title
            .checked_sub(1)
            .filter(|index| {
                let head = &instructions[*index];
                head.op == "if" && head.left.name == "S" && head.right.value == 2
            })
            .ok_or_else(|| anyhow!("欧冶子 装备升级 menu is not the If($S == 2) body"))?;
        let end = matching_end_if(instructions, guard)
            .ok_or_else(|| anyhow!("欧冶子 If($S == 2) has no EndIf"))?;
        let ret = end - 1;
        ensure!(
            instructions[ret].op == "return" && end + 1 < instructions.len(),
            "欧冶子 If($S == 2) does not end with Return"
        );
        for index in script
            .procedure_indices
            .values()
            .chain(script.label_indices.values())
        {
            ensure!(
                *index < title,
                "欧冶子 has a procedure or label inside the upgrade menu"
            );
        }
        let mut open = instructions[title].clone();
        open.host_name = OPEN_HOST.into();
        open.arguments.clear();
        open.raw = format!("{OPEN_HOST}()");
        open.source_line = instructions
            .iter()
            .map(|instruction| instruction.source_line)
            .max()
            .unwrap_or(0)
            + 1;
        open.source_vm_reachable = true;
        let mut rewritten = instructions[..title].to_vec();
        rewritten.push(open);
        rewritten.extend(instructions[ret..].iter().cloned());
        script.instructions = rewritten;
        let mut counts = std::collections::HashMap::new();
        for instruction in &script.instructions {
            *counts.entry(instruction.op.clone()).or_insert(0) += 1;
        }
        script.operation_counts = counts;
        Ok(())
    }
}
