//! Pet food (kind 12) and pet (kind 8) stat lines.
use super::model::{HintLine, HintTone};
use crate::ItemTooltip;

pub(super) fn food_lines(tooltip: &ItemTooltip) -> [HintLine; 2] {
    [
        HintLine::new(
            crate::tr!("每秒恢复生命 {}", tooltip.life / tooltip.duration_seconds),
            HintTone::White,
        ),
        HintLine::new(
            crate::tr!("持续恢复时间 {}秒", tooltip.duration_seconds),
            HintTone::White,
        ),
    ]
}

pub(super) fn stat_lines(tooltip: &ItemTooltip) -> Vec<HintLine> {
    let class = HintTone::class(tooltip.item_class);
    let exp_max = tooltip.pet_level.pow(3) * (tooltip.item_class + 1);
    let life = if tooltip.pet_life == 0 {
        HintTone::Red
    } else {
        HintTone::White
    };
    let mut lines = vec![
        HintLine::new(crate::tr!("等级 {}", tooltip.pet_level), HintTone::White),
        HintLine::new(
            crate::tr!("经验 {}/{}", tooltip.pet_exp, exp_max),
            HintTone::White,
        ),
        HintLine::new(
            crate::tr!("生命值 {}/{}", tooltip.pet_life, tooltip.life),
            life,
        ),
        HintLine::new(crate::tr!("忠诚度 {}/100", tooltip.pet_faith), class),
        HintLine::new(
            crate::tr!("命中闪避 {}/{}", tooltip.accuracy, tooltip.dodge),
            class,
        ),
        HintLine::new(
            crate::tr!("物攻物防 {}/{}", tooltip.attack[0], tooltip.defend[0]),
            class,
        ),
        HintLine::new(
            crate::tr!("法攻法防 {}/{}", tooltip.attack[1], tooltip.defend[1]),
            class,
        ),
    ];
    for (index, label) in [(2, crate::tr!("火")), (3, crate::tr!("电")), (4, crate::tr!("冰"))] {
        if tooltip.attack[index] != 0 || tooltip.defend[index] != 0 {
            lines.push(HintLine::new(
                crate::tr!(
                    "{label}系攻防 {}/{}",
                    tooltip.attack[index], tooltip.defend[index]
                ),
                HintTone::Purple,
            ));
        }
    }
    lines
}
