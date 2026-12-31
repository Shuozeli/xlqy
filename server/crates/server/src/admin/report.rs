//! What the commands answer.

use std::collections::BTreeMap;
use std::fmt::Display;
use std::time::Duration;

use super::commands::{Holder, Planned, Started};
use super::edit::Outcome;
use super::engine::{Applied, Looked};
use super::places::{Part, Place, Spot};
use crate::db::admin_log::{Change, ChangedCharacter, OpenPart};

mod character;
pub(super) mod ledger;
pub(super) use character::character;

#[derive(Debug, Default)]
pub(super) struct Report {
    pub text: String,
    /// Some characters could not be changed.
    pub failed: bool,
}

impl Report {
    pub(super) fn said(line: &str) -> Self {
        let mut report = Self::default();
        report.line(line);
        report
    }

    fn line(&mut self, line: impl Display) {
        self.text.push_str(&format!("{line}\n"));
    }
}

fn whether_online(online: bool) -> &'static str {
    if online {
        xlqy3_shared::tr!("在线")
    } else {
        xlqy3_shared::tr!("离线")
    }
}

/// "背包第 3 格 ×2", with the slots counted from 1 as players do.
fn at(place: Place, slot: u64, quantity: u64) -> String {
    let label = place.label();
    match place {
        Place::Cursor => format!("{label} ×{quantity}"),
        Place::Mail => xlqy3_shared::tr!("{}（第 {} 封）×{}", label, slot, quantity),
        _ => xlqy3_shared::tr!("{}第 {} 格 ×{}", label, slot + 1, quantity),
    }
}

fn spots(spots: &[Spot]) -> String {
    let spots = spots.iter().map(|s| at(s.place, s.slot, s.quantity));
    spots.collect::<Vec<_>>().join("、")
}

fn parts(parts: &[Part]) -> String {
    let parts = parts.iter().map(|p| at(p.place, p.slot, p.quantity));
    parts.collect::<Vec<_>>().join("、")
}

/// One character of a preview or a result.
fn character_line(name: &str, online: bool, outcome: &Outcome) -> String {
    let mut line = format!(
        "  {name}（{}）{} → {}",
        whether_online(online),
        outcome.before,
        outcome.after
    );
    if !outcome.parts.is_empty() {
        line += &format!("：{}", parts(&outcome.parts));
    }
    if outcome.short > 0 {
        line += &xlqy3_shared::tr!("；有 {} 个已经用掉、转走或改造过，收不回", outcome.short);
    }
    if outcome.no_room > 0 {
        line += &xlqy3_shared::tr!(
            "；有 {} 个放不下（背包或邮箱满了），腾出位置后可以再撤销一次",
            outcome.no_room
        );
    }
    line
}

pub(super) fn unreadable(report: &mut Report, names: &[String]) {
    if !names.is_empty() {
        report.failed = true;
        report.line(xlqy3_shared::tr!(
            "注意：有 {} 个角色的存档读不出来，没有算在内：{}",
            names.len(),
            names.join("、")
        ));
    }
}

pub(super) fn found(item: &str, looked_at: usize, mut found: Looked<Holder>) -> Report {
    let mut report = Report::default();
    unreadable(&mut report, &found.unreadable);
    let total: u64 = found.found.iter().map(Holder::count).sum();
    report.line(xlqy3_shared::tr!(
        "“{}”全服共 {} 个，在 {} 个角色身上（查了 {} 个角色）",
        item,
        total,
        found.found.len(),
        looked_at
    ));
    let mut places: BTreeMap<Place, u64> = BTreeMap::new();
    for spot in found.found.iter().flat_map(|holder| &holder.spots) {
        *places.entry(spot.place).or_default() += spot.quantity;
    }
    if places.len() > 1 {
        let places = places.iter().map(|(p, n)| format!("{} {n}", p.label()));
        let places: Vec<_> = places.collect();
        report.line(xlqy3_shared::tr!("按位置：{}", places.join("、")));
    }
    let most_first = |h: &Holder| (std::cmp::Reverse(h.count()), h.name.clone());
    found.found.sort_by_cached_key(most_first);
    for holder in &found.found {
        report.line(format!(
            "  {}（{}）{}：{}",
            holder.name,
            whether_online(holder.online),
            holder.count(),
            spots(&holder.spots)
        ));
    }
    report
}

