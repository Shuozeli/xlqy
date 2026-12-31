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

use super::couple_consent::{host, stop_without_both, ASK, GIVE, MINE, QUESTION, THEIRS, UNFIT};
use super::eight_immortals::{call, find, is_call, place, stop, when};
use super::event_rewards::replace;
use super::{
    source_server_team_member, IrArgument, IrInstruction, PlayerTaskHost, TaskIrCatalogue,
    TaskRemoteTeammateMutationIntent, TaskTeammateMutation, TaskWorldAction,
};
use crate::task_state::{set_source_value, source_value};
use crate::world::SourceOnlinePlayerSnapshot;
use anyhow::{ensure, Context, Result};
use xlqy3_shared::models::{CouplePurpose, PlayerState};
use xlqy3_shared::tr;

pub(super) const HERMIT: &str = tr!(r"talk\杭州城\天一居士.txt");
pub(super) const BECOME: &str = tr!(r"task\师徒\拜师.txt");
pub(super) const RELEASE: &str = tr!(r"task\师徒\出师.txt");

/// Pays both what one of the rewards of 出师 is worth.
pub(super) const PAY: &str = "PayRelease";
/// How many rewards the script has, by level, class and 声望.
const REWARDS: usize = 24;

/// From this level on one can be a master.
const MASTER_LEVEL: u8 = 30;
/// Up to this level one can become an apprentice, as 天一居士 says.
const APPRENTICE_LEVEL: u8 = 20;

/// Where a character keeps what it had: neither another master nor an
/// ascension clears it.
const SECTION: &str = "MasterRewards";
const AS_APPRENTICE: &str = "Apprentice";
const WEEK_AS_MASTER: &str = "MasterWeek";

/// The lines of the source in the talk with 天一居士.
struct Questions {
    purpose: CouplePurpose,
    /// Asks the apprentice.
    apprentice: u32,
    /// Notes the yes of the apprentice.
    agrees: u32,
    /// Sends the master for the apprentice who has not agreed yet.
    master: u32,
}

/// The last one first, so that none moves before its turn.
const QUESTIONS: [Questions; 2] = [
    Questions {
        purpose: CouplePurpose::Release,
        apprentice: 88,
        agrees: 93,
        master: 105,
    },
    Questions {
        purpose: CouplePurpose::Apprentice,
        apprentice: 38,
        agrees: 44,
        master: 59,
    },
];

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

impl TaskIrCatalogue {
    pub(super) fn ask_master_and_apprentice(&mut self) -> Result<()> {
        let script = find(&mut self.client_scripts, HERMIT)?;
        for wanted in QUESTIONS {
            let Questions {
                purpose, master, ..
            } = wanted;
            let first = place(script, |line| {
                line.source_line == wanted.apprentice && line.op == "dialogue"
            })?;
            let agrees = place(script, |line| {
                line.source_line == wanted.agrees && is_call(line, "SetTeamVar")
            })?;
            let gate = place(script, |line| line.source_line == master && line.op == "if")?;
            let lines = &script.instructions;
            let shape: Vec<_> = lines[first..=agrees + 3]
                .iter()
                .map(|line| line.op.as_str())
                .collect();
            ensure!(
                shape
                    == [
                        "dialogue",
                        "choice_prompt",
                        "read_choice",
                        "if",
                        "dialogue",
                        "host_call",
                        "return",
                        "end_if",
                        "dialogue"
                    ],
                "{HERMIT} asks in another way now: {shape:?}"
            );
            // The master hears the question and the answers that the source
            // has for the apprentice.
            let again = |at: usize| {
                let mut line = lines[at].clone();
                line.id.push_str("-master");
                line.source_line = master;
                line
            };
            let mut question = again(first);
            question.text = format!("${QUESTION}");
            let answer = again(first + 2);
            let chosen = answer.target.name.clone();
            let sent_away = vec![lines[agrees - 1].clone(), stop(wanted.apprentice)?];
            let mut asks = vec![question, again(first + 1), answer];
            asks.extend(when(
                &chosen,
                1,
                master,
                vec![host(GIVE, purpose, master)?],
            )?);
            asks.extend(when(
                MINE,
                0,
                master,
                vec![again(agrees + 3), stop(master)?],
            )?);

            let no = |line: u32| -> Result<Vec<IrInstruction>> {
                if purpose != CouplePurpose::Apprentice {
                    return Ok(Vec::new());
                }
                let mut why = lines[first].clone();
                why.id.push_str("-unfit");
                why.source_line = line;
                why.text = format!("${QUESTION}");
                when(UNFIT, 1, line, vec![why, stop(line)?])
            };
            let (no_master, no_apprentice) = (no(master)?, no(wanted.apprentice)?);

            let mut ours = vec![host(ASK, purpose, master)?];
            ours.extend(no_master);
            ours.extend(when(MINE, 0, master, asks)?);
            script.instructions[gate].left.name = THEIRS.into();
            replace(script, gate..gate, ours)?;

            let line = script.instructions[agrees].source_line;
            replace(script, agrees..agrees + 1, vec![host(GIVE, purpose, line)?])?;

            script.instructions[first].text = format!("${QUESTION}");
            let mut ours = vec![host(ASK, purpose, wanted.apprentice)?];
            ours.extend(no_apprentice);
            ours.extend(when(MINE, 1, wanted.apprentice, sent_away)?);
            replace(script, first..first, ours)?;
        }

        for (id, wanted, purpose) in [
            (BECOME, "BecomeMaster", CouplePurpose::Apprentice),
            (RELEASE, "ReleaseMaster", CouplePurpose::Release),
        ] {
            let script = find(&mut self.server_scripts, id)?;
            let at = place(script, |line| is_call(line, wanted))?;
            let line = script.instructions[at].source_line;
            replace(script, at..at, stop_without_both(purpose, line)?)?;
        }
        self.limit_the_release_reward()
    }

    fn limit_the_release_reward(&mut self) -> Result<()> {
        let script = find(&mut self.server_scripts, RELEASE)?;
        let mut rewards = 0;
        while let Some(at) = (script.instructions.iter()).position(|line| is_call(line, "AddExp")) {
            let lines = script.instructions.get(at..at + 8).unwrap_or_default();
            let hosts: Vec<_> = lines.iter().map(|line| line.host_name.as_str()).collect();
            ensure!(
                hosts
                    == [
                        "AddExp",
                        "GiveGold",
                        "AddFame",
                        "AddTeamExp",
                        "GiveTeamGold",
                        "AddTeamFame",
                        "SendMsgToWorld",
                        "MsgLog"
                    ],
                "{RELEASE} pays in another way now: {hosts:?}"
            );
            let worth = |of: &[IrInstruction]| -> Vec<_> {
                of.iter()
                    .map(|line| line.arguments[0].value.clone())
                    .collect()
            };
            ensure!(
                worth(&lines[..3]) == worth(&lines[3..6]),
                "{RELEASE} pays the two differently now"
            );
            let mut pay = call(PAY, lines[0].source_line)?;
            pay.arguments = (lines[..3].iter())
                .map(|line| line.arguments[0].clone())
                .chain([lines[7].arguments[1].clone()])
                .collect();
            replace(script, at..at + 8, vec![pay])?;
            rewards += 1;
        }
        ensure!(rewards == REWARDS, "{RELEASE} has {rewards} rewards");
        Ok(())
    }
}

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
