//! Runtime handler for task scripts that pay a character so many times a day
//! ([`crate::daily_limits`]). The `AskDailyLimit` / `ClaimDailyLimit` calls are
//! authored directly in `data/scripts/**/*.xlqy`.

use super::{IrArgument, IrInstruction, PlayerTaskHost, SourceVarList};
use crate::daily_limits::{Daily, CLAIM, DAY, REFUSED};
use anyhow::{anyhow, Result};
#[cfg(test)]
use xlqy3_shared::tr;

#[cfg(test)]
pub(super) const FIRECRACKER: &str = tr!(r"task\物品\特制爆竹.txt");
#[cfg(test)]
pub(super) const HOE: &str = tr!(r"task\物品\寻宝锄.txt");
#[cfg(test)]
pub(super) const TOKENS: &str = tr!(r"task\活动\幽冥令兑换奖励.txt");
#[cfg(test)]
pub(super) const STRANGER: &str = tr!(r"task\活动\元旦怪人放怪.txt");
#[cfg(test)]
pub(super) const ARSONIST: &str = tr!(r"task\活动\可疑的放火人.txt");
#[cfg(test)]
pub(super) const FIELD: &str = tr!(r"task\活动\护田出怪.txt");
#[cfg(test)]
pub(super) const DRUGS: &str = tr!(r"task\活动\缉毒奖励.txt");
#[cfg(test)]
pub(super) const INVITATIONS: [&str; 2] = [
    tr!(r"task\结婚\发放菊请柬.txt"),
    tr!(r"task\结婚\发放兰请柬.txt"),
];

impl PlayerTaskHost<'_> {
    /// `AskDailyLimit` and `ClaimDailyLimit`.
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
