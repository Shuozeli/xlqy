//! Some quests are for two. When the other one is missing or too far away,
//! their people say nothing or go on with their small talk, and the scripts
//! that hand a step over end without a word. A line of the system tells what
//! is wrong.
//!
//! The people have the line only for whoever is at a step of theirs. The
//! scripts that hand a step over run for whoever is in the middle of it, and
//! tell always.
//!
//! Three people deal with one of the two only, with the man or with the
//! woman. When the wrong one asks and the other one is at that step, a line
//! tells who has to come.

use super::eight_immortals::{call, find, place};
use super::event_rewards::replace;
use super::{
    source_server_team_member, IrArgument, IrInstruction, IrScript, PlayerTaskHost, TaskIrCatalogue,
};
use anyhow::{ensure, Context, Result};
use std::ops::RangeInclusive;
use std::time::{Duration, Instant};
use xlqy3_shared::models::{Gender, PlayerState};
use xlqy3_shared::tr;

/// Tells that the quest needs two.
pub(super) const TELL: &str = "TellTwoPersonQuest";
/// Tells which of the two has to come.
pub(super) const TELL_WHO: &str = "TellWhoOfTheTwo";
/// Nobody is told the same twice within this time, however often he asks.
pub(super) const PAUSE: Duration = Duration::from_secs(5);

const NEEDS_TWO: &str = tr!("这是双人任务，要两个人组队后一起来。");

/// The answers that show whether the other one is there.
const WHO_IS_THERE: [&str; 2] = ["GetTeamNum", "GetTeamPartner"];

/// A task variable, and where it stands.
type Step = (&'static str, RangeInclusive<i32>);

/// Somebody who deals with two only.
pub(super) struct Person {
    pub(super) script: &'static str,
    /// Each entry is one way to have something to do with him: all of its
    /// steps together.
    pub(super) steps: &'static [&'static [Step]],
    /// He deals with couples; whoever has no partner has nothing to do there.
    pub(super) couples: bool,
}

/// They say nothing at all to one alone. 风月婆婆 of 天目山 speaks for
/// herself, and those of the same name in 杭州城 stand nowhere.
const YUE_LUO: [Person; 5] = [
    Person {
        script: tr!(r"talk\杭州城\渔翁.txt"),
        steps: &[&[(tr!("风花雪月"), 1..=1)]],
        couples: false,
    },
    Person {
        script: tr!(r"talk\杭州城\太公佑.txt"),
        steps: &[&[(tr!("太公垂钓"), 2..=2), (tr!("青炔火玉"), 0..=2)]],
        couples: false,
    },
    Person {
        script: tr!(r"talk\杭州城\文清.txt"),
        steps: &[&[(tr!("太公垂钓"), 2..=2), (tr!("青炔火玉"), 0..=1)]],
        couples: false,
    },
    Person {
        script: tr!(r"talk\杭州城\杜十娘.txt"),
        steps: &[&[(tr!("月色五香"), 1..=2)]],
        couples: false,
    },
    Person {
        script: SCHOLAR,
        steps: &[&[(tr!("月色五香"), 1..=1)]],
        couples: false,
    },
];
const SCHOLAR: &str = tr!(r"talk\太湖\阴阳书生.txt");

