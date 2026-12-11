//! `KmSkill::DrawUseHint` (KmSkill.cpp:391-818) text lines.
//!
//! The source pens one 12 px white line per entry: the display name, the
//! `等级 L/Max` row when a level is known, the function-specific rows, then
//! (for every function except ATTACK, and except REBOUND/IMMUNITY which return
//! early) the signed attack/defence/accuracy/dodge rows.

use crate::skills::{SkillCatalogue, SkillLevel, SkillTemplate};

fn effect(level: Option<&SkillLevel>, key: &str) -> i32 {
    level
        .and_then(|level| level.effects.get(key).copied())
        .unwrap_or(0)
}

pub(super) fn skill_lines(catalogue: &SkillCatalogue, skill_id: &str, level: u8) -> Vec<String> {
    let Some(template) = catalogue.get_by_id(skill_id) else {
        return Vec::new();
    };
    let row = usize::from(level)
        .checked_sub(1)
        .and_then(|index| template.levels.get(index));
    lines(template, level, row)
}

fn signed(lines: &mut Vec<String>, value: i32, raise: &str, lower: &str) {
    if value > 0 {
        lines.push(format!("{raise} {value}"));
    } else if value < 0 {
        lines.push(format!("{lower} {}", value.abs()));
    }
}

fn flag(lines: &mut Vec<String>, value: i32, text: &str) {
    if value > 0 {
        lines.push(text.to_string());
    }
}

