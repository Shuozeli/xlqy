//! The 藏珍阁 category menu has no row for a page that `shop_changes.json`
//! removes (`removed_pages`; docs/shop-changes.md).
//!
//! `talk\主角\藏珍阁.txt` adds one `AddChoice` row per page and dispatches on
//! the 1-based `GetChoice($S)` index. For a removed page its `AddChoice` row
//! and its `If ($S == n)` block go, and every later `If ($S == m)` becomes
//! `m - 1`, so each remaining row keeps opening its own page. The script is
//! pinned by sha256 so a changed source fails startup instead of being
//! rewritten blindly.

use super::{matching_end_if, IrScript, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Context, Result};

pub(super) const CASH_MENU_SCRIPT: &str = xlqy3_shared::tr!(r"talk\主角\藏珍阁.txt");
const CASH_MENU_SHA256: &str = "16ca865fa8b6a404c7d57bb567f2c1712ad12b260625f3b0d3cdfee4cddd019d";

impl TaskIrCatalogue {
    /// `pages` are shop ids such as `cash/藏珍阁/钥匙`.
    pub(super) fn remove_cash_menu_pages(&mut self, pages: &[String]) -> Result<()> {
        if pages.is_empty() {
            return Ok(());
        }
        let script = self
            .client_scripts
            .iter_mut()
            .find(|script| script.id == CASH_MENU_SCRIPT)
            .ok_or_else(|| anyhow!("missing {CASH_MENU_SCRIPT}"))?;
        ensure!(
            script.source.sha256 == CASH_MENU_SHA256,
            "{CASH_MENU_SCRIPT} source script changed; review the removed pages"
        );
        for page in pages {
            remove_page(script, page)
                .with_context(|| format!("remove {page} from {CASH_MENU_SCRIPT}"))?;
        }
        let mut counts = std::collections::HashMap::new();
        for instruction in &script.instructions {
            *counts.entry(instruction.op.clone()).or_insert(0) += 1;
        }
        script.operation_counts = counts;
        Ok(())
    }
}

fn remove_page(script: &mut IrScript, page: &str) -> Result<()> {
    let file = page
        .strip_prefix("cash/")
        .map(|path| format!(r"\Shop\{}.txt", path.replace('/', r"\")))
        .context("not a cash page")?;
    let (block, end, choice) = script
        .instructions
        .iter()
        .enumerate()
        .filter_map(|(index, instruction)| Some((index, tested_choice(instruction)?)))
        .find_map(|(index, choice)| {
            let end = matching_end_if(&script.instructions, index)?;
            script.instructions[index..=end]
                .iter()
                .any(|instruction| {
                    instruction.host_name == "ShowItemShop"
                        && instruction
                            .arguments
                            .first()
                            .and_then(|argument| argument.string())
                            == Some(file.as_str())
                })
                .then_some((index, end, choice))
        })
        .with_context(|| format!("no choice opens {file}"))?;
    script.instructions.drain(block..=end);

    let row = script
        .instructions
        .iter()
        .enumerate()
        .filter(|(_, instruction)| instruction.host_name == "AddChoice")
        .nth(usize::try_from(choice - 1)?)
        .map(|(index, _)| index)
        .with_context(|| format!("no row for choice {choice}"))?;
    script.instructions.remove(row);

    for instruction in &mut script.instructions {
        if tested_choice(instruction).is_some_and(|tested| tested > choice) {
            let renumbered = instruction.right.value - 1;
            instruction.raw = format!("If ($S == {renumbered})");
            instruction.right.raw = renumbered.to_string();
            instruction.right.value = renumbered;
        }
    }
    Ok(())
}

/// `n` of `If ($S == n)`.
fn tested_choice(instruction: &super::IrInstruction) -> Option<i64> {
    (instruction.op == "if"
        && instruction.operator.normalized == "=="
        && instruction.left.kind == "variable"
        && instruction.left.name == "S"
        && instruction.right.kind == "integer")
        .then_some(instruction.right.value)
}
