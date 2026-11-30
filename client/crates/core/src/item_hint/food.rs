//! Kind-11 food lines of the item hint.
//!
//! The source `KmItem::DrawHint` rows (每秒恢复…, 持续恢复时间) are kept as
//! they were. Each scaled resource then adds the remake's restore floor and
//! what one use restores for the viewing character now
//! (docs/potion-scaling-design.md); the server stays authoritative. That text
//! is two rows because one row is wider than the fixed 132-pixel hint panel.
use super::model::{HintLine, HintTone};
use crate::ItemTooltip;

/// The per-second label and the pool name of life, thew and mana.
fn resources() -> [(&'static str, &'static str); 3] {
    [
        (crate::tr!("每秒恢复生命"), crate::tr!("生命")),
        (crate::tr!("每秒恢复体力"), crate::tr!("体力")),
        (crate::tr!("每秒恢复法力"), crate::tr!("法力")),
    ]
}

pub(super) fn lines(tooltip: &ItemTooltip) -> Vec<HintLine> {
    let seconds = tooltip.duration_seconds.max(1);
    let flats = [tooltip.life, tooltip.thew, tooltip.mana];
    let mut lines = Vec::new();
    for ((label, _), flat) in resources().iter().zip(flats) {
        if flat != 0 {
            lines.push(HintLine::new(
                format!("{label} {}", flat / seconds),
                HintTone::White,
            ));
        }
    }
    lines.push(HintLine::new(
        crate::tr!("持续恢复时间 {}秒", tooltip.duration_seconds),
        HintTone::White,
    ));
    for ((_, pool), restore) in resources().iter().zip(tooltip.food_restore) {
        if restore.flat > 0 && restore.pct_bp > 0 {
            lines.push(HintLine::new(
                crate::tr!(
                    "回复{pool} max({}, {})",
                    restore.flat,
                    percent(restore.pct_bp)
                ),
                HintTone::Green,
            ));
            lines.push(HintLine::new(
                crate::tr!("当前约 {} 点 / {seconds} 秒", restore.amount),
                HintTone::Green,
            ));
        }
    }
    lines
}

/// Basis points as a short percentage: 400 → `4%`, 460 → `4.6%`, 1 → `0.01%`.
fn percent(basis_points: u16) -> String {
    let whole = basis_points / 100;
    let fraction = basis_points % 100;
    match fraction {
        0 => format!("{whole}%"),
        _ if fraction % 10 == 0 => format!("{whole}.{}%", fraction / 10),
        _ => format!("{whole}.{fraction:02}%"),
    }
}

#[cfg(test)]
#[path = "food_tests.rs"]
mod tests;
