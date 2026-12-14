//! Skill hint text (原 `KmSkill::DrawHintPos` and Skill.cpp `ShowNext`).
//!
//! Composes the ordered hint lines of a [`SkillView`] with their source
//! colours, so every client shows the same skill detail text.
use crate::{SkillLevel, SkillView};

pub type Rgb = (u8, u8, u8);

/// KmSkill::DrawHintPos text lines. `with_next` appends the skill window's
/// `ShowNext` (Skill.cpp) section, which the quick bar never draws.
pub fn lines(skill: &SkillView, with_next: bool) -> Vec<(String, Rgb)> {
    const WHITE: Rgb = (255, 255, 255);
    const RED: Rgb = (255, 0, 0);
    const YELLOW: Rgb = (255, 255, 0);
    const NEXT: Rgb = (255, 200, 200);
    let mut lines = vec![
        (crate::i18n::display_name(&skill.name), WHITE),
        (skill.description.clone(), WHITE),
    ];
    if skill.learned {
        lines.push((crate::tr!("等级 {}/{}", skill.level, skill.max_level), WHITE));
        // DrawHintPos order (KmSkill.cpp:842-872): 熟练度 for life/catch
        // skills, then 需要职业. The source hint has no allocation prompt.
        if let Some(required) = skill.required_proficiency {
            lines.push((
                crate::tr!("熟练度 {}/{}", skill.proficiency, required),
                if skill.proficiency >= required {
                    WHITE
                } else {
                    RED
                },
            ));
        }
        if !skill.req_profession.is_empty() && !skill.req_profession.eq_ignore_ascii_case("ANY") {
            lines.push((
                crate::tr!("需要职业 {}", crate::i18n::tr_ui(&skill.req_profession)),
                if skill.player_profession == skill.req_profession {
                    WHITE
                } else {
                    RED
                },
            ));
        }
        let current = Section {
            req_skill_met: skill.current_req_skill_met,
            color: WHITE,
            unmet: RED,
            point_requirements: true,
            // `if (m_Timer > 0)` right after 施法间隔 (KmSkill.cpp:971-976).
            remaining: (skill.cooldown > 0).then_some((skill.cooldown, YELLOW)),
        };
        if let Some(level) = &skill.current_level {
            append_level_lines(&mut lines, skill, level, &current);
        } else if let Some(remaining) = current.remaining {
            lines.push((crate::tr!("间隔剩余时间 {}秒", remaining.0), remaining.1));
        }
        // Skill.cpp appends ShowNext only for learned combat skills which are
        // below max level. Life/catch and unlearned/max rows stop after the
        // current DrawHint panel.
        if with_next && !skill.is_life && skill.level < skill.max_level {
            if let Some(level) = &skill.next_level {
                lines.push((crate::tr!("下级简介").into(), NEXT));
                // ShowNext comments out its 加点需要等级/点数 lines
                // (Skill.cpp:421-442).
                let next = Section {
                    req_skill_met: skill.next_req_skill_met,
                    color: NEXT,
                    unmet: RED,
                    point_requirements: false,
                    remaining: None,
                };
                append_level_lines(&mut lines, skill, level, &next);
            }
        }
    }

    lines
}

/// `增加物攻` in Chinese, `Increase Phys ATK` once translated.
fn joined(prefix: &str, label: &str) -> String {
    if crate::i18n::text::contains_cjk(label) {
        format!("{prefix}{label}")
    } else {
        format!("{prefix} {label}")
    }
}

/// One requirement/effect block: DrawHintPos (current level) or ShowNext.
struct Section {
    req_skill_met: bool,
    color: Rgb,
    unmet: Rgb,
    /// DrawHintPos prints 加点需要等级/本系点数; ShowNext does not.
    point_requirements: bool,
    /// 间隔剩余时间 seconds and colour, current block only.
    remaining: Option<(i64, Rgb)>,
}

