//! Skill hint panel (KmSkill::DrawHint / DrawHintPos).
use bevy_egui::egui;
use xlqy_testkit::{UiNodeKind, UiPaintTrace};

use crate::screen_ui::{frame::ScreenFrame, source_text};

/// KmSkill::DrawHint (KmSkill.cpp:369-377): `X += m_X + 30`, flipping to
/// `X - 30 - W` (the icon's left edge minus the panel) past the 800px canvas.
pub(super) fn hint_x(icon_x: f32, width: f32) -> f32 {
    let right = icon_x + 30.0;
    if right + width > 800.0 {
        icon_x - width
    } else {
        right
    }
}

/// `W = 10 * FONT_WIDTH` (KmSkill.cpp:371, 382).
pub(crate) const WIDTH: f32 = 120.0;

/// The skill window hint: DrawHint beside the icon plus Skill.cpp's ShowNext.
pub(super) fn skill_tooltip(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    anchor: (f32, f32, f32, f32),
    skill: &xlqy_core::SkillView,
) {
    let lines = lines(skill, true);
    let height = lines.len() as f32 * 12.0;
    let origin = (hint_x(anchor.0, WIDTH), anchor.1.min(600.0 - height));
    paint_at(ui, frame, origin, &lines, "skills.tooltip", "window.Skill");
}