pub(super) fn left_over(report: &mut Report, item: &str, left: &Looked<Holder>) {
    let total: u64 = left.found.iter().map(Holder::count).sum();
    if total == 0 {
        report.line(xlqy3_shared::tr!("再查一遍：全服已经没有“{}”", item));
        return;
    }
    let names: Vec<_> = left.found.iter().map(|h| h.name.as_str()).collect();
    report.line(xlqy3_shared::tr!(
        "再查一遍：全服还有 {} 个“{}”（执行时又得到的），在：{}",
        total,
        item,
        names.join("、")
    ));
}

pub(super) fn nothing_to_do(report: &mut Report, item: &str, not: &[Planned]) {
    if not.is_empty() {
        report.line(xlqy3_shared::tr!("没有角色有“{}”，什么都不用改", item));
    }
    refused(report, not);
}

/// Characters a command does nothing to, and why.
pub(super) fn refused(report: &mut Report, planned: &[Planned]) {
    for planned in planned {
        if let Some(why) = planned.outcome.refused {
            report.failed = true;
            let online = whether_online(planned.online);
            report.line(format!("  {}（{online}）{why}", planned.name));
        }
    }
}

fn units(outcome: &Outcome) -> u64 {
    outcome.parts.iter().map(|part| part.quantity).sum()
}

pub(super) fn preview(report: &mut Report, item: &str, would: &[Planned], not: &[Planned]) {
    report.line(xlqy3_shared::tr!(
        "预览，还没有改：“{}”涉及 {} 个角色，共 {} 个（改前 → 改后）",
        item,
        would.len(),
        would.iter().map(|w| units(&w.outcome)).sum::<u64>()
    ));
    for planned in would {
        report.line(character_line(
            &planned.name,
            planned.online,
            &planned.outcome,
        ));
    }
    for planned in not.iter().filter(|p| p.outcome.refused.is_none()) {
        report.line(character_line(
            &planned.name,
            planned.online,
            &planned.outcome,
        ));
    }
    refused(report, not);
    report.line(xlqy3_shared::tr!(
        "真的要改，请在同一条命令后面加上 --apply --reason \"原因\""
    ));
}

/// What was really done, and where it is not what the preview of a moment
/// ago said.
pub(super) fn applied(
    report: &mut Report,
    item: &str,
    change: &Started,
    planned: &[Planned],
    mut results: Vec<(String, anyhow::Result<Applied>)>,
) {
    results.sort_by(|left, right| left.0.cmp(&right.0));
    let planned: BTreeMap<&str, &Planned> = planned.iter().map(|p| (p.name.as_str(), p)).collect();
    let (mut characters, mut total) = (0_u64, 0_u64);
    let mut lines = Vec::new();
    for (name, result) in results {
        let (online, outcome) = match result {
            Ok(Applied::Done { online, outcome }) => (online, outcome),
            Ok(Applied::Gone) => {
                lines.push(xlqy3_shared::tr!("  {}：刚刚被删除或改名，没有改", name));
                continue;
            }
            Err(error) => {
                report.failed = true;
                let error = format!("{error:#}");
                lines.push(xlqy3_shared::tr!("  {}：没有改成：{}", name, error));
                continue;
            }
        };
        let mut line = character_line(&name, online, &outcome);
        if let Some(why) = outcome.refused {
            report.failed = true;
            line += &format!("：{why}");
        }
        if let Some(planned) = planned.get(name.as_str()) {
            let before = &planned.outcome;
            if units(before) != units(&outcome) || before.before != outcome.before {
                line += &xlqy3_shared::tr!(
                    "（和执行前查到的不同：那时有 {} 个，打算动 {} 个）",
                    before.before,
                    units(before)
                );
            }
        }
        characters += u64::from(outcome.changed());
        total += units(&outcome);
        lines.push(line);
    }
    report.line(xlqy3_shared::tr!(
        "已执行，第 {} 号改动：“{}”改了 {} 个角色，共 {} 个（改前 → 改后）",
        change.id,
        item,
        characters,
        total
    ));
    for line in lines {
        report.line(line);
    }
    report.line(xlqy3_shared::tr!("改之前的备份：{}", change.backup));
    if !change.is_undo {
        report.line(xlqy3_shared::tr!("要撤销，用：undo {}", change.id));
    }
}