fn append_level_lines(
    lines: &mut Vec<(String, Rgb)>,
    skill: &SkillView,
    level: &SkillLevel,
    section: &Section,
) {
    let (color, unmet, req_skill_met) = (section.color, section.unmet, section.req_skill_met);
    let requirement = |met| if met { color } else { unmet };
    if section.point_requirements && level.req_level > 0 {
        lines.push((
            crate::tr!("加点需要等级 {}", level.req_level),
            requirement(skill.player_level >= level.req_level),
        ));
    }
    if section.point_requirements && level.fight_point_cost > 0 {
        lines.push((
            crate::tr!("加点需要本系点数 {}", level.fight_point_cost),
            requirement(skill.school_points >= level.fight_point_cost),
        ));
    }
    if level.req_numen > 0 {
        lines.push((
            crate::tr!("需要元神 {}", level.req_numen),
            requirement(skill.player_numen >= level.req_numen),
        ));
    }
    if !level.req_skill.is_empty() {
        lines.push((
            crate::tr!("需要{}级{}", level.req_skill_level, crate::i18n::display_name(&level.req_skill)),
            requirement(req_skill_met),
        ));
    }
    if !level.req_item.is_empty() {
        let item = crate::i18n::display_name(&level.req_item);
        lines.push((crate::tr!("需要物品 {}", item), color));
    }
    for (value, active, passive) in [
        (level.mana, crate::tr!("每次消耗法力"), crate::tr!("法力恢复加快")),
        (level.thew, crate::tr!("每次消耗体力"), crate::tr!("体力恢复加快")),
        (level.life, crate::tr!("每次消耗生命"), crate::tr!("生命恢复加快")),
    ] {
        if value != 0 {
            lines.push((
                format!(
                    "{} {}",
                    if skill.function == "BASIC" {
                        passive
                    } else {
                        active
                    },
                    value
                ),
                color,
            ));
        }
    }
    if level.dander != 0 {
        lines.push((crate::tr!("每次消耗怒气 {}", level.dander), color));
    }
    if level.cast_delay > 0 {
        lines.push((crate::tr!("施法准备时间 {}秒", level.cast_delay), color));
    }
    if level.cooldown > 0 {
        lines.push((crate::tr!("施法间隔时间 {}秒", level.cooldown), color));
    }
    if let Some((remaining, remaining_color)) = section.remaining {
        lines.push((crate::tr!("间隔剩余时间 {}秒", remaining), remaining_color));
    }
    if level.duration > 0 {
        lines.push((crate::tr!("法术持续时间 {}秒", level.duration), color));
    }
    for (index, label) in [crate::tr!("物攻"), crate::tr!("法攻"), crate::tr!("火攻"), crate::tr!("电攻"), crate::tr!("冰攻"), crate::tr!("毒攻")]
        .into_iter()
        .enumerate()
    {
        if level.attack[index] != 0 {
            let value = level.attack[index];
            let verb = if value > 0 { crate::tr!("增加") } else { crate::tr!("降低") };
            lines.push((format!("{} {}", joined(verb, label), value.abs()), color));
        }
    }
    for (index, label) in [crate::tr!("物防"), crate::tr!("法防"), crate::tr!("火防"), crate::tr!("电防"), crate::tr!("冰防"), crate::tr!("毒防")]
        .into_iter()
        .enumerate()
    {
        if level.defend[index] != 0 {
            let value = level.defend[index];
            let verb = if value > 0 { crate::tr!("增加") } else { crate::tr!("降低") };
            lines.push((format!("{} {}", joined(verb, label), value.abs()), color));
        }
    }
    // `pool`: life, thew and mana, which a BASIC skill accumulates.
    for (value, label, pool) in [
        (level.bonus_accuracy, crate::tr!("命中"), false),
        (level.bonus_dodge, crate::tr!("闪避"), false),
        (level.bonus_life, crate::tr!("生命"), true),
        (level.bonus_thew, crate::tr!("体力"), true),
        (level.bonus_mana, crate::tr!("法力"), true),
    ] {
        if value != 0 {
            let prefix = if skill.function == "BASIC" && pool {
                crate::tr!("累计增加")
            } else if value > 0 {
                crate::tr!("增加")
            } else {
                crate::tr!("降低")
            };
            lines.push((format!("{} {}", joined(prefix, label), value.abs()), color));
        }
    }
    for (key, value) in &level.effects {
        if *value != 0 {
            let key = crate::i18n::tr_ui(key);
            lines.push((format!("{key} {value}"), color));
        }
    }
}
