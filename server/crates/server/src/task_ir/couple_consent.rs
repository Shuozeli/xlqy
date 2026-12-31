//! Both agree before two characters become a couple, and again before their
//! wedding; and so do a master and an apprentice (`masters.rs`), before 拜师
//! and before 出师.
//!
//! The source kept both answers in the variables of the client, `$自己同意`
//! and `$对方同意`: they named nobody, and only a logout ended them. Here
//! each character keeps its own answer, with the name of the other one, what
//! it agreed to, and when. An answer waits a few minutes for the other one's.
//! Whatever both have agreed to clears it when it is done, so the next time both are asked
//! anew.

use super::eight_immortals::{call, find, is_call, place, stop, when};
use super::event_rewards::replace;
use super::{
    masters, source_server_team_member, IrArgument, IrInstruction, PlayerTaskHost, SourceVarList,
    TaskIrCatalogue, TaskWorldAction,
};
use anyhow::{anyhow, ensure, Context, Result};
use std::time::{Duration, Instant};
use xlqy3_shared::models::{CoupleConsent, CouplePurpose, Gender};
use xlqy3_shared::tr;

pub(super) const COUPLE_FAIRY: &str = tr!(r"talk\杭州城\结缘仙子.txt");
/// Who asks both, and for what.
pub(super) const ASKERS: [(&str, CouplePurpose); 3] = [
    (COUPLE_FAIRY, CouplePurpose::Couple),
    (tr!(r"talk\情缘岛室内\情缘仙子.txt"), CouplePurpose::Wedding),
    (tr!(r"talk\桃花岛室内\情缘仙子.txt"), CouplePurpose::Wedding),
];
/// The fireworks of the last step of a wedding.
pub(super) const LAST_FIREWORKS: &str = tr!(r"talk\情缘岛\礼成.txt");
/// The script that makes a couple of the two.
pub(super) const BECOME_COUPLE: &str = tr!(r"task\结婚\结为情侣.txt");

/// Looks for both answers, and prepares the question.
pub(super) const ASK: &str = "AskCoupleConsent";
/// Notes a yes, and tells the other one.
pub(super) const GIVE: &str = "GiveCoupleConsent";
/// Asks whether both answers still count.
pub(super) const BOTH_AGREE: &str = "BothOfCoupleAgree";

/// The script variables: the two answers, the question with the name in it,
/// how far the ceremony is, and the answer of [`BOTH_AGREE`].
pub(super) const MINE: &str = tr!("自己同意");
pub(super) const THEIRS: &str = tr!("对方同意");
pub(super) const QUESTION: &str = "CoupleQuestion";
/// Whether these two cannot be what they ask for; [`QUESTION`] says why.
pub(super) const UNFIT: &str = "CoupleUnfit";
const CEREMONY: &str = tr!("礼成");
const AGREED: &str = "CoupleAgreed";

/// How long a question waits for its answer, and an answer for the other one.
pub(super) const WAITS: Duration = Duration::from_secs(3 * 60);
/// How long it holds when both have agreed. The ceremony takes its time.
pub(super) const HOLDS: Duration = Duration::from_secs(30 * 60);

/// What a line of a talk says: its text, or a text of ours with a name in it,
/// which a host has put into the variable after the `$`.
pub(super) fn spoken(text: &str, variables: &SourceVarList) -> String {
    let filled = text.strip_prefix('$').and_then(|name| variables.text(name));
    filled.map_or_else(|| text.to_owned(), Clone::clone)
}

pub(super) fn host(name: &str, purpose: CouplePurpose, line: u32) -> Result<IrInstruction> {
    let mut asked = call(name, line)?;
    asked.arguments = vec![IrArgument {
        kind: "string".into(),
        value: written(purpose).into(),
        ..IrArgument::default()
    }];
    Ok(asked)
}

const fn written(purpose: CouplePurpose) -> &'static str {
    match purpose {
        CouplePurpose::Couple => "couple",
        CouplePurpose::Wedding => "wedding",
        CouplePurpose::Apprentice => "apprentice",
        CouplePurpose::Release => "release",
    }
}

