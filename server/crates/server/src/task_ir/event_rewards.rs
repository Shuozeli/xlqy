//! The task scripts that pay a character so many times a day
//! ([`crate::daily_limits`]).
//!
//! Whoever has had enough is told so before anything happens, and keeps what
//! he would have used up. `物品\特制爆竹.txt` and `物品\寻宝锄.txt` stopped at
//! 100 times, the first only after the firecracker was gone; that check goes.

use super::eight_immortals::{call, find, is_call, place, stop, when};
use super::{IrArgument, IrInstruction, IrScript, PlayerTaskHost, SourceVarList, TaskIrCatalogue};
use crate::daily_limits::{Daily, ASK, CLAIM, DAY, REFUSED};
use anyhow::{anyhow, ensure, Result};
use xlqy3_shared::tr;

pub(super) const FIRECRACKER: &str = tr!(r"task\物品\特制爆竹.txt");
pub(super) const HOE: &str = tr!(r"task\物品\寻宝锄.txt");
pub(super) const TOKENS: &str = tr!(r"task\活动\幽冥令兑换奖励.txt");
pub(super) const STRANGER: &str = tr!(r"task\活动\元旦怪人放怪.txt");
pub(super) const ARSONIST: &str = tr!(r"task\活动\可疑的放火人.txt");
pub(super) const FIELD: &str = tr!(r"task\活动\护田出怪.txt");

pub(super) const DRUGS: &str = tr!(r"task\活动\缉毒奖励.txt");
/// 红娘 sends an invitation to everybody online, and one line tells the
/// server of the wedding.
pub(super) const INVITATIONS: [&str; 2] = [
    tr!(r"task\结婚\发放菊请柬.txt"),
    tr!(r"task\结婚\发放兰请柬.txt"),
];

/// `host` asks for `more` of `daily`.
fn ask(host: &str, daily: Daily, more: i64, line: u32) -> Result<IrInstruction> {
    let mut asked = call(host, line)?;
    asked.arguments = vec![
        IrArgument {
            kind: "string".into(),
            value: daily.key().into(),
            ..IrArgument::default()
        },
        IrArgument {
            kind: "integer".into(),
            value: more.into(),
            ..IrArgument::default()
        },
    ];
    Ok(asked)
}

/// Put `ours` in the place of the instructions `at`, and let the procedures
/// behind them begin where they now are.
pub(super) fn replace(
    script: &mut IrScript,
    at: std::ops::Range<usize>,
    ours: Vec<IrInstruction>,
) -> Result<()> {
    ensure!(script.label_indices.is_empty(), "{} has labels", script.id);
    let (gone, added) = (at.len(), ours.len());
    for begins in script.procedure_indices.values_mut() {
        if *begins >= at.end {
            *begins = *begins - gone + added;
        }
    }
    script.instructions.splice(at, ours);
    script.operation_counts.clear();
    for line in &script.instructions {
        let count = script.operation_counts.entry(line.op.clone());
        *count.or_insert(0) += 1;
    }
    Ok(())
}

/// Before the instruction `at`, `host` asks for `more` of `daily`; whoever is
/// refused goes no further, after `then`.
fn ask_before(
    script: &mut IrScript,
    at: usize,
    host: &str,
    daily: Daily,
    more: i64,
    mut then: Vec<IrInstruction>,
) -> Result<()> {
    let line = script.instructions[at].source_line;
    then.push(stop(line)?);
    let mut ours = vec![ask(host, daily, more, line)?];
    ours.extend(when(REFUSED, 1, line, then)?);
    replace(script, at..at, ours)
}

/// Take away the source's own check of the count for `times` a day. Returns
/// where it stood.
fn drop_the_old_check(script: &mut IrScript, times: i64) -> Result<usize> {
    let old = place(script, |line| is_call(line, "GetTaskValue"))?;
    let check: Vec<_> = script.instructions[old..].iter().take(5).collect();
    let ops: Vec<_> = check.iter().map(|line| line.op.as_str()).collect();
    ensure!(
        ops == ["host_call", "if", "host_call", "return", "end_if"]
            && check[1].operator.normalized == ">="
            && check[1].right.value == times,
        "{} counts in another way; review the daily limits",
        script.id
    );
    replace(script, old..old + 5, Vec::new())?;
    Ok(old)
}

