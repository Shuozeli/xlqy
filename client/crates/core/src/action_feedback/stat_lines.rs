//! System-log lines for character stat changes, derived from the
//! authoritative snapshot exactly as the source client derived them from each
//! `NM_SPC_*` value it received (GameClient GameMain.cpp:2568-2688):
//!
//! | Stat | Gain line (threshold) | Loss line (threshold) |
//! |---|---|---|
//! | 仙币 `RecvSpcGold` | 你得到了N仙币 (≥ 10) | 你失去了N仙币 (≥ 10) |
//! | 仓库 `RecvSpcStoreGold` | 你存了N仙币 (≥ 10) | 你取了N仙币 (≥ 10) |
//! | 经验 `RecvSpcExp` | 你得到了N经验 (≥ 1000) | 你失去了N经验 (≥ 10) |
//! | 元神 `RecvSpcNumen` | 你得到了N元神 (≥ 10) | 你失去了N元神 (≥ 10) |
//! | 声望 `RecvSpcFame` | 你得到了N声望 (> 0) | 你失去了N声望 (> 0) |
//! | 好感 `RecvSpcFavor` | 你得到了N好感 (≥ 10) | 你失去了N好感 (≥ 10) |
//!
//! Each line goes through `KmSystemLog::AddLog` (【系】 prefix, colour slot 6,
//! 1000-line cap), i.e. the SYSTEM channel here. 元宝 has no line: the source
//! `元宝` command only stores the new balance (GameMain.cpp:3458-3463).
//!
//! The same baseline carries the unfinished task requirements, so the
//! `KmTaskLog::CheckFinish` line 「完成〖任务〗任务的 X 」 (TaskLog.cpp:466-522)
//! is logged once when a requirement of an accepted step becomes complete.
//!
//! Deriving from deltas covers every server path at once (shops, repairs,
//! death penalty, scripts, trades, stalls), which is why the server sends no
//! gain lines of its own.

use std::sync::atomic::{AtomicI64, Ordering};

use crate::{SystemLineKind, WorldSnapshot};

/// Smallest experience gain that gets a line. The source value is 1000; the
/// phone has no room for the character window beside the fight and logs every
/// kill instead (`set_exp_line_minimum`).
static EXP_LINE_MINIMUM: AtomicI64 = AtomicI64::new(1000);

/// Set once at client start.
pub fn set_exp_line_minimum(minimum: i64) {
    EXP_LINE_MINIMUM.store(minimum.max(1), Ordering::Relaxed);
}

/// The stat values before one authoritative frame is applied.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StatBaseline {
    name: String,
    gold: i64,
    store_gold: Option<i64>,
    exp: i64,
    numen: i64,
    fame: i64,
    favor: i64,
    /// (task id, step, objective index) of every incomplete requirement.
    unfinished: Vec<(String, i32, usize)>,
}

impl StatBaseline {
    pub fn capture(world: &WorldSnapshot) -> Self {
        Self {
            name: world.char.name.clone(),
            gold: world.char.gold,
            store_gold: world.store_gold_known.then_some(world.store_gold),
            exp: world.char.exp,
            numen: world.char.numen,
            fame: world.char.fame,
            favor: world.char.favor,
            unfinished: world
                .quests
                .iter()
                .flat_map(|quest| {
                    let objectives = quest.objectives.iter().enumerate();
                    objectives
                        .filter(|(_, objective)| !objective.complete)
                        .map(|(index, _)| (quest.id.clone(), quest.step, index))
                })
                .collect(),
        }
    }

    /// Append the source lines for every change since `capture`. A frame that
    /// switched characters (or arrived before login) is a new baseline, not a
    /// change, and logs nothing.
    pub fn record_changes(&self, world: &mut WorldSnapshot) -> bool {
        if self.name.is_empty() || self.name != world.char.name {
            return false;
        }
        let gains = self.gains(world);
        let finished = self.finished_requirements(world);
        let changed = !gains.is_empty() || !finished.is_empty();
        for line in gains {
            super::push_line_of(world, SystemLineKind::Gain, line);
        }
        for line in finished {
            super::push_system_line(world, line);
        }
        changed
    }

    fn gains(&self, world: &WorldSnapshot) -> Vec<String> {
        let mut lines = Vec::new();
        let gold = world.char.gold - self.gold;
        if gold >= 10 {
            let amt = crate::v3_ui::format_money_zh(gold as u64);
            lines.push(crate::tr!(fmt "你得到了{amt} 钱"));
        }
        if gold <= -10 {
            let amt = crate::v3_ui::format_money_zh((-gold) as u64);
            lines.push(crate::tr!(fmt "你失去了{amt} 钱"));
        }
        if let Some(before) = self.store_gold.filter(|_| world.store_gold_known) {
            let gold = world.store_gold - before;
            if gold >= 10 {
                let amt = crate::v3_ui::format_money_zh(gold as u64);
                lines.push(crate::tr!(fmt "你存了{amt} 钱"));
            }
            if gold <= -10 {
                let amt = crate::v3_ui::format_money_zh((-gold) as u64);
                lines.push(crate::tr!(fmt "你取了{amt} 钱"));
            }
        }
        let exp = world.char.exp - self.exp;
        if exp >= EXP_LINE_MINIMUM.load(Ordering::Relaxed) {
            lines.push(crate::tr!(fmt "你得到了{exp}经验"));
        }
        if exp <= -10 {
            let exp = -exp;
            lines.push(crate::tr!(fmt "你失去了{exp}经验"));
        }
        let numen = world.char.numen - self.numen;
        if numen >= 10 {
            lines.push(crate::tr!(fmt "你得到了{numen}元神"));
        }
        if numen <= -10 {
            let numen = -numen;
            lines.push(crate::tr!(fmt "你失去了{numen}元神"));
        }
        let fame = world.char.fame - self.fame;
        if fame > 0 {
            lines.push(crate::tr!(fmt "你得到了{fame}声望"));
        }
        if fame < 0 {
            let fame = -fame;
            lines.push(crate::tr!(fmt "你失去了{fame}声望"));
        }
        let favor = world.char.favor - self.favor;
        if favor >= 10 {
            lines.push(crate::tr!(fmt "你得到了{favor}好感"));
        }
        if favor <= -10 {
            let favor = -favor;
            lines.push(crate::tr!(fmt "你失去了{favor}好感"));
        }
        lines
    }

    fn finished_requirements(&self, world: &WorldSnapshot) -> Vec<String> {
        let mut lines = Vec::new();
        for quest in &world.quests {
            for (index, objective) in quest.objectives.iter().enumerate() {
                let key = (quest.id.clone(), quest.step, index);
                if objective.complete && self.unfinished.contains(&key) {
                    let (task, need) = (&quest.title, &objective.target);
                    lines.push(crate::tr!(fmt "完成〖{task}〗任务的 {need} "));
                }
            }
        }
        lines
    }
}