/// KmSkill::DrawHintPos text lines. `with_next` appends the skill window's
/// `ShowNext` (Skill.cpp) section, which the quick bar never draws.
pub(crate) fn lines(skill: &xlqy_core::SkillView, with_next: bool) -> Vec<(String, egui::Color32)> {
    const WHITE: egui::Color32 = egui::Color32::WHITE;
    const RED: egui::Color32 = egui::Color32::from_rgb(255, 0, 0);
    const YELLOW: egui::Color32 = egui::Color32::from_rgb(255, 255, 0);
    const NEXT: egui::Color32 = egui::Color32::from_rgb(255, 200, 200);
    let mut lines = vec![
        (xlqy_core::i18n::display_name(&skill.name), WHITE),
        (skill.description.clone(), WHITE),
    ];
    if skill.learned {
        lines.push((xlqy_core::tr!("等级 {}/{}", skill.level, skill.max_level), WHITE));
        // DrawHintPos order (KmSkill.cpp:842-872): 熟练度 for life/catch
        // skills, then 需要职业. The source hint has no allocation prompt.
        if let Some(required) = skill.required_proficiency {
            lines.push((
                xlqy_core::tr!("熟练度 {}/{}", skill.proficiency, required),
                if skill.proficiency >= required {
                    WHITE
                } else {
                    RED
                },
            ));
        }
        if !skill.req_profession.is_empty() && !skill.req_profession.eq_ignore_ascii_case("ANY") {
            lines.push((
                xlqy_core::tr!("需要职业 {}", xlqy_core::i18n::tr_ui(&skill.req_profession)),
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
            lines.push((xlqy_core::tr!("间隔剩余时间 {}秒", remaining.0), remaining.1));
        }
        // Skill.cpp appends ShowNext only for learned combat skills which are
        // below max level. Life/catch and unlearned/max rows stop after the
        // current DrawHint panel.
        if with_next && !skill.is_life && skill.level < skill.max_level {
            if let Some(level) = &skill.next_level {
                lines.push((xlqy_core::tr!("下级简介").into(), NEXT));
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

    fit(lines)
}

/// 6 px song12 cells of the 120 px panel (`W = 10 * FONT_WIDTH`).
const CELLS: usize = 20;

/// A translated line wider than the panel wraps at word boundaries onto
/// lines of the same colour; Chinese lines were laid out for the panel and
/// are kept as they are.
fn fit(lines: Vec<(String, egui::Color32)>) -> Vec<(String, egui::Color32)> {
    let mut fitted = Vec::with_capacity(lines.len());
    for (text, color) in lines {
        if xlqy_core::i18n::text::contains_cjk(&text) || source_text::width(&text) <= WIDTH {
            fitted.push((text, color));
            continue;
        }
        for part in crate::screen_ui::image_locale::wrap(&text, CELLS) {
            fitted.push((part, color));
        }
    }
    fitted
}

/// `增加物攻` in Chinese, `Increase Phys ATK` once translated.
fn joined(prefix: &str, label: &str) -> String {
    if xlqy_core::i18n::text::contains_cjk(label) {
        format!("{prefix}{label}")
    } else {
        format!("{prefix} {label}")
    }
}

/// Paint hint `lines` with the panel's pen at source `(x, y)`, recorded as
/// `id` (a Panel) under `parent`, one Text node per line.
pub(crate) fn paint_at(
    ui: &egui::Ui,
    frame: &mut ScreenFrame<'_>,
    (x, y): (f32, f32),
    lines: &[(String, egui::Color32)],
    id: &str,
    parent: &str,
) {
    let width = WIDTH;
    let height = lines.len() as f32 * 12.0;
    let source = (x, y, width, height);
    let tooltip_rect = frame.rect(x, y, width, height);
    egui::Area::new(format!("xlqy.screen.{id}").into())
        .order(egui::Order::Tooltip)
        .interactable(false)
        .fixed_pos(tooltip_rect.min)
        .show(ui.ctx(), |tooltip_ui| {
            tooltip_ui.set_min_size(tooltip_rect.size());
            tooltip_ui.set_max_size(tooltip_rect.size());
            tooltip_ui.painter().rect_filled(
                tooltip_rect,
                0.0,
                egui::Color32::from_rgba_unmultiplied(0, 0, 0, 210),
            );
            frame.record(id, parent, UiNodeKind::Panel, source, Vec::new(), None);
            frame.resolve_geometry(id, Some(source), None);
            for (index, (value, color)) in lines.iter().enumerate() {
                let line = (x, y + index as f32 * 12.0, width, 12.0);
                let line_id = format!("{id}.line.{index}");
                let size = source_text::paint(
                    tooltip_ui,
                    frame.plane,
                    frame.rect(line.0, line.1, line.2, line.3).min,
                    &[(value.as_str(), *color)],
                );
                frame.record(
                    &line_id,
                    id,
                    UiNodeKind::Text,
                    line,
                    vec![UiPaintTrace::Text {
                        value: value.clone(),
                        role: id.into(),
                        font_size_centi: 1200,
                        color: format!("#{:02x}{:02x}{:02x}", color.r(), color.g(), color.b()),
                    }],
                    None,
                );
                frame.observe_text(&line_id, value, 12.0, size);
            }
        });
}

/// One requirement/effect block: DrawHintPos (current level) or ShowNext.
struct Section {
    req_skill_met: bool,
    color: egui::Color32,
    unmet: egui::Color32,
    /// DrawHintPos prints 加点需要等级/本系点数; ShowNext does not.
    point_requirements: bool,
    /// 间隔剩余时间 seconds and colour, current block only.
    remaining: Option<(i64, egui::Color32)>,
}

fn append_level_lines(
    lines: &mut Vec<(String, egui::Color32)>,
    skill: &xlqy_core::SkillView,
    level: &xlqy_core::SkillLevel,
    section: &Section,
) {
    let (color, unmet, req_skill_met) = (section.color, section.unmet, section.req_skill_met);
    let requirement = |met| if met { color } else { unmet };
    if section.point_requirements && level.req_level > 0 {
        lines.push((
            xlqy_core::tr!("加点需要等级 {}", level.req_level),
            requirement(skill.player_level >= level.req_level),
        ));
    }
    if section.point_requirements && level.fight_point_cost > 0 {
        lines.push((
            xlqy_core::tr!("加点需要本系点数 {}", level.fight_point_cost),
            requirement(skill.school_points >= level.fight_point_cost),
        ));
    }
    if level.req_numen > 0 {
        lines.push((
            xlqy_core::tr!("需要元神 {}", level.req_numen),
            requirement(skill.player_numen >= level.req_numen),
        ));
    }
    if !level.req_skill.is_empty() {
        lines.push((
            xlqy_core::tr!("需要{}级{}", level.req_skill_level, xlqy_core::i18n::display_name(&level.req_skill)),
            requirement(req_skill_met),
        ));
    }
    if !level.req_item.is_empty() {
        let item = xlqy_core::i18n::display_name(&level.req_item);
        lines.push((xlqy_core::tr!("需要物品 {}", item), color));
    }
    for (value, active, passive) in [
        (level.mana, xlqy_core::tr!("每次消耗法力"), xlqy_core::tr!("法力恢复加快")),
        (level.thew, xlqy_core::tr!("每次消耗体力"), xlqy_core::tr!("体力恢复加快")),
        (level.life, xlqy_core::tr!("每次消耗生命"), xlqy_core::tr!("生命恢复加快")),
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
        lines.push((xlqy_core::tr!("每次消耗怒气 {}", level.dander), color));
    }
    if level.cast_delay > 0 {
        lines.push((xlqy_core::tr!("施法准备时间 {}秒", level.cast_delay), color));
    }
    if level.cooldown > 0 {
        lines.push((xlqy_core::tr!("施法间隔时间 {}秒", level.cooldown), color));
    }
    if let Some((remaining, remaining_color)) = section.remaining {
        lines.push((xlqy_core::tr!("间隔剩余时间 {}秒", remaining), remaining_color));
    }
    if level.duration > 0 {
        lines.push((xlqy_core::tr!("法术持续时间 {}秒", level.duration), color));
    }
    for (index, label) in [xlqy_core::tr!("物攻"), xlqy_core::tr!("法攻"), xlqy_core::tr!("火攻"), xlqy_core::tr!("电攻"), xlqy_core::tr!("冰攻"), xlqy_core::tr!("毒攻")]
        .into_iter()
        .enumerate()
    {
        if level.attack[index] != 0 {
            let value = level.attack[index];
            let verb = if value > 0 { xlqy_core::tr!("增加") } else { xlqy_core::tr!("降低") };
            lines.push((format!("{} {}", joined(verb, label), value.abs()), color));
        }
    }
    for (index, label) in [xlqy_core::tr!("物防"), xlqy_core::tr!("法防"), xlqy_core::tr!("火防"), xlqy_core::tr!("电防"), xlqy_core::tr!("冰防"), xlqy_core::tr!("毒防")]
        .into_iter()
        .enumerate()
    {
        if level.defend[index] != 0 {
            let value = level.defend[index];
            let verb = if value > 0 { xlqy_core::tr!("增加") } else { xlqy_core::tr!("降低") };
            lines.push((format!("{} {}", joined(verb, label), value.abs()), color));
        }
    }
    // `pool`: life, thew and mana, which a BASIC skill accumulates.
    for (value, label, pool) in [
        (level.bonus_accuracy, xlqy_core::tr!("命中"), false),
        (level.bonus_dodge, xlqy_core::tr!("闪避"), false),
        (level.bonus_life, xlqy_core::tr!("生命"), true),
        (level.bonus_thew, xlqy_core::tr!("体力"), true),
        (level.bonus_mana, xlqy_core::tr!("法力"), true),
    ] {
        if value != 0 {
            let prefix = if skill.function == "BASIC" && pool {
                xlqy_core::tr!("累计增加")
            } else if value > 0 {
                xlqy_core::tr!("增加")
            } else {
                xlqy_core::tr!("降低")
            };
            lines.push((format!("{} {}", joined(prefix, label), value.abs()), color));
        }
    }
    for (key, value) in &level.effects {
        if *value != 0 {
            let key = xlqy_core::i18n::tr_ui(key);
            lines.push((format!("{key} {value}"), color));
        }
    }
}
