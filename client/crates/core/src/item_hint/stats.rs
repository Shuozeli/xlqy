//! 增加… stat lines and appearance-flag bonus lines.
use super::head::{FOOD, PET, WEAPON};
use super::model::{HintLine, HintTone};
use crate::ItemTooltip;

pub(super) fn lines(tooltip: &ItemTooltip, kind: usize, lines: &mut Vec<HintLine>) {
    if kind <= WEAPON {
        for (label, value) in [
            (crate::tr!("增加命中"), tooltip.accuracy),
            (crate::tr!("增加闪避"), tooltip.dodge),
            (crate::tr!("增加物攻"), tooltip.attack[0]),
            (crate::tr!("增加物防"), tooltip.defend[0]),
            (crate::tr!("增加法攻"), tooltip.attack[1]),
            (crate::tr!("增加法防"), tooltip.defend[1]),
        ] {
            if value != 0 {
                lines.push(HintLine::new(format!("{label} {value}"), HintTone::White));
            }
        }
    }
    if tooltip.speed != 0 && kind < FOOD {
        lines.push(HintLine::new(
            crate::tr!("提高速度 {}", tooltip.speed),
            HintTone::Yellow,
        ));
    }
    if tooltip.luck != 0 && kind <= PET {
        lines.push(HintLine::new(
            crate::tr!("增加幸运 {}", tooltip.luck),
            HintTone::Yellow,
        ));
    }
    flag_lines(tooltip, kind, lines);
}

/// Pet/mount progression, then equipment progression v2: timed scroll
/// effects with their 有效期至 date, then the 洗练 lines coloured by tier.
pub(super) fn progression_lines(tooltip: &ItemTooltip, lines: &mut Vec<HintLine>) {
    // 神兽自动回血 (design §10 decision 38): summoned living class-4 pets
    // automatically recover 200 life per second, in or out of combat.
    if tooltip.kind == crate::ItemKind::Pet && tooltip.item_class >= 4 {
        lines.push(HintLine::new(
            crate::tr!("神兽回血：每秒回复{}点", 200),
            HintTone::Green,
        ));
    }
    // Pet/mount progression (宠物资质, 灵泉回血, 坐骑升阶).
    if tooltip.pet_aptitude > 0 {
        lines.push(HintLine::new(
            crate::tr!("宠物资质 {}级", tooltip.pet_aptitude),
            HintTone::Purple,
        ));
    }
    // Only remake-progressed items carry these lines, so an unprogressed
    // pet keeps the source tooltip exactly.
    if tooltip.pet_spring_expires_day != 0 {
        let heal = if tooltip.pet_spring_heal > 0 && tooltip.pet_spring_interval_secs > 0 {
            crate::tr!(
                "灵泉回血：每{}秒回复{}点",
                tooltip.pet_spring_interval_secs, tooltip.pet_spring_heal
            )
        } else {
            crate::tr!("灵泉回血").to_owned()
        };
        lines.push(HintLine::new(heal, HintTone::Blue));
        lines.push(HintLine::new(
            super::valid_until(tooltip.pet_spring_expires_day),
            HintTone::Yellow,
        ));
    }
    if tooltip.mount_tier > 0 {
        lines.push(HintLine::new(
            crate::tr!("坐骑升阶 {}阶", tooltip.mount_tier),
            HintTone::Purple,
        ));
    }
    for stack in &tooltip.inlay_stacks {
        if stack.count > 0 {
            lines.push(HintLine::new(
                crate::tr!("镶嵌：{}", stack.text()),
                HintTone::Cyan,
            ));
        }
    }
    for line in &tooltip.refine_lines {
        use crate::equipment_progression::RefineTier;
        let tone = match line.tier {
            RefineTier::White => HintTone::White,
            RefineTier::Blue => HintTone::Blue,
            RefineTier::Purple => HintTone::Purple,
            RefineTier::Gold => HintTone::Yellow,
        };
        lines.push(HintLine::new(crate::tr!("洗练：{}", line.text()), tone));
    }
    for affix in &tooltip.v3_innate_affixes {
        let tone = if affix.starts_with('★') {
            HintTone::Yellow
        } else {
            HintTone::Blue
        };
        lines.push(HintLine::new(affix.clone(), tone));
    }
    if !tooltip.v3_enchant_label.is_empty() && tooltip.v3_enchant_remaining_secs > 0 {
        lines.push(HintLine::new(
            crate::tr!("◆ 24h附魔：{}", tooltip.v3_enchant_label),
            HintTone::Cyan,
        ));
        lines.push(HintLine::new(
            crate::tr!(
                "  {}（交易继续计时）",
                crate::v3_ui::format_remaining_duration_zh(tooltip.v3_enchant_remaining_secs)
            ),
            HintTone::Cyan,
        ));
    }
    if tooltip.v3_pet_spring_remaining_secs > 0 {
        lines.push(HintLine::new(
            crate::tr!(
                "◆ 单宠灵泉：{}（随宠转移）",
                crate::v3_ui::format_remaining_duration_zh(tooltip.v3_pet_spring_remaining_secs)
            ),
            HintTone::Green,
        ));
    }
}

