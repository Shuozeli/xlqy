//! 拜师 and 出师: both are asked, by name, and what 出师 pays has its limits.
//!
//! The source let every pair have the reward, five times a day, so whoever
//! changes masters could have it again and again. An apprentice gets it once,
//! a master once a week, and its experience never turns into 元神: at the
//! level cap it is lost. Whoever had it can take part all the same, and is
//! told before the answer and after it.
//!
//! The conditions of the source stay: who may become an apprentice, who a
//! master, and when an apprentice may go. It asked first and looked at the
//! levels of the two when both had agreed; here 天一居士 says at once why it
//! cannot be.

use super::{
    source_server_team_member, IrArgument, IrInstruction, PlayerTaskHost,
    TaskRemoteTeammateMutationIntent, TaskTeammateMutation, TaskWorldAction,
};
use crate::task_state::{set_source_value, source_value};
use crate::world::SourceOnlinePlayerSnapshot;
use anyhow::{Context, Result};
use xlqy3_shared::models::{CouplePurpose, PlayerState};
use xlqy3_shared::tr;

#[cfg(test)]
pub(super) const HERMIT: &str = tr!(r"talk\杭州城\天一居士.txt");
#[cfg(test)]
pub(super) const BECOME: &str = tr!(r"task\师徒\拜师.txt");
#[cfg(test)]
pub(super) const RELEASE: &str = tr!(r"task\师徒\出师.txt");

/// Pays both what one of the rewards of 出师 is worth.
pub(super) const PAY: &str = "PayRelease";

/// From this level on one can be a master.
const MASTER_LEVEL: u8 = 30;
/// Up to this level one can become an apprentice, as 天一居士 says.
const APPRENTICE_LEVEL: u8 = 20;

/// Where a character keeps what it had: neither another master nor an
/// ascension clears it.
const SECTION: &str = "MasterRewards";
const AS_APPRENTICE: &str = "Apprentice";
const WEEK_AS_MASTER: &str = "MasterWeek";

/// What one reward of 出师 gives each of the two.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ReleaseReward {
    pub(crate) exp: i32,
    pub(crate) gold: i32,
    pub(crate) fame: i32,
}

impl ReleaseReward {
    /// Returns whether the level went up.
    fn pay(self, player: &mut PlayerState) -> bool {
        // Experience past the level cap turns into 元神. Not this one.
        let kept = (player.numen, player.welfare.clone());
        let (leveled_up, _) = xlqy3_shared::formulas::add_exp(player, i64::from(self.exp));
        (player.numen, player.welfare) = kept;
        crate::gold::add_gold(&mut player.gold, i128::from(self.gold));
        player.fame = player.fame.saturating_add(self.fame);
        leveled_up
    }

    /// Pay an apprentice who goes. `None`: it had the reward before.
    pub(crate) fn pay_apprentice(self, player: &mut PlayerState) -> Result<Option<bool>> {
        if had_apprentice_reward(player) {
            return Ok(None);
        }
        set_source_value(player, SECTION, AS_APPRENTICE, 1)?;
        Ok(Some(self.pay(player)))
    }

    fn told(self) -> String {
        tr!(
            "您得到出师奖励：经验{}，金钱{}，声望{}。已经满级的人经验不再增加，也不会变成元神。",
            self.exp,
            self.gold,
            self.fame
        )
    }
}

pub(crate) fn had_apprentice_reward(player: &PlayerState) -> bool {
    source_value(player, SECTION, AS_APPRENTICE) > 0
}

/// Whether `player` is the one who takes an apprentice, or lets one go.
pub(super) fn is_master(player: &PlayerState) -> bool {
    player.level >= MASTER_LEVEL && player.master.is_empty()
}

/// Why `player` and `other` cannot become master and apprentice. 天一居士
/// himself looks at what else `player` needs.
pub(super) fn cannot_be_a_pair(
    player: &PlayerState,
    other: &SourceOnlinePlayerSnapshot,
) -> Option<String> {
    let name = &other.name;
    if player.level >= MASTER_LEVEL {
        if !player.master.is_empty() {
            Some(tr!("你自己还有师傅，要先出师才能收徒弟。").into())
        } else if other.level > APPRENTICE_LEVEL {
            Some(tr!(
                "『{}』已经超过{}级，不能再拜师了。",
                name,
                APPRENTICE_LEVEL
            ))
        } else if !other.master.is_empty() {
            Some(tr!("『{}』已经有师傅了。", name))
        } else if !other.prentice.is_empty() {
            Some(tr!("『{}』自己有徒弟，不能拜师。", name))
        } else {
            None
        }
    } else if !player.prentice.is_empty() {
        Some(tr!("你自己有徒弟，不能拜师。").into())
    } else if other.level < MASTER_LEVEL {
        Some(tr!("『{}』还没有到{}级，不能收徒弟。", name, MASTER_LEVEL))
    } else if !other.master.is_empty() {
        Some(tr!("『{}』自己还有师傅，要先出师才能收徒弟。", name))
    } else if !other.prentice.is_empty() {
        Some(tr!("『{}』已经有徒弟了。", name))
    } else {
        None
    }
}

