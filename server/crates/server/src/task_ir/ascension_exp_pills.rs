//! The 飞升丹 no longer grant 经验丹 (user decision 2026-11-22; see
//! docs/new-character-starter-pack.md).
//!
//! The 新手大礼包's 3 经验丹 are the only ones a new character gets. The
//! source 一次 (`特殊道具\一次飞升丹.txt`), 二次 and 三次飞升丹 scripts each
//! end their ascension branches with `GiveItem("经验丹", 5/32/81, 1)`; those
//! calls become comments so the branches keep every other grant (the next
//! 飞升丹, 三次飞升丹's `AddExp(96938888)`) and their source line numbers.
//! 四次飞升丹 grants no 经验丹 and is untouched. Each script is pinned by
//! sha256, and the exact source quantities are checked, so a changed source
//! fails startup instead of being rewritten blindly.

use super::TaskIrCatalogue;
use anyhow::{anyhow, ensure, Result};

/// (script, sha256, source 经验丹 quantity, branches that grant it).
const SCRIPTS: [(&str, &str, i64, usize); 3] = [
    (
        xlqy3_shared::tr!(r"task\特殊道具\一次飞升丹.txt"),
        "75dc9ea6322b506bc3c8dce9116eb65af1fe5c02aec62902a99130f5e6ab1d21",
        5,
        2,
    ),
    (
        xlqy3_shared::tr!(r"task\物品\二次飞升丹.txt"),
        "2cde027a190109a94f47bc411b3a01e61cc0ca0806ab1b9258af9a9cba8a1516",
        32,
        2,
    ),
    (
        xlqy3_shared::tr!(r"task\物品\三次飞升丹.txt"),
        "61f1026230787ac0aa311b800633482f35afde933b8570c86e688cd11d66ef77",
        81,
        2,
    ),
];

#[cfg(test)]
pub(crate) fn scripts() -> impl Iterator<Item = &'static str> {
    SCRIPTS.iter().map(|(script, ..)| *script)
}

impl TaskIrCatalogue {
    pub(super) fn remove_ascension_exp_pills(&mut self) -> Result<()> {
        let pill = super::exp_pill::EXP_PILL_ITEM;
        for (id, sha256, quantity, branches) in SCRIPTS {
            let script = self
                .server_scripts
                .iter_mut()
                .find(|script| script.id == id)
                .ok_or_else(|| anyhow!("missing {id}"))?;
            ensure!(
                script.source.sha256 == sha256,
                "{id} source script changed; review the removed exp pill grant"
            );
            let mut removed = 0;
            for instruction in &mut script.instructions {
                if instruction.op != "host_call"
                    || instruction.host_name != "GiveItem"
                    || instruction
                        .arguments
                        .first()
                        .and_then(|argument| argument.string())
                        != Some(pill)
                {
                    continue;
                }
                ensure!(
                    instruction
                        .arguments
                        .get(1)
                        .and_then(|argument| argument.integer())
                        == Some(quantity),
                    "{id} no longer grants {quantity} exp pills"
                );
                instruction.op = "comment".into();
                instruction.host_name.clear();
                instruction.arguments.clear();
                instruction.raw = format!("// {} (exp pill grant removed)", instruction.raw.trim());
                removed += 1;
            }
            ensure!(
                removed == branches,
                "{id} has {removed} exp pill grants, expected {branches}"
            );
            let mut counts = std::collections::HashMap::new();
            for instruction in &script.instructions {
                *counts.entry(instruction.op.clone()).or_insert(0) += 1;
            }
            script.operation_counts = counts;
        }
        Ok(())
    }
}
