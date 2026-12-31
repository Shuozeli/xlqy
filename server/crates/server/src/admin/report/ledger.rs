//! What `server admin ledger` prints.

use chrono::NaiveDate;

use super::{clock, Report};
use crate::item_ledger::query::{Filter, Found, Gainer, Instance, Line, Sum};

pub(in crate::admin) fn found(
    report: &mut Report,
    filter: &Filter,
    instance: Option<&Instance>,
    found: &Found,
) {
    if let Some(id) = filter.instance {
        report.line(match instance {
            Some(it) => {
                let owner = it.owner.as_deref();
                let owner = owner.unwrap_or(xlqy3_shared::tr!("已经不在任何人身上"));
                let look = in_brackets(&it.look);
                xlqy3_shared::tr!("#{} {}{}，现在：{}", id, it.name, look, owner)
            }
            None => xlqy3_shared::tr!("账本里没有 #{}", id),
        });
    }
    if found.all == 0 {
        report.line(xlqy3_shared::tr!("没有记录"));
        return;
    }
    let shown = found.lines.len();
    if i64::try_from(shown).is_ok_and(|shown| shown < found.all) {
        report.line(xlqy3_shared::tr!(
            "共 {} 行，只列最近 {} 行（--limit 可以多列）",
            found.all,
            shown
        ));
    }
    for line in &found.lines {
        report.line(entry(line, filter));
    }
    report.line(xlqy3_shared::tr!("按来源合计："));
    for sum in &found.sums {
        let what = match filter.item {
            Some(_) => String::new(),
            None => format!("{}  ", sum.what),
        };
        report.line(format!("  {what}{}", total(sum)));
    }
}

fn in_brackets(look: &str) -> String {
    match look {
        "" => String::new(),
        look => xlqy3_shared::tr!("（{}）", look),
    }
}

fn entry(line: &Line, filter: &Filter) -> String {
    let mut text = clock(line.at.saturating_mul(1000));
    if filter.character.is_none() || line.who.contains('#') {
        text += &format!("  {}", line.who);
    }
    text += &format!("  {}", line.what);
    if let Some(id) = line.instance {
        text += &format!("#{id}{}", in_brackets(&line.look));
    }
    if line.bound {
        text += xlqy3_shared::tr!("（绑定）");
    }
    text += &match (line.amount, line.moved) {
        (0, 1..) => xlqy3_shared::tr!("  存入仓库 {}", line.moved),
        (0, ..0) => xlqy3_shared::tr!("  取出仓库 {}", -line.moved),
        (0, 0) => xlqy3_shared::tr!("  有变化").to_owned(),
        (amount, _) => format!("  {amount:+}"),
    };
    if line.times > 1 {
        text += &xlqy3_shared::tr!("（{} 次）", line.times);
    }
    text += &xlqy3_shared::tr!("  余 {}  {}", line.balance, line.source);
    if let Some(other) = &line.other {
        text += &xlqy3_shared::tr!("  对方：{}", other);
    }
    text
}

fn total(sum: &Sum) -> String {
    let mut parts = vec![sum.source.clone()];
    if sum.gained > 0 {
        parts.push(format!("+{}", sum.gained));
    }
    if sum.lost > 0 {
        parts.push(format!("-{}", sum.lost));
    }
    parts.push(xlqy3_shared::tr!("（{} 次）", sum.times));
    parts.join(" ")
}

pub(in crate::admin) fn top(
    report: &mut Report,
    item: &str,
    day: NaiveDate,
    gainers: &[Gainer],
    limit: u32,
) {
    if gainers.is_empty() {
        report.line(xlqy3_shared::tr!("{} 没有人得到“{}”", day, item));
        return;
    }
    let all: i64 = gainers.iter().map(|gainer| gainer.gained).sum();
    report.line(xlqy3_shared::tr!(
        "{} “{}”：{} 个角色一共得到 {}（倒手的也算）",
        day,
        item,
        gainers.len(),
        all
    ));
    for (place, gainer) in (1..=limit).zip(gainers) {
        report.line(xlqy3_shared::tr!(
            "{}. {}  得到 {}  用掉或转走 {}",
            place,
            gainer.who,
            gainer.gained,
            gainer.lost
        ));
        for sum in &gainer.sums {
            report.line(format!("     {}", total(sum)));
        }
    }
}

pub(in crate::admin) fn lost(report: &mut Report, lost: u64) {
    if lost > 0 {
        report.line(xlqy3_shared::tr!(
            "注意：服务器启动以来有 {} 次存盘账本没有来得及写，那些变化写成了“账本缺口”",
            lost
        ));
    }
}
