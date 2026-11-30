//! Identified-item property lines and the closing flag/description lines.
use super::head::{FOOD, PET, WEAPON};
use super::model::{HintLine, HintTone};
use crate::ItemTooltip;

/// 下品 .. 极品 (`m_Quality` 0..4).
fn quality(index: i64) -> &'static str {
    match index {
        ..=0 => crate::tr!("下"),
        1 => crate::tr!("中"),
        2 => crate::tr!("上"),
        3 => crate::tr!("精"),
        _ => crate::tr!("极"),
    }
}

/// 凡器 .. 神器, or 凡兽 .. 神兽 for a pet (`m_Class` 0..4).
fn class(index: i64, pet: bool) -> &'static str {
    match (index, pet) {
        (..=0, false) => crate::tr!("凡器"),
        (1, false) => crate::tr!("法器"),
        (2, false) => crate::tr!("宝器"),
        (3, false) => crate::tr!("仙器"),
        (_, false) => crate::tr!("神器"),
        (..=0, true) => crate::tr!("凡兽"),
        (1, true) => crate::tr!("瑞兽"),
        (2, true) => crate::tr!("灵兽"),
        (3, true) => crate::tr!("仙兽"),
        (_, true) => crate::tr!("神兽"),
    }
}

/// Characters per description line (`W = 11 * FONT_WIDTH`, one CJK = 2).
const DESCRIPTION_CHARS: usize = 10;

/// 耐久度, 品质类别, 镶嵌宝石, 五行属性.
pub(super) fn identity_lines(tooltip: &ItemTooltip, kind: usize, lines: &mut Vec<HintLine>) {
    if tooltip.wear_max > 0 && kind <= WEAPON {
        let tone = if tooltip.wear == 0 {
            HintTone::Red
        } else {
            HintTone::White
        };
        lines.push(HintLine::new(
            crate::tr!("耐久度 {}/{}", tooltip.wear, tooltip.wear_max),
            tone,
        ));
    }
    if kind < FOOD {
        let quality = quality(tooltip.quality);
        let class = class(tooltip.item_class, kind == PET);
        lines.push(HintLine::new(
            crate::tr!(fmt "品质类别 {quality}品{class}"),
            HintTone::White,
        ));
    }
    let total_inlays: u32 = tooltip
        .inlay_stacks
        .iter()
        .map(|s| u32::from(s.count))
        .sum();
    if total_inlays > 0 && kind < PET {
        lines.push(HintLine::new(
            crate::tr!("宝石镶嵌 共{}次", total_inlays),
            HintTone::Cyan,
        ));
    }
    if tooltip.wu_xing >= 1 && kind <= PET {
        let element = [crate::tr!("金"), crate::tr!("木"), crate::tr!("水"), crate::tr!("火"), crate::tr!("土")]
            .get(tooltip.wu_xing.saturating_sub(1) as usize)
            .copied()
            .unwrap_or(crate::tr!("无"));
        lines.push(HintLine::new(
            crate::tr!(fmt "五行属性 {element}"),
            HintTone::White,
        ));
    }
}

/// 不可丢弃/交易/出售, 已经绑定/认主, 有效期至, and the chunked description.
pub(super) fn footer_lines(tooltip: &ItemTooltip, kind: usize, lines: &mut Vec<HintLine>) {
    for (flag, label) in [
        (tooltip.cannot_drop, crate::tr!("不可丢弃")),
        (tooltip.cannot_trade, crate::tr!("不可交易")),
        (tooltip.cannot_player_sell, crate::tr!("不可出售")),
    ] {
        if flag {
            lines.push(HintLine::new(label, HintTone::Cyan));
        }
    }
    if tooltip.bound {
        let label = if kind > PET {
            crate::tr!("已经绑定")
        } else {
            crate::tr!("已经认主")
        };
        lines.push(HintLine::new(label, HintTone::Yellow));
    }
    // Source `if (m_Date[0])`: `有效期至 %s` in Color[2].
    if tooltip.expires_at_day != 0 {
        lines.push(HintLine::new(
            super::valid_until(tooltip.expires_at_day),
            HintTone::Yellow,
        ));
    }
    if !crate::i18n::text::contains_cjk(&tooltip.description) {
        // A translated description wraps at word boundaries: ten-character
        // chunks would cut English words apart.
        for line in super::wrap::words(&tooltip.description, super::wrap::HINT_CELLS) {
            lines.push(HintLine::new(line, HintTone::Description));
        }
        return;
    }
    let chars = tooltip.description.chars().collect::<Vec<_>>();
    for chunk in chars.chunks(DESCRIPTION_CHARS) {
        lines.push(HintLine::new(
            chunk.iter().collect::<String>(),
            HintTone::Description,
        ));
    }
}