/// Before the line of a server script that does what both have agreed to:
/// between the last answer and this script the team can be another one.
pub(super) fn stop_without_both(purpose: CouplePurpose, line: u32) -> Result<Vec<IrInstruction>> {
    let mut ours = vec![host(BOTH_AGREE, purpose, line)?];
    ours.extend(when(AGREED, 0, line, vec![stop(line)?])?);
    Ok(ours)
}

fn purpose(instruction: &IrInstruction) -> Result<CouplePurpose> {
    let asked = instruction.arguments.first().and_then(IrArgument::string);
    [
        CouplePurpose::Couple,
        CouplePurpose::Wedding,
        CouplePurpose::Apprentice,
        CouplePurpose::Release,
    ]
    .into_iter()
    .find(|purpose| Some(written(*purpose)) == asked)
    .with_context(|| format!("{} asks for nothing", instruction.raw))
}

/// When this one agreed to `purpose` with `other`.
fn yes(answer: Option<&CoupleConsent>, purpose: CouplePurpose, other: &str) -> Option<Instant> {
    answer
        .filter(|answer| answer.purpose == purpose && answer.with == other)
        .and_then(|answer| answer.agreed)
}

/// Which of the two answers count at `now`.
pub(super) fn count(mine: Option<Instant>, theirs: Option<Instant>, now: Instant) -> (bool, bool) {
    if let (Some(mine), Some(theirs)) = (mine, theirs) {
        let (first, last) = (mine.min(theirs), mine.max(theirs));
        if last.duration_since(first) <= WAITS && now.saturating_duration_since(last) <= HOLDS {
            return (true, true);
        }
    }
    let waits =
        |at: Option<Instant>| at.is_some_and(|at| now.saturating_duration_since(at) <= WAITS);
    (waits(mine), waits(theirs))
}

impl TaskIrCatalogue {
    pub(super) fn ask_both_of_a_couple(&mut self) -> Result<()> {
        for (id, purpose) in ASKERS {
            let script = find(&mut self.client_scripts, id)?;
            // From the last place to the first, so that none moves.
            let agrees = place(script, |line| line.op == "let" && line.target.name == MINE)?;
            let line = script.instructions[agrees].source_line;
            ensure!(
                (script.instructions.get(agrees + 1))
                    .is_some_and(|line| is_call(line, "SetTeamVar")),
                "{id} agrees in another way now"
            );
            replace(script, agrees..agrees + 2, vec![host(GIVE, purpose, line)?])?;

            let asks = place(script, |line| line.op == "if" && line.left.name == MINE)?;
            let choice = (script.instructions[asks..].iter())
                .position(|line| line.op == "choice_prompt")
                .map(|lines| asks + lines)
                .ok_or_else(|| anyhow!("{id} asks nobody"))?;
            let questions = script.instructions[asks..choice]
                .iter_mut()
                .filter(|line| line.op == "dialogue");
            let mut asked = 0;
            for line in questions {
                line.text = format!("${QUESTION}");
                asked += 1;
            }
            // One question for all, or one for him and one for her.
            let wanted = match purpose {
                CouplePurpose::Wedding => 2,
                _ => 1,
            };
            ensure!(asked == wanted, "{id} asks {asked} questions");
            let line = script.instructions[asks].source_line;
            replace(script, asks..asks, vec![host(ASK, purpose, line)?])?;
        }

        let script = find(&mut self.server_scripts, BECOME_COUPLE)?;
        let at = place(script, |line| is_call(line, "TakeItem"))?;
        let line = script.instructions[at].source_line;
        let ours = stop_without_both(CouplePurpose::Couple, line)?;
        replace(script, at..at, ours)?;
        self.end_the_ceremony_before_the_fireworks()
    }

