//! 欧冶子 Proc A 强化装备 → 我想要进行装备强化 ends with the selected *client*
//! host `EnhanceItem()` (GameClient Function.cpp:1008-1014). On the original
//! client that host opens the 生活技能 window and `KmCombined::EnhanceItem`
//! (Combined.cpp:1299-1319) asks
//! `第N步强化需要消耗：…确定开始强化吗？`; nothing is spent yet. Only the
//! OK button (`RealEnhanceItem`) plays the effect and runs
//! `\Talk\主角\强化.txt` (`Sleep(75)` then `RunTask("\task\活动\装备强化.txt")`),
//! whose *server* `EnhanceItem()` performs the enhancement.
//!
//! The remake executes client scripts on the server, where `EnhanceItem` is
//! the server host, so the single client-script call is renamed to
//! [`PROMPT_HOST`]: the session then sends the confirmation, and the OK
//! answer (`C2sCraft { action: ENHANCE_ACTION }`) runs [`CONFIRM_SCRIPT`].
//!
//! Owner decisions 2026-11-23 (player bugs #9, #14):
//! * Proc A keeps only its `EnhanceItem()`: 欧冶子's intro Talk, the
//!   说明/强化 Select with its five explanation Talks, and 「好吧，那我们就开始
//!   强化吧」 are dropped, so 强化装备 (already the first Main choice) goes
//!   straight to the cost prompt. The rules stay in the activity-hub guide.
//! * The OK script loses its `Sleep(75)` (the 3 s `SetSpeed(3, "强化")`
//!   读条), so `RunTask("\task\活动\装备强化.txt")` enhances at once.

use super::{IrScript, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Result};

const OUYEZI_SCRIPT: &str = r"talk\杭州城\欧冶子.txt";

fn recount(script: &mut IrScript) {
    let mut counts = std::collections::HashMap::new();
    let mut procedures = std::collections::HashMap::new();
    for (index, instruction) in script.instructions.iter().enumerate() {
        *counts.entry(instruction.op.clone()).or_insert(0) += 1;
        if instruction.op == "proc" {
            procedures.insert(instruction.name.clone(), index);
        }
    }
    script.operation_counts = counts;
    script.procedure_indices = procedures;
}

/// Proc A becomes `Proc A / EnhanceItem() / EndProc`.
fn trim_enhance_proc(script: &mut IrScript) -> Result<()> {
    ensure!(
        script.label_indices.is_empty(),
        "the Ouyezi script has labels; review the enhance-equipment trim"
    );
    let start = *script
        .procedure_indices
        .get("A")
        .ok_or_else(|| anyhow!("the Ouyezi script has no Proc A"))?;
    let end = script.instructions[start..]
        .iter()
        .position(|instruction| instruction.op == "end_proc")
        .map(|offset| start + offset)
        .ok_or_else(|| anyhow!("the Ouyezi Proc A has no EndProc"))?;
    let calls: Vec<usize> = (start + 1..end)
        .filter(|index| script.instructions[*index].host_name == SERVER_HOST)
        .collect();
    ensure!(
        calls.len() == 1 && calls[0] + 1 == end,
        "the Ouyezi Proc A must end with its one EnhanceItem()"
    );
    script.instructions.drain(start + 1..calls[0]);
    recount(script);
    Ok(())
}

pub(super) const PROMPT_HOST: &str = "PromptEnhanceItem";
/// `RealEnhanceItem`'s `GpScript->Load("\\Talk\\主角\\强化.txt")`.
pub(crate) const CONFIRM_SCRIPT: &str = xlqy3_shared::tr!(r"talk\主角\强化.txt");
const SERVER_HOST: &str = "EnhanceItem";

impl TaskIrCatalogue {
    pub(super) fn install_ouyezi_enhance_prompt(&mut self) -> Result<()> {
        let ouyezi = self
            .client_scripts
            .iter_mut()
            .find(|script| script.id == OUYEZI_SCRIPT)
            .ok_or_else(|| anyhow!("missing {OUYEZI_SCRIPT}"))?;
        trim_enhance_proc(ouyezi)?;
        let mut renamed = 0;
        for script in &mut self.client_scripts {
            for instruction in &mut script.instructions {
                if instruction.host_name == SERVER_HOST {
                    instruction.host_name = PROMPT_HOST.into();
                    instruction.raw = format!("{PROMPT_HOST}()");
                    renamed += 1;
                }
            }
        }
        ensure!(
            renamed == 1,
            "expected the one selected client EnhanceItem() (Ouyezi), found {renamed}"
        );
        let confirm = self
            .client_scripts
            .iter_mut()
            .find(|script| script.id == CONFIRM_SCRIPT)
            .ok_or_else(|| anyhow!("missing {CONFIRM_SCRIPT}"))?;
        let sleeps = confirm
            .instructions
            .iter()
            .filter(|instruction| instruction.host_name == "Sleep")
            .count();
        ensure!(
            sleeps == 1,
            "{CONFIRM_SCRIPT} must have its one Sleep(75) cast bar"
        );
        confirm
            .instructions
            .retain(|instruction| instruction.host_name != "Sleep");
        recount(confirm);
        Ok(())
    }
}