const NOT_AGAIN: &str = tr!("徒弟的出师奖励每人一生只有一次，您已经领过了，这次没有奖励。");
const NOT_THIS_WEEK: &str = tr!("师傅的出师奖励每周只有一次，您这周已经领过了，这次没有奖励。");

impl PlayerTaskHost<'_> {
    fn had_master_reward(&self) -> bool {
        let week = crate::rewards::week_of(self.quest_day());
        source_value(self.player, SECTION, WEEK_AS_MASTER) == week
    }

    /// The question to whoever wants a master or an apprentice, or to end it.
    pub(super) fn question_of_masters(&self, purpose: CouplePurpose, other: &str) -> String {
        let master = is_master(self.player);
        if purpose == CouplePurpose::Apprentice {
            return if master {
                tr!("你真的愿意收『{}』为徒吗？", other)
            } else {
                tr!("你真的愿意拜『{}』为师吗？", other)
            };
        }
        let (question, no_reward) = if master {
            let had = self.had_master_reward().then_some(NOT_THIS_WEEK);
            (tr!("你真的愿意让徒弟『{}』出师了吗？", other), had)
        } else {
            let had = had_apprentice_reward(self.player).then_some(NOT_AGAIN);
            (tr!("你真的愿意离开师傅『{}』出师了吗？", other), had)
        };
        question + no_reward.unwrap_or_default()
    }

    pub(super) fn pay_release(&mut self, instruction: &IrInstruction) -> Result<()> {
        let [exp, gold, fame, log] = &instruction.arguments[..] else {
            anyhow::bail!("{PAY} needs a reward and a line for the log");
        };
        let worth = |argument: &IrArgument| -> Result<i32> {
            let value = argument
                .value
                .as_i64()
                .context("what is the reward worth?")?;
            Ok(i32::try_from(value)?)
        };
        let reward = ReleaseReward {
            exp: worth(exp)?,
            gold: worth(gold)?,
            fame: worth(fame)?,
        };
        let log = log.string().context("what does the log say?")?;
        let online = self.online_players.context("nobody to pay")?;
        let other = source_server_team_member(online, &self.player.name, &self.player.map)
            .context("the apprentice has left between two lines")?;
        let party = super::source_actor_party(online, &self.player.name)
            .context("a team without a team")?;

        let mut paid = Vec::new();
        if self.had_master_reward() {
            self.effects.system_messages.push(NOT_THIS_WEEK.into());
        } else {
            let week = crate::rewards::week_of(self.quest_day());
            set_source_value(self.player, SECTION, WEEK_AS_MASTER, week)?;
            let leveled_up = reward.pay(self.player);
            self.mutated = true;
            self.effects.state_changed = true;
            self.effects.gold_changed = true;
            self.effects.fame_changed = true;
            self.effects.attributes_changed |= leveled_up;
            self.effects.leveled_up |= leveled_up;
            self.effects.system_messages.push(reward.told());
            paid.push(self.script_actor_name.clone());
        }
        let text = if other.teammate_query.had_apprentice_reward {
            NOT_AGAIN.into()
        } else {
            self.world_actions
                .push(TaskWorldAction::RemoteTeammateMutation(
                    TaskRemoteTeammateMutationIntent {
                        target_name: other.name.clone(),
                        actor_map: self.player.map.clone(),
                        party_id: party.id.clone(),
                        mutation: TaskTeammateMutation::PayApprentice { reward },
                    },
                ));
            paid.push(other.name.clone());
            reward.told()
        };
        self.world_actions.push(TaskWorldAction::TellPlayer {
            name: other.name.clone(),
            text,
        });
        for actor in paid {
            self.world_actions.push(TaskWorldAction::AuditLog {
                category: tr!("师徒奖励").into(),
                actor,
                text: log.into(),
            });
        }
        Ok(())
    }
}