/// They go on with their small talk. A task of theirs is over at 3.
const COUPLES: [Person; 12] = [
    Person {
        script: tr!(r"talk\杭州城\萧木.txt"),
        steps: &[
            &[(tr!("一往情深"), 0..=2)],
            &[(tr!("一往情深"), 3..=3), (tr!("爱意绵绵"), 0..=0)],
        ],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\彩霞.txt"),
        steps: &[
            &[(tr!("爱意绵绵"), 1..=2)],
            &[(tr!("爱意绵绵"), 3..=3), (tr!("事之缘由"), 0..=0)],
        ],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\凌源.txt"),
        steps: &[&[(tr!("事之缘由"), 1..=2)]],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\普贤大师.txt"),
        steps: &[&[(tr!("事之缘由"), 3..=3), (tr!("聚魂灵丹"), 0..=2)]],
        couples: true,
    },
    Person {
        script: tr!(r"talk\天目山\小牧.txt"),
        steps: &[
            &[(tr!("聚魂灵丹"), 3..=3), (tr!("转危为安"), 0..=2)],
            &[(tr!("转危为安"), 3..=3), (tr!("斩除蝎妖"), 0..=2)],
        ],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\苏氏.txt"),
        steps: &[&[(tr!("梦之所托"), 0..=0)]],
        couples: true,
    },
    Person {
        script: tr!(r"talk\天台山\白发老人.txt"),
        steps: &[
            &[(tr!("梦之所托"), 1..=2)],
            &[(tr!("梦之所托"), 3..=3), (tr!("鸳鸯二箭"), 0..=2)],
            &[(tr!("鸳鸯二箭"), 3..=3), (tr!("宝藏尽现"), 0..=2)],
        ],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\孙冰剑.txt"),
        steps: &[&[(tr!("兄妹反目"), 0..=0)]],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\孙冰雪.txt"),
        steps: &[
            &[(tr!("兄妹反目"), 1..=2)],
            &[(tr!("兄妹反目"), 3..=3), (tr!("双宿双栖"), 0..=2)],
        ],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\小破孩.txt"),
        steps: &[
            &[(tr!("缘起八戒"), 0..=2)],
            &[(tr!("缘起八戒"), 3..=3), (tr!("天台夺符"), 0..=2)],
            &[(tr!("天台夺符"), 3..=3), (tr!("唤醒爱宠"), 0..=2)],
        ],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\杨大爷.txt"),
        steps: &[&[(tr!("感受平淡"), 0..=2)]],
        couples: true,
    },
    Person {
        script: tr!(r"talk\杭州城\马贩.txt"),
        steps: &[
            &[(tr!("感受平淡"), 1..=1), (tr!("马贩之忧"), 0..=0)],
            &[(tr!("马贩之忧"), 1..=2)],
        ],
        couples: true,
    },
];

pub(super) fn people() -> impl Iterator<Item = &'static Person> {
    static PEOPLE: [&[Person]; 2] = [&YUE_LUO, &COUPLES];
    PEOPLE.into_iter().flatten()
}

