//! Nobody is divorced at the first word. Who comes for it, or uses a 休书,
//! hears first what is lost, and has to do it a second time soon after.
//!
//! As in the source, the other one is not asked, and a partner who is not in
//! the game stays married until he frees himself. 绝情仙子 asks in her talk;
//! she now says there what is lost.

use super::eight_immortals::{call, find, is_call, place, stop, when};
use super::event_rewards::replace;
use super::{IrArgument, IrInstruction, PlayerTaskHost, SourceVarList, TaskIrCatalogue};
use anyhow::{anyhow, bail, ensure, Result};
use std::time::{Duration, Instant};
use xlqy3_shared::tr;

/// For whoever has 11 忘情水.
pub(super) const DIVORCE: &str = tr!(r"task\结婚\离婚.txt");
/// The item that is a divorce by itself.
pub(super) const LETTER: &str = tr!(r"task\物品\休书.txt");
pub(super) const HEARTLESS_FAIRY: &str = tr!(r"talk\杭州城\绝情仙子.txt");
/// Where she asks whether he is sure.
const SURE: u32 = 24;

/// Tells what is lost, or lets go on who has just heard it.
pub(super) const WARN: &str = "WarnOfDivorce";
/// The script variable that is 1 for whoever goes on.
const GOES_ON: &str = "DivorceGoesOn";
/// The second time comes within this time.
pub(super) const AGAIN: Duration = Duration::from_secs(30);

impl TaskIrCatalogue {
    pub(super) fn ask_before_a_divorce(&mut self) -> Result<()> {
        for (id, last) in [(DIVORCE, "TakeItem"), (LETTER, "FreeMarry")] {
            let script = find(&mut self.server_scripts, id)?;
            let at = place(script, |line| is_call(line, last))?;
            let line = script.instructions[at].source_line;
            let mut then = Vec::new();
            if id == LETTER {
                // `UseItem(0)`, as for whoever is not married.
                let keep_it = (script.instructions[..at].iter())
                    .find(|line| is_call(line, "UseItem"))
                    .ok_or_else(|| anyhow!("{LETTER} refuses nobody"))?;
                then.push(keep_it.clone());
            }
            then.push(stop(line)?);
            let mut warn = call(WARN, line)?;
            warn.arguments = vec![IrArgument {
                kind: "string".into(),
                value: id.into(),
                ..IrArgument::default()
            }];
            let mut ours = vec![warn];
            ours.extend(when(GOES_ON, 0, line, then)?);
            replace(script, at..at, ours)?;
        }

        let script = find(&mut self.client_scripts, HEARTLESS_FAIRY)?;
        let at = place(script, |line| {
            line.op == "dialogue" && line.source_line == SURE
        })?;
        ensure!(
            script.instructions[at + 1].op == "choice_prompt",
            "{HEARTLESS_FAIRY} asks nobody now"
        );
        let mut costs = script.instructions[at].clone();
        costs.id = "what-a-divorce-costs".into();
        costs.text = tr!(
            "先说清楚：绝情丹会用掉11颗。从此你们不再是夫妻，也不再是情侣，好感归零；结婚戒指和称号都会留着。对方如果不在线，下次登录时会知道。"
        )
        .into();
        replace(script, at..at, vec![costs])
    }
}

impl PlayerTaskHost<'_> {
    pub(super) fn warn_of_divorce(
        &mut self,
        instruction: &IrInstruction,
        variables: &mut SourceVarList,
    ) -> Result<()> {
        let now = Instant::now();
        let warned = self.player.divorce_warned.take();
        let goes_on = warned.is_some_and(|at| now.saturating_duration_since(at) <= AGAIN);
        variables.insert(GOES_ON.into(), i64::from(goes_on));
        if goes_on {
            return Ok(());
        }
        let (partner, seconds) = (&self.player.partner, AGAIN.as_secs());
        let script = instruction.arguments.first().and_then(IrArgument::string);
        let line = match script {
            Some(DIVORCE) => tr!(
                "离婚会用掉11碗忘情水。从此您和『{}』不再是夫妻，也不再是情侣，好感归零；结婚戒指和称号都会留着。对方如果不在线，下次登录时会知道。确定要离婚，请在{}秒内再来一次。",
                partner,
                seconds
            ),
            Some(LETTER) => tr!(
                "用休书就是离婚。从此您和『{}』不再是夫妻，也不再是情侣，好感归零；结婚戒指和称号都会留着。对方如果不在线，下次登录时会知道。确定要离婚，请在{}秒内再用一次；这次休书没有用掉。",
                partner,
                seconds
            ),
            _ => bail!("{} divorces nobody", instruction.raw),
        };
        self.player.divorce_warned = Some(now);
        self.effects.system_messages.push(line);
        Ok(())
    }
}
