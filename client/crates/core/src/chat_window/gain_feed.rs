//! Compact the newest-first display only. Full chat and history keep each receipt.
//! Never infer importance from words. Only typed gains with an exact known shape
//! can be summed. Unknown wording, losses and item receipts break the run.
use std::borrow::Cow;

use crate::{chat_channel, ChatLine, SystemLineKind};

/// Whether a standalone receipt can start a rolling gain notification.
pub fn is_mergeable_gain(line: &ChatLine) -> bool {
    Totals::default().add(line)
}

/// Return the displayed line and how many source rows it represents.
pub fn gain_feed<'a>(
    lines: impl Iterator<Item = &'a ChatLine>,
) -> impl Iterator<Item = (Cow<'a, ChatLine>, usize)> {
    let mut lines = lines.peekable();
    std::iter::from_fn(move || {
        let first = lines.next()?;
        let mut count = 1;
        let mut totals = Totals::default();
        if totals.add(first) {
            while lines.peek().is_some_and(|next| totals.add(next)) {
                lines.next();
                count += 1;
            }
        }
        let mut row = Cow::Borrowed(first);
        if count > 1 {
            row.to_mut().text = totals.label();
        }
        Some((row, count))
    })
}

// A balance delta may already include the proceeds of recycling. Keep the two
// sources separate, just as in the detailed log.
#[derive(Default)]
struct Totals {
    recycled: usize,
    money: u128,
    numen: u128,
    stats: [u128; 5],
}

impl Totals {
    fn add(&mut self, line: &ChatLine) -> bool {
        if line.channel != chat_channel::SYSTEM
            || line.kind() != SystemLineKind::Gain
            || line.shown.is_some()
            || !line.from.is_empty()
            || !line.to.is_empty()
        {
            return false;
        }
        if let Some((money, numen)) = recycle(&line.text) {
            self.recycled += 1;
            self.money += u128::from(money);
            self.numen += u128::from(numen);
            return true;
        }
        if let Some((index, value)) = stat(&line.text) {
            self.stats[index] += u128::from(value);
            return true;
        }
        false
    }

    fn label(self) -> String {
        let mut parts = Vec::new();
        if self.recycled > 0 {
            parts.push(format!(
                "{}×{} {}{} + {}{}",
                crate::tr!("自动回收"),
                self.recycled,
                self.money,
                crate::tr!("钱"),
                self.numen,
                crate::tr!("元神")
            ));
        }
        let units = [
            crate::tr!("钱"),
            crate::tr!("经验"),
            crate::tr!("元神"),
            crate::tr!("声望"),
            crate::tr!("好感"),
        ];
        for (value, unit) in self.stats.into_iter().zip(units) {
            if value > 0 {
                parts.push(format!("{unit}+{value}"));
            }
        }
        parts.join(" · ")
    }
}

fn stat(text: &str) -> Option<(usize, u64)> {
    // These are the same one-value templates used by action_feedback::stat_lines.
    // Match without allocating a token vector for each HUD row on every frame.
    let templates = [
        crate::tr!("你得到了{amt} 钱"),
        crate::tr!("你得到了{exp}经验"),
        crate::tr!("你得到了{numen}元神"),
        crate::tr!("你得到了{fame}声望"),
        crate::tr!("你得到了{favor}好感"),
    ];
    templates.iter().enumerate().find_map(|(index, template)| {
        let (prefix, rest) = template.split_once('{')?;
        let (_, suffix) = rest.split_once('}')?;
        let n = amount(text.strip_prefix(prefix)?.strip_suffix(suffix)?)?;
        (n > 0).then_some((index, n))
    })
}

fn recycle(text: &str) -> Option<(u64, u64)> {
    // The server localizes this template before transmission (server.messages
    // is not in the UI catalogue). Unknown versions remain separate receipts.
    let template = match crate::i18n::ui_locale() {
        crate::i18n::Locale::ZhCn => {
            crate::tr!("【自动回收】击杀「{}」掉落装备已回收，获得 {} 钱、{} 元神")
        }
        crate::i18n::Locale::En => {
            "[Auto Recycle] Gear from {} was recycled for {} coins and {} Numen"
        }
    };
    let mut parts = template.split("{}");
    let body = text.strip_prefix(parts.next()?)?;
    let (_, value) = body.rsplit_once(parts.next()?)?;
    let (money, numen) = value.split_once(parts.next()?)?;
    Some((amount(money)?, amount(numen.strip_suffix(parts.next()?)?)?))
}

// The server's money formatter is exact: 1亿2万3千45, or comma groups.
// Never accept a partial number, an unknown unit or an overflow.
fn amount(mut text: &str) -> Option<u64> {
    fn digits(text: &str) -> Option<u64> {
        text.bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| text.parse().ok())?
    }
    if text.contains(',') {
        let n = digits(&text.replace(',', ""))?;
        return (crate::v3_ui::format_money_commas(n) == text).then_some(n);
    }
    let mut total = 0u64;
    for (unit, factor) in [('亿', 100_000_000), ('万', 10_000), ('千', 1_000)] {
        if let Some((part, rest)) = text.split_once(unit) {
            total = total.checked_add(digits(part)?.checked_mul(factor)?)?;
            text = rest;
        }
    }
    if text.is_empty() && total > 0 {
        Some(total)
    } else {
        total.checked_add(digits(text)?)
    }
}