pub(super) fn lines(template: &SkillTemplate, level: u8, row: Option<&SkillLevel>) -> Vec<String> {
    let mut lines = vec![template.name.clone()];
    if level > 0 {
        lines.push(xlqy3_shared::tr!("等级 {level}/{}", template.max_level));
    }
    let attack = row.and_then(|row| row.attack.clone()).unwrap_or_default();
    let defend = row.and_then(|row| row.defend.clone()).unwrap_or_default();
    let speed = effect(row, "speed");
    let fixup = effect(row, "fixup");
    let faint = effect(row, "faint");
    match template.func.as_str() {
        "3" | "6" => {
            if speed < 0 {
                lines.push(xlqy3_shared::tr!("减速 {}", speed.abs()));
            }
            flag(&mut lines, fixup, xlqy3_shared::tr!("定身"));
            flag(&mut lines, faint, xlqy3_shared::tr!("眩晕"));
        }
        "1" => {
            if speed > 0 {
                lines.push(xlqy3_shared::tr!(fmt "加速 {speed}"));
            }
            if speed < 0 {
                lines.push(xlqy3_shared::tr!("缩短减速时间 {}秒", speed.abs()));
            }
            if fixup < 0 {
                lines.push(xlqy3_shared::tr!("缩短定身时间 {}秒", fixup.abs()));
            }
            flag(&mut lines, effect(row, "hide"), xlqy3_shared::tr!("隐身"));
            flag(
                &mut lines,
                effect(row, "next_cool"),
                xlqy3_shared::tr!("取消冷冻时间"),
            );
            flag(
                &mut lines,
                effect(row, "find_hide"),
                xlqy3_shared::tr!("反隐"),
            );
            let suck = effect(row, "suck");
            if suck > 0 {
                lines.push(xlqy3_shared::tr!(fmt "吸收{suck}点伤害"));
            }
            let attack_wu = effect(row, "attack_wu");
            if attack_wu > 0 {
                lines.push(xlqy3_shared::tr!(fmt "五行相克增加攻击{attack_wu}"));
            }
            let defend_wu = effect(row, "defend_wu");
            if defend_wu > 0 {
                lines.push(xlqy3_shared::tr!(fmt "五行相生增加防御{defend_wu}"));
            }
            flag(
                &mut lines,
                effect(row, "mana_life"),
                xlqy3_shared::tr!("法力代替生命伤害"),
            );
            flag(
                &mut lines,
                effect(row, "thew_life"),
                xlqy3_shared::tr!("体力代替生命伤害"),
            );
            flag(
                &mut lines,
                effect(row, "no_expend"),
                xlqy3_shared::tr!("法术无消耗"),
            );
        }
        "4" => {
            if attack.phys != 0 {
                lines.push(xlqy3_shared::tr!("反弹物理攻击 {}%", attack.phys));
            }
            if attack.magic != 0 {
                lines.push(xlqy3_shared::tr!("反弹法术攻击 {}%", attack.magic));
            }
            let bonus = row.map(|row| row.stat_bonus.clone()).unwrap_or_default();
            if bonus.bonus_life > 0 {
                lines.push(xlqy3_shared::tr!("吸收生命 {}", bonus.bonus_life));
            }
            if bonus.bonus_mana > 0 {
                lines.push(xlqy3_shared::tr!("吸收法力 {}", bonus.bonus_mana));
            }
            return lines;
        }
        "5" => {
            if attack.phys != 0 {
                lines.push(xlqy3_shared::tr!("免疫攻击").into());
            }
            if !matches!(template.wu_xing.as_str(), "" | "NONE") {
                lines.push(xlqy3_shared::tr!("免疫五行").into());
            }
            flag(&mut lines, speed, xlqy3_shared::tr!("免疫减速"));
            flag(&mut lines, fixup, xlqy3_shared::tr!("免疫定身"));
            flag(&mut lines, faint, xlqy3_shared::tr!("免疫眩晕"));
            return lines;
        }
        "8" => {
            flag(
                &mut lines,
                effect(row, "attack_wu"),
                xlqy3_shared::tr!("反转攻击五行"),
            );
            flag(
                &mut lines,
                effect(row, "defend_wu"),
                xlqy3_shared::tr!("反转防御五行"),
            );
        }
        "9" => {
            if speed > 0 {
                lines.push(xlqy3_shared::tr!(fmt "附加缓慢效果 {speed}点"));
            }
            if fixup > 0 {
                lines.push(xlqy3_shared::tr!(fmt "附加定身效果 {fixup}秒"));
            }
            if faint > 0 {
                lines.push(xlqy3_shared::tr!(fmt "附加眩晕效果 {faint}秒"));
            }
        }
        _ => {}
    }
    if template.func == "3" {
        return lines;
    }
    for (value, raise, lower) in [
        (
            attack.phys,
            xlqy3_shared::tr!("增加物攻"),
            xlqy3_shared::tr!("降低物攻"),
        ),
        (
            defend.phys,
            xlqy3_shared::tr!("增加物防"),
            xlqy3_shared::tr!("降低物防"),
        ),
        (
            attack.magic,
            xlqy3_shared::tr!("增加法攻"),
            xlqy3_shared::tr!("降低法攻"),
        ),
        (
            defend.magic,
            xlqy3_shared::tr!("增加法防"),
            xlqy3_shared::tr!("降低法防"),
        ),
        (
            attack.fire,
            xlqy3_shared::tr!("增加火攻"),
            xlqy3_shared::tr!("降低火攻"),
        ),
        (
            defend.fire,
            xlqy3_shared::tr!("增加火防"),
            xlqy3_shared::tr!("降低火防"),
        ),
        (
            attack.lightning,
            xlqy3_shared::tr!("增加电攻"),
            xlqy3_shared::tr!("降低电攻"),
        ),
        (
            defend.lightning,
            xlqy3_shared::tr!("增加电防"),
            xlqy3_shared::tr!("降低电防"),
        ),
        (
            attack.ice,
            xlqy3_shared::tr!("增加冰攻"),
            xlqy3_shared::tr!("降低冰攻"),
        ),
        (
            defend.ice,
            xlqy3_shared::tr!("增加冰防"),
            xlqy3_shared::tr!("降低冰防"),
        ),
    ] {
        signed(&mut lines, value, raise, lower);
    }
    let bonus = row.map(|row| row.stat_bonus.clone()).unwrap_or_default();
    signed(
        &mut lines,
        bonus.bonus_accuracy,
        xlqy3_shared::tr!("增加命中"),
        xlqy3_shared::tr!("降低命中"),
    );
    signed(
        &mut lines,
        bonus.bonus_dodge,
        xlqy3_shared::tr!("增加闪避"),
        xlqy3_shared::tr!("降低闪避"),
    );
    let accuracy = effect(row, "accuracy");
    if accuracy > 0 {
        lines.push(xlqy3_shared::tr!(fmt "提高命中率 {accuracy}%"));
    } else if accuracy < 0 {
        lines.push(xlqy3_shared::tr!("降低命中率 {}%", accuracy.abs()));
    }
    let dodge = effect(row, "dodge");
    if dodge > 0 {
        lines.push(xlqy3_shared::tr!(fmt "提高闪避率 {dodge}%"));
    } else if dodge < 0 {
        lines.push(xlqy3_shared::tr!("降低闪避率 {}%", dodge.abs()));
    }
    lines
}
