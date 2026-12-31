//! Skills: the card, and why a point or a key is refused.

use serde_json::{json, Value};
use xlqy_core::tr;

use crate::ui;

/// `[[text, "#rrggbb"], …]` for a skill, without its running cooldown: the
/// snapshot is rebuilt on change, not every second.
pub(crate) fn skill_hint(view: &ui::SkillView) -> Value {
    let mut view = view.clone();
    view.cooldown = 0;
    xlqy_core::skill_hint::lines(&view, true)
        .into_iter()
        .map(|(text, (r, g, b))| json!([text, format!("#{r:02x}{g:02x}{b:02x}")]))
        .collect()
}

/// Why the server (`skills.rs` `upgrade_skill`) would take no point now; a
/// level costs one free point, 本系点数 is a threshold. The first level has
/// further conditions that only the server knows, and it names them itself.
pub(crate) fn skill_point_refusal(
    world: &ui::WorldSnapshot,
    definition: &ui::SkillDef,
    view: &ui::SkillView,
) -> Option<String> {
    if !view.learned {
        return Some(tr!("还没学会").into());
    }
    if view.level >= view.max_level {
        return Some(tr!("已经满级").into());
    }
    if view.is_life {
        let missing = view
            .required_proficiency
            .filter(|need| view.proficiency < *need);
        if let Some(need) = missing {
            return Some(tr!("熟练度 {}/{}", view.proficiency, need));
        }
        return (world.char.live_pts <= 0).then(|| tr!("没有可用的生活点").into());
    }
    let (level, numen) = match &view.current_level {
        Some(current) => (current.req_level, current.req_numen),
        None => (definition.unlock_req_level, definition.unlock_req_numen),
    };
    if world.char.level < level {
        return Some(tr!("需要等级 {}", level));
    }
    if world.char.numen < numen {
        return Some(tr!("需要元神 {}", numen));
    }
    if let Some(current) = &view.current_level {
        if view.school_points < current.fight_point_cost {
            return Some(tr!(
                "需要本系点数 {}，现在 {}",
                current.fight_point_cost,
                view.school_points
            ));
        }
        if !view.current_req_skill_met {
            return Some(tr!(
                "需要 {} {}级",
                skill_name(world, &current.req_skill),
                current.req_skill_level
            ));
        }
    }
    (world.char.fight_pts <= 0).then(|| tr!("没有可用的战斗点").into())
}

/// A prerequisite names a skill by id or by name.
fn skill_name(world: &ui::WorldSnapshot, skill: &str) -> String {
    let known = world.skill_defs.iter().find(|def| def.skill_id == skill);
    known.map_or(skill, |def| def.name.as_str()).to_owned()
}

/// Why a skill has no place on the quick bar: the desktop's
/// `pick_refusal` in words that fit a touch screen.
pub(crate) fn skill_bind_refusal(view: &ui::SkillView) -> Option<&'static str> {
    xlqy_core::skill_view::pick_refusal(view)?;
    Some(match view.state {
        ui::SkillState::Unlearned => tr!("还没学会，学会并加点后才能放到快捷栏"),
        ui::SkillState::Life => tr!("生活技能在生活技能窗口中使用，不用放到快捷栏"),
        ui::SkillState::Passive if view.level > 0 => {
            tr!("被动技能加点后一直有效，不用放到快捷栏")
        }
        _ => tr!("加点后才能放到快捷栏"),
    })
}