/// Somebody who deals with one of the two at these steps.
pub(super) struct OneOfTwo {
    pub(super) script: &'static str,
    /// Where the script leaves the wrong one: the kind and the line of the
    /// instruction there.
    pub(super) leaves: (&'static str, u32),
    pub(super) wanted: Gender,
    /// Where the wanted one stands then.
    pub(super) steps: &'static [Step],
    pub(super) line: &'static str,
}

pub(super) static ONE_OF_TWO: [OneOfTwo; 4] = [
    OneOfTwo {
        script: tr!(r"talk\杭州城\文清.txt"),
        leaves: ("return", 20),
        wanted: Gender::Female,
        steps: &[(tr!("太公垂钓"), 2..=2), (tr!("青炔火玉"), 0..=1)],
        line: tr!("这件事文清只跟女方说，请让女方来跟她谈。"),
    },
    OneOfTwo {
        script: tr!(r"talk\杭州城\太公佑.txt"),
        leaves: ("dialogue", 86),
        wanted: Gender::Male,
        steps: &[(tr!("太公垂钓"), 2..=2), (tr!("青炔火玉"), 0..=1)],
        line: tr!("这件事太公佑只跟男方说，请让男方来跟他谈。"),
    },
    OneOfTwo {
        script: tr!(r"talk\杭州城\太公佑.txt"),
        leaves: ("end_if", 67),
        wanted: Gender::Female,
        steps: &[(tr!("太公垂钓"), 2..=2), (tr!("青炔火玉"), 2..=2)],
        line: tr!("这件事太公佑只跟女方说，请让女方来跟他谈。"),
    },
    OneOfTwo {
        script: SCHOLAR,
        leaves: ("dialogue", 31),
        wanted: Gender::Female,
        steps: &[(tr!("月色五香"), 1..=1)],
        line: tr!("这件事阴阳书生只跟女方说，请让女方来跟他谈。"),
    },
];

/// Whether somebody whose task variables are `of` stands at all of `steps`.
fn stands_at(steps: &[Step], of: impl Fn(&str) -> i32) -> bool {
    steps.iter().all(|(task, step)| step.contains(&of(task)))
}

impl Person {
    fn has_something_to_do(&self, player: &PlayerState) -> bool {
        let of = |task: &str| player.task_vars.get(task).copied().unwrap_or(0);
        (!self.couples || !player.partner.is_empty())
            && self.steps.iter().any(|steps| stands_at(steps, of))
    }
}

/// The scripts that hand over the steps of such quests, and the one of
/// 千年之恋, where 白素贞 waits for two.
const REWARDS: [&str; 3] = [
    tr!(r"task\主线任务\"),
    tr!(r"task\情侣任务\"),
    tr!(r"task\活动\千年之恋奖励.txt"),
];

/// The branches of `script` for whoever comes without the other one: where
/// each begins, and whether it ends without a word.
pub(super) fn refusals(script: &IrScript) -> Vec<(usize, bool)> {
    let mut answers = Vec::new();
    let mut found = Vec::new();
    for (at, line) in script.instructions.iter().enumerate() {
        if line.op == "host_call" && WHO_IS_THERE.contains(&line.host_name.as_str()) {
            answers.extend(line.arguments.last().and_then(IrArgument::variable));
        } else if line.op == "if"
            && line.operator.normalized == "!="
            && answers.contains(&line.left.name.as_str())
        {
            let mut body = script.instructions[at + 1..].iter();
            let first = body.find(|line| line.op != "comment");
            found.push((at + 1, first.is_some_and(|line| line.op == "return")));
        }
    }
    found
}

/// Puts `host` before the instruction `at`; `asked` is whose script it is.
fn tell_at(script: &mut IrScript, at: usize, host: &str, asked: Option<&str>) -> Result<()> {
    let mut tell = call(host, script.instructions[at].source_line)?;
    tell.arguments = (asked.into_iter())
        .map(|id| IrArgument {
            kind: "string".into(),
            value: id.into(),
            ..IrArgument::default()
        })
        .collect();
    replace(script, at..at, vec![tell])
}

impl TaskIrCatalogue {
    pub(super) fn tell_that_quests_need_two(&mut self) -> Result<()> {
        for person in people() {
            let script = find(&mut self.client_scripts, person.script)?;
            let refusals = refusals(script);
            ensure!(
                refusals.len() == if person.couples { 2 } else { 1 },
                "{} asks for the other one in another way now",
                person.script
            );
            for (at, _) in refusals.into_iter().rev() {
                tell_at(script, at, TELL, Some(person.script))?;
            }
        }
        for one in &ONE_OF_TWO {
            let script = find(&mut self.client_scripts, one.script)?;
            let at = place(script, |line| {
                (line.op.as_str(), line.source_line) == one.leaves
            })?;
            tell_at(script, at, TELL_WHO, Some(one.script))?;
        }
        for script in &mut self.server_scripts {
            if REWARDS.iter().any(|begins| script.id.starts_with(begins)) {
                for (at, silent) in refusals(script).into_iter().rev() {
                    if silent {
                        tell_at(script, at, TELL, None)?;
                    }
                }
            }
        }
        Ok(())
    }
}

impl PlayerTaskHost<'_> {
    fn tell_once(&mut self, line: &'static str) {
        let now = Instant::now();
        let told = self.player.two_person_quest_told;
        if told.is_some_and(|(at, told)| told == line && now.duration_since(at) < PAUSE) {
            return;
        }
        self.player.two_person_quest_told = Some((now, line));
        self.effects.system_messages.push(line.into());
    }

    pub(super) fn tell_two_person_quest(&mut self, instruction: &IrInstruction) -> Result<()> {
        if let Some(id) = (instruction.arguments.first()).and_then(IrArgument::string) {
            let person = people()
                .find(|person| person.script == id)
                .with_context(|| format!("{id} deals with anybody"))?;
            if !person.has_something_to_do(self.player) {
                return Ok(());
            }
        }
        self.tell_once(NEEDS_TWO);
        Ok(())
    }

    pub(super) fn tell_who_of_the_two(&mut self, instruction: &IrInstruction) -> Result<()> {
        let id = (instruction.arguments.first()).and_then(IrArgument::string);
        let other = self.online_players.and_then(|online| {
            source_server_team_member(online, &self.player.name, &self.player.map)
        });
        // 阴阳书生 lets one alone pass, also the one he does not deal with.
        let Some(other) = other else {
            return if ONE_OF_TWO
                .iter()
                .any(|one| Some(one.script) == id && one.wanted != self.player.gender)
            {
                self.tell_two_person_quest(instruction)
            } else {
                Ok(())
            };
        };
        let of = |task: &str| {
            let variables = &other.teammate_query.task_variables;
            variables.get(task).copied().unwrap_or(0)
        };
        let line = (ONE_OF_TWO.iter())
            .find(|one| {
                Some(one.script) == id
                    && one.wanted != self.player.gender
                    && one.wanted == other.gender
                    && stands_at(one.steps, of)
            })
            .map(|one| one.line);
        if let Some(line) = line {
            self.tell_once(line);
        }
        Ok(())
    }
}
