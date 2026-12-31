//! Every task of a couple that gives a reward pays each character once.
//!
//! Becoming a couple forgets the tasks of both, so a new couple does all of
//! them again, and whoever accepts one sets it back for the partner too. The
//! story goes on to its end every time; the things, the money and the favour
//! come with the first time only. What a character had is kept apart from its
//! tasks: no divorce, no new couple, no ascension and no new day clears it.
//!
//! So it is with the ring of the wedding. The task 结婚戒指 remembers it until
//! an ascension forgets the tasks; from then on it is kept here.

use super::eight_immortals::{call, find, is_call, place, when};
use super::event_rewards::replace;
use super::{IrArgument, IrInstruction, PlayerTaskHost, SourceVarList, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Context, Result};
use xlqy3_shared::models::PlayerState;
use xlqy3_shared::tr;

/// The script of each reward, and its task.
pub(super) const REWARDS: [(&str, &str); 5] = [
    (tr!(r"task\情侣任务\宝藏尽现的奖励.txt"), tr!("宝藏尽现")),
    (tr!(r"task\情侣任务\斩除蝎妖的奖励.txt"), tr!("斩除蝎妖")),
    (tr!(r"task\情侣任务\唤醒爱宠奖励.txt"), tr!("唤醒爱宠")),
    (tr!(r"task\情侣任务\双宿双栖奖励.txt"), tr!("双宿双栖")),
    (tr!(r"task\情侣任务\感受平淡奖励.txt"), tr!("感受平淡")),
];
/// Given along with a reward and wanted by a later task: it comes every time.
const QUEST_PIECE: &str = tr!("二生石");
/// The task variable of whoever may have the reward.
const FINISHED: i64 = 2;
/// Notes that the reward is paid, or tells that it was.
pub(super) const PAY_ONCE: &str = "PayCoupleRewardOnce";
/// The script variable that is 1 for whoever had the reward before.
const PAID_BEFORE: &str = "PaidBefore";
/// Where a character keeps which rewards it had.
pub(super) const SECTION: &str = "CoupleRewards";

/// The script that orders the ring of the wedding, and its task.
pub(super) const RING_ORDER: &str = tr!(r"task\结婚\订做钻戒.txt");
pub(super) const RING: &str = tr!("结婚戒指");
/// The state of `RING` once the ring is given.
const RING_GIVEN: i32 = 2;
/// Asks whether the character had its ring before an ascension.
pub(super) const HAD_RING: &str = "HadWeddingRing";

impl TaskIrCatalogue {
    pub(super) fn pay_couples_once(&mut self) -> Result<()> {
        for (id, task) in REWARDS {
            let script = find(&mut self.server_scripts, id)?;
            let head = place(script, |line| {
                line.op == "if"
                    && line.left.name == task
                    && line.operator.normalized == "=="
                    && line.right.value == FINISHED
            })?;
            let end = (script.instructions[head..].iter())
                .position(|line| line.op == "end_if")
                .map(|lines| head + lines)
                .ok_or_else(|| anyhow!("{id} does not end its reward"))?;
            let rest = script.instructions[head..end]
                .iter()
                .position(|line| is_call(line, "SetTaskVar"))
                .map(|lines| head + lines)
                .ok_or_else(|| anyhow!("{id} does not end its task"))?;
            let ending = script.instructions[rest..end].to_vec();
            let shape: Vec<_> = ending
                .iter()
                .map(|line| (line.op.as_str(), line.host_name.as_str()))
                .collect();
            ensure!(
                shape
                    == [
                        ("host_call", "SetTaskVar"),
                        ("host_call", "SetTaskLog"),
                        ("host_call", "AddEffect"),
                        ("return", ""),
                    ],
                "{id} changed; review how it ends: {shape:?}"
            );

            let mut without_reward: Vec<_> = script.instructions[head..rest]
                .iter()
                .filter(|line| {
                    is_call(line, "GiveItem")
                        && line.arguments.first().and_then(IrArgument::string) == Some(QUEST_PIECE)
                })
                .cloned()
                .collect();
            without_reward.extend(ending);

            let line = script.instructions[head].source_line;
            let mut pay = call(PAY_ONCE, line)?;
            pay.arguments = vec![IrArgument {
                kind: "string".into(),
                value: task.into(),
                ..IrArgument::default()
            }];
            let mut ours = vec![pay];
            ours.extend(when(PAID_BEFORE, 1, line, without_reward)?);
            replace(script, head + 1..head + 1, ours)?;
        }
        self.give_the_ring_once()
    }

    /// Whoever had the ring orders none and pays nothing; the task stands as
    /// if the ring was given, so the wedding can take place without it.
    fn give_the_ring_once(&mut self) -> Result<()> {
        let script = find(&mut self.server_scripts, RING_ORDER)?;
        let pay = place(script, |line| is_call(line, "TakeGold"))?;
        let order: Vec<_> = (script.instructions[pay..].iter().take(4).cloned()).collect();
        let shape: Vec<_> = order
            .iter()
            .map(|line| (line.op.as_str(), line.host_name.as_str()))
            .collect();
        ensure!(
            shape
                == [
                    ("host_call", "TakeGold"),
                    ("host_call", "SetTaskLog"),
                    ("host_call", "SetTaskVar"),
                    ("return", ""),
                ],
            "{RING_ORDER} changed; review how it takes the order: {shape:?}"
        );
        let mut stands = order[1..].to_vec();
        let state = stands[0]
            .arguments
            .get_mut(1)
            .context("which state has the ordered ring?")?;
        ensure!(state.value == 1, "{RING_ORDER} orders another way");
        *state = IrArgument {
            kind: "integer".into(),
            raw: RING_GIVEN.to_string(),
            value: RING_GIVEN.into(),
            ..IrArgument::default()
        };

        let line = script.instructions[pay].source_line;
        let mut ours = vec![call(HAD_RING, line)?];
        ours.extend(when(PAID_BEFORE, 1, line, stands)?);
        replace(script, pay..pay, ours)
    }
}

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
