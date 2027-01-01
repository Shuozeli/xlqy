//! Every task of a couple that gives a reward pays each character once.
//!
//! `PayCoupleRewardOnce` and `HadWeddingRing` are authored directly in
//! `data/scripts/task/{情侣任务,结婚}/*.xlqy`.

use super::{IrArgument, IrInstruction, PlayerTaskHost, SourceVarList};
use anyhow::{Context, Result};
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::tr;

/// The script of each reward, and its task.
#[cfg(test)]
pub(super) const REWARDS: [(&str, &str); 5] = [
    (tr!(r"task\情侣任务\宝藏尽现的奖励.txt"), tr!("宝藏尽现")),
    (tr!(r"task\情侣任务\斩除蝎妖的奖励.txt"), tr!("斩除蝎妖")),
    (tr!(r"task\情侣任务\唤醒爱宠奖励.txt"), tr!("唤醒爱宠")),
    (tr!(r"task\情侣任务\双宿双栖奖励.txt"), tr!("双宿双栖")),
    (tr!(r"task\情侣任务\感受平淡奖励.txt"), tr!("感受平淡")),
];
/// Notes that the reward is paid, or tells that it was.
pub(super) const PAY_ONCE: &str = "PayCoupleRewardOnce";
/// The script variable that is 1 for whoever had the reward before.
const PAID_BEFORE: &str = "PaidBefore";
/// Where a character keeps which rewards it had.
pub(super) const SECTION: &str = "CoupleRewards";

/// The script that orders the ring of the wedding, and its task.
#[cfg(test)]
pub(super) const RING_ORDER: &str = tr!(r"task\结婚\订做钻戒.txt");
pub(super) const RING: &str = tr!("结婚戒指");
/// The state of `RING` once the ring is given.
const RING_GIVEN: i32 = 2;
/// Asks whether the character had its ring before an ascension.
pub(super) const HAD_RING: &str = "HadWeddingRing";

/// Forget every task, as an ascension does, but not that the ring of the
/// wedding was given.
pub(super) fn forget_tasks(player: &mut PlayerState) -> Result<()> {
    if crate::task_state::source_log(player, RING) >= RING_GIVEN {
        crate::task_state::set_source_value(player, SECTION, RING, 1)?;
    }
    crate::task_state::clear_source_task_data(player)
}

impl PlayerTaskHost<'_> {
    pub(super) fn pay_couple_reward_once(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<()> {
        let task = (instruction.arguments.first())
            .and_then(IrArgument::string)
            .context("which reward of a couple?")?;
        let before = crate::task_state::source_value(self.player, SECTION, task) > 0;
        variables.insert(PAID_BEFORE.into(), i64::from(before));
        if before {
            self.effects.system_messages.push(tr!(
                "{}的奖励每人只能领一次，您已经领过了，任务照样算完成",
                task
            ));
        } else {
            self.mutated |= crate::task_state::set_source_value(self.player, SECTION, task, 1)?;
        }
        Ok(())
    }

    pub(super) fn had_wedding_ring(&mut self, variables: &mut SourceVarList) {
        let before = crate::task_state::source_value(self.player, SECTION, RING) > 0;
        variables.insert(PAID_BEFORE.into(), i64::from(before));
        if before {
            self.effects.system_messages.push(
                tr!("您已经领过结婚戒指了，每人只有一枚；这次不用付钱，婚礼照样可以举行").into(),
            );
        }
    }
}