impl TaskIrCatalogue {
    pub(super) fn install_daily_event_rewards(&mut self) -> Result<()> {
        // The firecracker's old check stands behind the use, in the last
        // procedure. Ours comes behind the check of the level, and keeps the
        // firecracker the way that one does.
        let script = find(&mut self.server_scripts, FIRECRACKER)?;
        drop_the_old_check(script, 100)?;
        let at = place(script, |line| is_call(line, "GetNpcNum"))?;
        let keep_it = (script.instructions[..at].iter())
            .find(|line| is_call(line, "UseItem"))
            .ok_or_else(|| anyhow!("{FIRECRACKER} refuses no level"))?
            .clone();
        ask_before(script, at, ASK, Daily::Beast, 1, vec![keep_it])?;

        let script = find(&mut self.server_scripts, HOE)?;
        let at = drop_the_old_check(script, 100)?;
        ask_before(script, at, ASK, Daily::Weeding, 1, Vec::new())?;

        // Nothing is used up for these, and the reward counts when it is paid.
        let script = find(&mut self.server_scripts, STRANGER)?;
        let at = place(script, |line| is_call(line, "HideNpc"))?;
        ask_before(script, at, ASK, Daily::Stranger, 1, Vec::new())?;

        self.claim_before_the_item_goes(TOKENS, Daily::Tokens)?;
        self.claim_before_the_item_goes(ARSONIST, Daily::ArsonCall)?;
        self.claim_before_the_item_goes(FIELD, Daily::FarmCall)?;
        for id in INVITATIONS {
            let script = find(&mut self.server_scripts, id)?;
            let at = place(script, |line| is_call(line, "TakeGold"))?;
            ask_before(script, at, CLAIM, Daily::Invitations, 1, Vec::new())?;
        }
        self.count_the_drug_task()
    }

    /// `缉毒奖励.txt` asks at every step whether the task was done today, and
    /// nothing ever counted it. It is done when it gives the 赃物.
    fn count_the_drug_task(&mut self) -> Result<()> {
        let script = find(&mut self.server_scripts, DRUGS)?;
        let at = drop_the_old_check(script, 1)?;
        ask_before(script, at, ASK, Daily::Drugs, 1, Vec::new())?;
        let loot = tr!("赃物");
        let gives = |line: &IrInstruction| {
            is_call(line, "GiveItem") && line.arguments[0].string() == Some(loot)
        };
        let ends: Vec<_> = (0..script.instructions.len())
            .filter(|at| gives(&script.instructions[*at]))
            .collect();
        ensure!(ends.len() == 2, "{DRUGS} ends in another way");
        for at in ends.into_iter().rev() {
            let line = script.instructions[at].source_line;
            replace(script, at..at, vec![ask(CLAIM, Daily::Drugs, 1, line)?])?;
        }
        Ok(())
    }

    /// `id` takes one kind of item, after all its own checks.
    fn claim_before_the_item_goes(&mut self, id: &str, daily: Daily) -> Result<()> {
        let script = find(&mut self.server_scripts, id)?;
        let at = place(script, |line| is_call(line, "TakeItem"))?;
        ask_before(script, at, CLAIM, daily, 1, Vec::new())
    }
}

impl PlayerTaskHost<'_> {
    /// [`ASK`] and [`CLAIM`].
    pub(super) fn ask_daily(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<()> {
        let mut arguments = instruction.arguments.iter();
        let daily = (arguments.next().and_then(IrArgument::string))
            .and_then(Daily::of)
            .ok_or_else(|| anyhow!("{} asks for nothing", instruction.raw))?;
        let more = (arguments.next().and_then(IrArgument::integer))
            .and_then(|more| i32::try_from(more).ok())
            .ok_or_else(|| anyhow!("{} asks for no number", instruction.raw))?;
        let told = daily.no_more(self.player, more);
        variables.insert(REFUSED.into(), i64::from(told.is_some()));
        if told.is_none() && instruction.host_name == CLAIM {
            self.mutated |=
                crate::task_state::adjust_source_value(self.player, DAY, daily.key(), more)?;
        }
        self.effects.system_messages.extend(told);
        Ok(())
    }
}
