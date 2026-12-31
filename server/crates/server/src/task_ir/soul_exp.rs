//! 魔魄 is how a character levels after 三飞 (owner decision 2026-12-24).
//!
//! Killing gives a hundred experience a monster while level 90 asks for four
//! hundred million, so a 魔魄 pays a fixed experience on top of the source
//! script's own random reward. That reward is 元神 two times out of seven,
//! about 110 a 魔魄, and 元神 income must not rise; so a character exchanges
//! only so many a day, and keeps the others for tomorrow. Both numbers are
//! `soul_exchange` in `data/v3/economy.json`.
//!
//! The count lives in the character's source `Day` section, which the source
//! day change clears and the save already carries. Whoever stands at the
//! level cap gets no fixed experience: it would turn into 元神.

use super::{PlayerTaskHost, TaskIrCatalogue};
use anyhow::{anyhow, ensure, Result};
use xlqy3_shared::formulas;
use xlqy3_shared::models::PlayerState;

const SOUL_SCRIPT: &str = xlqy3_shared::tr!("task\\宝洞\\魔魄奖励.txt");
const DAY: &str = "Day";
const COUNT: &str = xlqy3_shared::tr!("魔魄经验");
/// `GetItem("魔魄",1,$MP)` of that script; nobody has one who has used up
/// the day.
pub(super) const FIND_SOUL: &str = "GetSoulOfTheDay";
/// `TakeItem("魔魄",1)` of that script, which also pays the experience.
pub(super) const TAKE_SOUL: &str = "TakeSoulForExp";

/// What a player who may exchange no more 魔魄 today is told (`daily_count <= 0` means unlimited).
pub(crate) fn day_is_used_up(player: &PlayerState) -> Option<String> {
    let limit = crate::v3_config::current().economy.soul_exchange.daily_count;
    if limit <= 0 {
        return None;
    }
    (crate::task_state::source_value(player, DAY, COUNT) >= limit)
        .then(|| xlqy3_shared::tr!("今日已兑换{}个魔魄，请明日再来", limit))
}

impl TaskIrCatalogue {
    pub(super) fn install_daily_soul_exp(&mut self) -> Result<()> {
        let script = self
            .server_scripts
            .iter_mut()
            .find(|script| script.id == SOUL_SCRIPT)
            .ok_or_else(|| anyhow!("missing {SOUL_SCRIPT}"))?;
        for (source, ours) in [("GetItem", FIND_SOUL), ("TakeItem", TAKE_SOUL)] {
            let mut calls = script.instructions.iter_mut().filter(|instruction| {
                instruction.op == "host_call" && instruction.host_name == source
            });
            let call = calls
                .next()
                .ok_or_else(|| anyhow!("{SOUL_SCRIPT} has no {source}"))?;
            ensure!(calls.next().is_none(), "{SOUL_SCRIPT} has two {source}");
            call.host_name = ours.into();
        }
        Ok(())
    }
}

impl PlayerTaskHost<'_> {
    pub(super) fn refuse_daily_soul(&mut self) -> bool {
        let Some(told) = day_is_used_up(self.player) else {
            return false;
        };
        // Ten exchanges run in one command.
        if self.effects.system_messages.last() != Some(&told) {
            self.effects.system_messages.push(told);
        }
        true
    }

    pub(super) fn reward_daily_soul(&mut self) -> Result<()> {
        let rule = crate::v3_config::current().economy.soul_exchange;
        crate::task_state::adjust_source_value(self.player, DAY, COUNT, 1)?;
        self.mutated = true;
        self.effects.state_changed = true;
        if self.player.level >= formulas::source_top_level(self.player.asc_class) {
            return Ok(());
        }
        let (leveled_up, _) = formulas::add_exp(self.player, rule.exp);
        self.effects.attributes_changed |= leveled_up;
        self.effects.leveled_up |= leveled_up;
        let line = if rule.daily_count > 0 {
            xlqy3_shared::tr!(
                "魔魄助你修行，获得{}经验（今日{}/{}）",
                rule.exp,
                crate::task_state::source_value(self.player, DAY, COUNT),
                rule.daily_count
            )
        } else {
            xlqy3_shared::tr!("魔魄助你修行，获得{}经验", rule.exp)
        };
        self.effects.system_messages.push(line);
        Ok(())
    }
}