pub(super) fn already_undone(report: &mut Report, id: i64) {
    report.line(xlqy3_shared::tr!(
        "第 {} 号改动已经全部撤销过，没有再改",
        id
    ));
}

pub(super) fn gone<'a>(report: &mut Report, names: impl Iterator<Item = &'a str>) {
    let names: Vec<_> = names.collect();
    if !names.is_empty() {
        report.failed = true;
        report.line(xlqy3_shared::tr!(
            "有 {} 个角色已经删除，他们的部分撤销不了：{}",
            names.len(),
            names.join("、")
        ));
    }
}

pub(super) fn no_undo_now(report: &mut Report, item: &str, cannot: &[Planned]) {
    report.failed = true;
    report.line(xlqy3_shared::tr!("“{}”现在一个也撤销不了：", item));
    for planned in cannot {
        report.line(character_line(
            &planned.name,
            planned.online,
            &planned.outcome,
        ));
    }
}

fn clock(at_ms: i64) -> String {
    let at_ms = u64::try_from(at_ms).unwrap_or(0);
    let at = crate::inventory::source_local_datetime_at(at_ms);
    at.format("%Y-%m-%d %H:%M:%S").to_string()
}

fn change_line(change: &Change) -> String {
    let unfinished = if change.finished_ms.is_none() {
        xlqy3_shared::tr!("（中途停了，没有做完）")
    } else {
        ""
    };
    xlqy3_shared::tr!(
        "第 {} 号  {}  {}  {}  {} 个角色{}  原因：{}",
        change.id,
        clock(change.at_ms),
        change.new.operator,
        change.new.command,
        change.characters,
        unfinished,
        change.new.reason
    )
}

pub(super) fn history(changes: &[Change]) -> Report {
    let mut report = Report::default();
    if changes.is_empty() {
        report.line(xlqy3_shared::tr!("还没有用管理命令改过东西"));
    }
    for change in changes {
        report.line(change_line(change));
    }
    report
}

pub(super) fn change(
    change: &Change,
    characters: &[ChangedCharacter],
    open: &[OpenPart],
) -> Report {
    let mut report = Report::default();
    report.line(change_line(change));
    report.line(xlqy3_shared::tr!(
        "物品“{}”，改之前的备份：{}",
        change.new.item,
        change.new.backup
    ));
    for character in characters {
        let outcome = Outcome {
            before: character.before,
            after: character.after,
            short: character.short,
            ..Default::default()
        };
        report.line(character_line(&character.name, character.online, &outcome));
    }
    let left: u64 = open.iter().map(|part| part.left).sum();
    report.line(match change.new.undoes {
        Some(id) => xlqy3_shared::tr!("这是对第 {} 号改动的撤销", id),
        None if left == 0 => xlqy3_shared::tr!("已经全部撤销").to_owned(),
        None => xlqy3_shared::tr!("还可以撤销 {} 个", left),
    });
    report
}

/// How long the players may have noticed the command.
pub(super) fn longest(report: &mut Report, took: Duration) {
    if !took.is_zero() {
        report.line(xlqy3_shared::tr!(
            "（占用游戏线程最长的一次：{} 毫秒）",
            format!("{:.2}", took.as_secs_f64() * 1000.0)
        ));
    }
}
