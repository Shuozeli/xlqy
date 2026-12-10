//! The 藏珍阁 category menu has no 钥匙 row (user decision 2026-11-22; see
//! `shop::delisted_keys` and docs/rewards-core.md).
//!
//! `talk\主角\藏珍阁.txt` adds nine `AddChoice` rows and dispatches on the
//! 1-based `GetChoice($S)` index. The 钥匙 page no longer exists, so its
//! `AddChoice("钥匙")` row and its `If ($S == 5)` block are removed and every
//! later `If ($S == n)` is renumbered to `n - 1`, keeping each remaining row
//! on its own page. The script is pinned by sha256 so a changed source fails
//! startup instead of being rewritten blindly.

use super::{matching_end_if, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Result};

pub(super) const CASH_MENU_SCRIPT: &str = xlqy3_shared::tr!(r"talk\主角\藏珍阁.txt");
const CASH_MENU_SHA256: &str = "16ca865fa8b6a404c7d57bb567f2c1712ad12b260625f3b0d3cdfee4cddd019d";
const KEY_LABEL: &str = xlqy3_shared::tr!("钥匙");
const KEY_PAGE: &str = xlqy3_shared::tr!(r"\Shop\藏珍阁\钥匙.txt");

impl TaskIrCatalogue {
    pub(super) fn install_cash_menu_without_keys(&mut self) -> Result<()> {
        let script = self
            .client_scripts
            .iter_mut()
            .find(|script| script.id == CASH_MENU_SCRIPT)
            .ok_or_else(|| anyhow!("missing {CASH_MENU_SCRIPT}"))?;
        ensure!(
            script.source.sha256 == CASH_MENU_SHA256,
            "{CASH_MENU_SCRIPT} source script changed; review the key delisting"
        );
        let rows = script
            .instructions
            .iter()
            .filter(|instruction| instruction.host_name == "AddChoice")
            .collect::<Vec<_>>();
        let key_row = rows
            .iter()
            .position(|instruction| {
                instruction
                    .arguments
                    .first()
                    .and_then(|argument| argument.string())
                    == Some(KEY_LABEL)
            })
            .ok_or_else(|| anyhow!("{CASH_MENU_SCRIPT} has no {KEY_LABEL} row"))?;
        let key_choice = i64::try_from(key_row + 1)?;

        let add_choice = script
            .instructions
            .iter()
            .position(|instruction| {
                instruction.host_name == "AddChoice"
                    && instruction
                        .arguments
                        .first()
                        .and_then(|argument| argument.string())
                        == Some(KEY_LABEL)
            })
            .expect("found above");
        script.instructions.remove(add_choice);

        let key_block = script
            .instructions
            .iter()
            .position(|instruction| is_choice_test(instruction, key_choice))
            .ok_or_else(|| anyhow!("{CASH_MENU_SCRIPT} has no If ($S == {key_choice})"))?;
        let end = matching_end_if(&script.instructions, key_block)
            .ok_or_else(|| anyhow!("{CASH_MENU_SCRIPT} key block has no EndIf"))?;
        ensure!(
            script.instructions[key_block..=end]
                .iter()
                .any(|instruction| {
                    instruction.host_name == "ShowItemShop"
                        && instruction
                            .arguments
                            .first()
                            .and_then(|argument| argument.string())
                            == Some(KEY_PAGE)
                }),
            "{CASH_MENU_SCRIPT} choice {key_choice} no longer opens {KEY_PAGE}"
        );
        script.instructions.drain(key_block..=end);

        for instruction in &mut script.instructions {
            if instruction.op == "if"
                && instruction.operator.normalized == "=="
                && instruction.left.kind == "variable"
                && instruction.left.name == "S"
                && instruction.right.kind == "integer"
                && instruction.right.value > key_choice
            {
                let renumbered = instruction.right.value - 1;
                instruction.raw = format!("If ($S == {renumbered})");
                instruction.right.raw = renumbered.to_string();
                instruction.right.value = renumbered;
            }
        }
        let mut counts = std::collections::HashMap::new();
        for instruction in &script.instructions {
            *counts.entry(instruction.op.clone()).or_insert(0) += 1;
        }
        script.operation_counts = counts;
        Ok(())
    }
}

fn is_choice_test(instruction: &super::IrInstruction, choice: i64) -> bool {
    instruction.op == "if"
        && instruction.operator.normalized == "=="
        && instruction.left.kind == "variable"
        && instruction.left.name == "S"
        && instruction.right.kind == "integer"
        && instruction.right.value == choice
}