fn has_flag(tooltip: &ItemTooltip, bit: u32) -> bool {
    tooltip.appearance_flags & (1 << bit) != 0
}

fn flag_lines(tooltip: &ItemTooltip, kind: usize, lines: &mut Vec<HintLine>) {
    for (bit, label, value) in [
        (20, crate::tr!("增加生命"), tooltip.life),
        (21, crate::tr!("增加体力"), tooltip.thew),
        (22, crate::tr!("增加法力"), tooltip.mana),
    ] {
        if value != 0 && kind < PET && has_flag(tooltip, bit) {
            lines.push(HintLine::new(crate::tr!(fmt "{label} {value}点"), HintTone::Blue));
        }
    }
    for (bit, label, value) in [
        (0, crate::tr!("增加力量"), tooltip.enhance[0]),
        (1, crate::tr!("增加敏捷"), tooltip.enhance[1]),
        (2, crate::tr!("增加体质"), tooltip.enhance[2]),
        (3, crate::tr!("增加精神"), tooltip.enhance[3]),
        (4, crate::tr!("回复生命"), tooltip.restore[0]),
        (5, crate::tr!("回复体力"), tooltip.restore[1]),
        (6, crate::tr!("回复法力"), tooltip.restore[2]),
        (8, crate::tr!("摄取生命"), tooltip.fetch[0]),
        (9, crate::tr!("摄取体力"), tooltip.fetch[1]),
        (10, crate::tr!("摄取法力"), tooltip.fetch[2]),
    ] {
        if value != 0 && kind < FOOD && has_flag(tooltip, bit) {
            let (suffix, tone) = match bit {
                0..=3 => (crate::tr!("点"), HintTone::Blue),
                4..=6 => (crate::tr!("点每秒"), HintTone::Green),
                _ => (crate::tr!("点每人"), HintTone::Green),
            };
            lines.push(HintLine::new(format!("{label} {value}{suffix}"), tone));
        }
    }
    for (bit, label, value) in [
        (12, crate::tr!("火系攻击"), tooltip.attack[2]),
        (13, crate::tr!("电系攻击"), tooltip.attack[3]),
        (14, crate::tr!("冰系攻击"), tooltip.attack[4]),
        (15, crate::tr!("毒系攻击"), tooltip.attack[5]),
        (16, crate::tr!("火系防御"), tooltip.defend[2]),
        (17, crate::tr!("电系防御"), tooltip.defend[3]),
        (18, crate::tr!("冰系防御"), tooltip.defend[4]),
        (19, crate::tr!("毒系防御"), tooltip.defend[5]),
    ] {
        if value != 0 && kind < FOOD && has_flag(tooltip, bit) {
            lines.push(HintLine::new(
                crate::tr!(fmt "{label} +{value}点"),
                HintTone::Purple,
            ));
        }
    }
}
