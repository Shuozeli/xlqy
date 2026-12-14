//! Item hint text (原 `KmItem::DrawHint`).
//!
//! Composes the ordered hint lines of an [`ItemTooltip`] with a renderer-neutral
//! colour tone, so the Bevy screen UI and the text web client show the same
//! item detail text. Renderers map [`HintTone`] to their own colours.

mod body;
mod food;
mod head;
#[cfg(test)]
mod i18n_tests;
mod model;
mod pet;
mod stats;
#[cfg(test)]
mod tests;
mod wrap;

pub use head::sell_price;
pub use model::{HintLine, HintTone};

/// `2026-11-26` for a local calendar day since 1970-01-01: the source
/// `m_Date` wording (year-month-day, no zero padding).
pub fn date_text(day: i32) -> String {
    // Howard Hinnant's civil_from_days.
    let z = i64::from(day) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y}-{m}-{d}")
}

/// `有效期至 2026-11-26` (source `KmItem::DrawHint`, `m_Date` line).
pub fn valid_until(day: i32) -> String {
    crate::tr!("有效期至 {}", date_text(day))
}

use crate::ItemTooltip;

/// The hint lines of `tooltip`, top to bottom, exactly as the source draws them.
pub fn hint_lines(tooltip: &ItemTooltip) -> Vec<HintLine> {
    let kind = head::kind_index(tooltip.kind);
    let mut lines = head::lines(tooltip, kind);
    if tooltip.unidentified {
        lines.push(HintLine::new(crate::tr!("物品未鉴定"), HintTone::Red));
        return wrap::fit(lines);
    }
    body::identity_lines(tooltip, kind, &mut lines);
    if kind == head::FOOD && tooltip.duration_seconds > 0 {
        lines.extend(food::lines(tooltip));
    } else if kind == head::PET_FOOD && tooltip.duration_seconds > 0 {
        lines.extend(pet::food_lines(tooltip));
    }
    if kind == head::PET {
        lines.extend(pet::stat_lines(tooltip));
    }
    stats::lines(tooltip, kind, &mut lines);
    stats::progression_lines(tooltip, &mut lines);
    body::footer_lines(tooltip, kind, &mut lines);
    wrap::fit(lines)
}