    /// The last step counted once its fireworks were over. Whoever spoke to
    /// somebody before that ended them, and could not be married any more.
    fn end_the_ceremony_before_the_fireworks(&mut self) -> Result<()> {
        let script = find(&mut self.client_scripts, LAST_FIREWORKS)?;
        let at = place(script, |line| {
            line.op == "let" && line.target.name == CEREMONY
        })?;
        let done = script.instructions[at].clone();
        replace(script, at..at + 1, Vec::new())?;
        replace(script, 1..1, vec![done])
    }
}

impl PlayerTaskHost<'_> {
    fn question(&self, purpose: CouplePurpose, other: &str) -> String {
        match purpose {
            CouplePurpose::Couple => {
                tr!(
                    "你的条件都已经符合要求了，你是否愿意和『{}』结为情侣呢？",
                    other
                )
            }
            CouplePurpose::Wedding if self.player.gender == Gender::Male => tr!(
                "少侠，你愿意和『{}』结婚，娶她为妻，并答应忠于她，无论遇到多大的困难都生死与共，照顾她一生一世吗？",
                other
            ),
            CouplePurpose::Wedding => tr!(
                "姑娘，你愿意和『{}』结婚，嫁给他为妻，从此患难与共，共度一生吗？",
                other
            ),
            CouplePurpose::Apprentice | CouplePurpose::Release => {
                self.question_of_masters(purpose, other)
            }
        }
    }

    pub(super) fn ask_couple(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<()> {
        let purpose = purpose(instruction)?;
        let now = Instant::now();
        let other = self.online_players.and_then(|online| {
            source_server_team_member(online, &self.player.name, &self.player.map)
        });
        // Only a master and its own apprentice can end what they are.
        let other = other.filter(|other| {
            purpose != CouplePurpose::Release
                || [&self.player.master, &self.player.prentice].contains(&&other.name)
        });
        let Some(other) = other else {
            // Nobody to ask about: the script sends for the other one.
            let missing = tr!("同伴不在这里，请两个人组队后一起来。");
            self.effects.system_messages.push(missing.into());
            variables.insert(MINE.into(), 1);
            variables.insert(THEIRS.into(), 0);
            return Ok(());
        };
        if purpose == CouplePurpose::Apprentice {
            let reason = masters::cannot_be_a_pair(self.player, other);
            variables.insert(UNFIT.into(), i64::from(reason.is_some()));
            if let Some(reason) = reason {
                variables.insert_text(QUESTION.into(), reason);
                return Ok(());
            }
        }
        let mine = yes(self.player.couple_consent.as_ref(), purpose, &other.name);
        let theirs = other.teammate_query.couple_consent.as_ref();
        let theirs = yes(theirs, purpose, &self.player.name);
        let (i_agree, they_agree) = count(mine, theirs, now);
        if !i_agree {
            if mine.is_some() {
                let again = tr!("您上次的答复过期了，现在重新问您。");
                self.effects.system_messages.push(again.into());
            }
            self.player.couple_consent = Some(CoupleConsent {
                with: other.name.clone(),
                purpose,
                asked: now,
                agreed: None,
            });
            let question = self.question(purpose, &other.name);
            variables.insert_text(QUESTION.into(), question);
        }
        variables.insert(MINE.into(), i64::from(i_agree));
        variables.insert(THEIRS.into(), i64::from(they_agree));
        Ok(())
    }

    pub(super) fn agree_as_couple(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<()> {
        let purpose = purpose(instruction)?;
        let now = Instant::now();
        let other = self.online_players.and_then(|online| {
            source_server_team_member(online, &self.player.name, &self.player.map)
        });
        let asked = self.player.couple_consent.as_mut().filter(|answer| {
            answer.purpose == purpose && now.saturating_duration_since(answer.asked) <= WAITS
        });
        // The one in the team now is the one that the question named.
        let (Some(asked), Some(other)) = (asked, other) else {
            return self.asked_too_long_ago();
        };
        if asked.with != other.name {
            return self.asked_too_long_ago();
        }
        asked.agreed = Some(now);
        variables.insert(MINE.into(), 1);
        if purpose == CouplePurpose::Wedding {
            // Every wedding has a ceremony of its own.
            variables.insert(CEREMONY.into(), 0);
        }

        let theirs = other.teammate_query.couple_consent.as_ref();
        let theirs = yes(theirs, purpose, &self.player.name);
        let (own, others) = if count(Some(now), theirs, now).1 {
            let both = match purpose {
                CouplePurpose::Couple => {
                    tr!("你们两位都答应结为情侣了，请再和结缘仙子说一次话。").to_owned()
                }
                CouplePurpose::Wedding => tr!(
                    "你们两位都答应结婚了，请再和情缘仙子说一次话，并在{}分钟内拜完堂回来找她。",
                    HOLDS.as_secs() / 60
                ),
                // The talk with the master goes on after the answer.
                CouplePurpose::Apprentice if masters::is_master(self.player) => {
                    tr!("你们两位都答应结为师徒了。").to_owned()
                }
                CouplePurpose::Release if masters::is_master(self.player) => {
                    tr!("你们两位都答应出师了。").to_owned()
                }
                CouplePurpose::Apprentice => {
                    tr!("你们两位都答应结为师徒了，请师傅再和天一居士说一次话。").to_owned()
                }
                CouplePurpose::Release => {
                    tr!("你们两位都答应出师了，请师傅再和天一居士说一次话。").to_owned()
                }
            };
            (both.clone(), both)
        } else {
            let minutes = WAITS.as_secs() / 60;
            let me = &self.player.name;
            let others = match purpose {
                CouplePurpose::Couple => tr!(
                    "『{}』愿意和您结为情侣，正在等您答复。请在{}分钟内和结缘仙子说话，过期要重新问。",
                    me,
                    minutes
                ),
                CouplePurpose::Wedding => tr!(
                    "『{}』愿意和您结婚，正在等您答复。请在{}分钟内和情缘仙子说话，过期要重新问。",
                    me,
                    minutes
                ),
                CouplePurpose::Apprentice => tr!(
                    "『{}』愿意和您结为师徒，正在等您答复。请在{}分钟内和天一居士说话，过期要重新问。",
                    me,
                    minutes
                ),
                CouplePurpose::Release => tr!(
                    "『{}』答应出师了，正在等您答复。请在{}分钟内和天一居士说话，过期要重新问。",
                    me,
                    minutes
                ),
            };
            let own = tr!(
                "已经记下您的答复。请『{}』在{}分钟内也来答复，过期要重新问。",
                other.name,
                minutes
            );
            (own, others)
        };
        self.effects.system_messages.push(own);
        self.world_actions.push(TaskWorldAction::TellPlayer {
            name: other.name.clone(),
            text: others,
        });
        Ok(())
    }

    fn asked_too_long_ago(&mut self) -> Result<()> {
        self.player.couple_consent = None;
        let again = tr!("这次的问题已经过期，或者同伴换了人，请重新说一次话。");
        self.effects.system_messages.push(again.into());
        Ok(())
    }

    pub(super) fn both_of_couple_agree(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<()> {
        let purpose = purpose(instruction)?;
        let other = self.online_players.and_then(|online| {
            source_server_team_member(online, &self.player.name, &self.player.map)
        });
        let agree = other.is_some_and(|other| {
            let mine = yes(self.player.couple_consent.as_ref(), purpose, &other.name);
            let theirs = other.teammate_query.couple_consent.as_ref();
            let theirs = yes(theirs, purpose, &self.player.name);
            count(mine, theirs, Instant::now()) == (true, true)
        });
        variables.insert(AGREED.into(), i64::from(agree));
        if !agree {
            let no = match purpose {
                CouplePurpose::Couple | CouplePurpose::Wedding => {
                    tr!("对方还没有答应，或者答复过期了，请两个人重新和结缘仙子说话。")
                }
                CouplePurpose::Apprentice | CouplePurpose::Release => {
                    tr!("对方还没有答应，或者答复过期了，请两个人重新和天一居士说话。")
                }
            };
            self.effects.system_messages.push(no.into());
        }
        Ok(())
    }
}
